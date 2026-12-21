//! Version constraints and target frameworks, reduced to closed forms.
//!
//! A dependency version in `package.json`, `composer.json` or a `.csproj` is
//! free text: `^1.2.3`, `>=7.4 <8`, `[1.0,2.0)`, `workspace:*`, a git URL, a
//! tag. None of that text may reach the Report. [`Spec::parse`] reads it into
//! one of a few shapes whose numbers pass `Version::parse`:
//!
//! - [`Spec::Exact`]: one version (`1.2.3`, `=1.2.3`, `[1.2.3]`, NuGet `1.2.3`)
//! - [`Spec::Range`]: the lowest and highest versions the constraint names
//! - [`Spec::Local`] and [`Spec::External`]: a path or workspace reference, or
//!   a source URL; the text is dropped
//! - [`Spec::Unreadable`]: a version that carries a word outside the closed
//!   grammar (a pre-release tag such as `next`)
//!
//! A constraint with no bound at all (`*`, `latest`, `x`, `dev-master`,
//! `2.x-dev`, `1.0.x-dev as 1.0.0`, NuGet `*`) is one status in every dialect:
//! `Range` with neither bound. A NuGet interval with a side that is not a
//! version (`(1.0,abc]`) is `Unreadable`.
//!
//! Bounds are numbers only. A constraint with several alternatives (`||`)
//! reports the hull: the lowest minimum and the highest maximum, and no bound
//! on a side where any alternative has none. An exclusive lower bound (`>1.2`)
//! reports the number as written.

use std::cmp::Ordering;

use super::coords::Version;

/// How the constraint grammar reads: they differ on `~`, wildcards and `,`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    Npm,
    Composer,
    Nuget,
    /// Dart's pub: npm's grammar, except that `^` keeps the first nonzero of
    /// major and minor (`^0.0.3` is below `0.1`, not `0.0.4`), as pub_semver
    /// does.
    Pub,
    /// Cargo's requirements: comparators joined by `,`, and a bare version is
    /// a caret requirement (`1.2` is `^1.2`), unlike npm where it is exact.
    /// `=1.2.3` is exact, `^` and `~` read as npm's.
    Cargo,
    /// Python: PEP 440 specifiers (`>=1.0,<2`, `~=1.4`, `==1.2.*`, `!=1.3`),
    /// Poetry constraints (`^1.2`, `~1.2`, `*`) and bare versions, which Poetry
    /// and Pipenv read as exact. Read as npm's grammar after a rewrite: `,` is
    /// AND, `~=` is the compatible release, `==x.*` is a series, `!=` bounds
    /// nothing, and a pre-release, post-release or dev tail (`rc1`, `.post2`,
    /// `.dev0`) is dropped from the number it follows.
    Python,
}

/// The lowest and highest versions a constraint names. `max` is exclusive
/// unless `max_inclusive`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Bounds {
    pub min: Option<Version>,
    pub max: Option<Version>,
    pub max_inclusive: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Spec {
    Exact(Version),
    Range(Bounds),
    Local,
    External,
    Unreadable,
}

/// Numeric components of a version, at most four.
type Nums = Vec<u64>;

fn text(nums: &[u64]) -> String {
    nums.iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(".")
}

fn version(nums: &[u64]) -> Option<Version> {
    Version::parse(&text(nums))
}

fn cmp_nums(a: &[u64], b: &[u64]) -> Ordering {
    let len = a.len().max(b.len());
    for i in 0..len {
        let (x, y) = (
            a.get(i).copied().unwrap_or(0),
            b.get(i).copied().unwrap_or(0),
        );
        match x.cmp(&y) {
            Ordering::Equal => {}
            other => return other,
        }
    }
    Ordering::Equal
}

/// A version written with up to four numbers and an optional wildcard.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Partial {
    nums: Nums,
    /// The last written component was `x`, `X` or `*`.
    wild: bool,
}

impl Partial {
    /// `1`, `1.2`, `1.2.3`, `v1.2`, `1.2.x`, `1.*`, `*`; a pre-release or build
    /// suffix is dropped. Anything else is `None`.
    fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim().trim_start_matches(['v', 'V', '=']);
        let core = raw.split(['-', '+']).next().unwrap_or("");
        if core.is_empty() {
            return Some(Self {
                nums: Vec::new(),
                wild: true,
            });
        }
        let mut nums = Vec::new();
        let mut wild = false;
        for part in core.split('.') {
            if matches!(part, "x" | "X" | "*") {
                wild = true;
            } else if wild {
                return None;
            } else if !part.is_empty()
                && part.len() <= 12
                && part.bytes().all(|b| b.is_ascii_digit())
            {
                nums.push(part.parse().ok()?);
            } else {
                return None;
            }
            if nums.len() > 4 {
                return None;
            }
        }
        Some(Self { nums, wild })
    }

    /// Three numbers and no wildcard: one version.
    fn is_full(&self) -> bool {
        !self.wild && self.nums.len() >= 3
    }
}

/// One side of a bound while a comparator set is built.
#[derive(Debug, Clone, Default)]
struct Interval {
    min: Option<Nums>,
    max: Option<(Nums, bool)>,
}

impl Interval {
    fn raise_min(&mut self, nums: Nums) {
        if self
            .min
            .as_ref()
            .is_none_or(|current| cmp_nums(&nums, current) == Ordering::Greater)
        {
            self.min = Some(nums);
        }
    }

    fn lower_max(&mut self, nums: Nums, inclusive: bool) {
        let replace = match &self.max {
            None => true,
            Some((current, current_inclusive)) => match cmp_nums(&nums, current) {
                Ordering::Less => true,
                Ordering::Equal => *current_inclusive && !inclusive,
                Ordering::Greater => false,
            },
        };
        if replace {
            self.max = Some((nums, inclusive));
        }
    }
}

/// The exclusive upper bound of "this partial and everything under it":
/// `1.2` is below `1.3`, `1` below `2`.
fn next_of(nums: &[u64]) -> Option<Nums> {
    let (last, rest) = nums.split_last()?;
    let mut next = rest.to_vec();
    next.push(last.checked_add(1)?);
    Some(next)
}

fn caret(dialect: Dialect, nums: &[u64]) -> Option<Nums> {
    if dialect == Dialect::Pub {
        return match nums {
            [0, minor, ..] => Some(vec![0, minor.checked_add(1)?]),
            [major, ..] => Some(vec![major.checked_add(1)?]),
            [] => None,
        };
    }
    let at = nums
        .iter()
        .position(|n| *n != 0)
        .unwrap_or(nums.len().checked_sub(1)?);
    let mut next = nums[..at].to_vec();
    next.push(nums[at].checked_add(1)?);
    Some(next)
}

fn tilde(dialect: Dialect, nums: &[u64]) -> Option<Nums> {
    match (dialect, nums.len()) {
        (Dialect::Composer, 1 | 2) | (Dialect::Npm, 1) => next_of(&nums[..1]),
        _ => next_of(&nums[..2.min(nums.len())]),
    }
}

/// Applies one comparator (`>=1.2`, `^1.2.3`, `1.x`) to an interval.
fn apply(dialect: Dialect, interval: &mut Interval, op: &str, partial: &Partial) -> Option<()> {
    let nums = &partial.nums;
    match op {
        "^" => {
            if nums.is_empty() {
                return Some(());
            }
            interval.raise_min(nums.clone());
            interval.lower_max(caret(dialect, nums)?, false);
        }
        "~" | "~>" => {
            if nums.is_empty() {
                return Some(());
            }
            interval.raise_min(nums.clone());
            interval.lower_max(tilde(dialect, nums)?, false);
        }
        ">=" | ">" => {
            if !nums.is_empty() {
                interval.raise_min(nums.clone());
            }
        }
        "<" | "<=" => {
            if !nums.is_empty() {
                interval.lower_max(nums.clone(), op == "<=");
            }
        }
        _ => {
            if nums.is_empty() {
                return Some(());
            }
            interval.raise_min(nums.clone());
            if partial.is_full() {
                interval.lower_max(nums.clone(), true);
            } else {
                // `1.2`, `1.2.x`, `1.*`: the whole series.
                interval.lower_max(next_of(nums)?, false);
            }
        }
    }
    Some(())
}

/// Splits `>= 1.2 < 3` into `(">=", "1.2")`, `("<", "3")`: an operator may be
/// written apart from its version.
fn comparators(set: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut pending = String::new();
    for token in set.split(|c: char| c.is_whitespace() || c == ',') {
        if token.is_empty() {
            continue;
        }
        let split = token
            .find(|c: char| !matches!(c, '<' | '>' | '=' | '^' | '~'))
            .unwrap_or(token.len());
        let (op, rest) = token.split_at(split);
        let op = format!("{pending}{op}");
        if rest.is_empty() {
            pending = op;
        } else {
            pending.clear();
            out.push((op, rest.to_string()));
        }
    }
    out
}

/// One `||` alternative: comparators ANDed, or a hyphen range.
fn alternative(dialect: Dialect, raw: &str) -> Option<Interval> {
    let mut interval = Interval::default();
    let tokens: Vec<&str> = raw
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .collect();
    if let [low, "-", high] = tokens.as_slice() {
        let (low, high) = (Partial::parse(low)?, Partial::parse(high)?);
        if !low.nums.is_empty() {
            interval.raise_min(low.nums.clone());
        }
        if !high.nums.is_empty() {
            if high.is_full() {
                interval.lower_max(high.nums, true);
            } else {
                interval.lower_max(next_of(&high.nums)?, false);
            }
        }
        return Some(interval);
    }
    for (op, version) in comparators(raw) {
        let partial = Partial::parse(&version)?;
        // A bare version is a caret requirement in Cargo, exact elsewhere.
        let op = if dialect == Dialect::Cargo && op.is_empty() && !partial.wild {
            "^".to_string()
        } else {
            op
        };
        apply(dialect, &mut interval, &op, &partial)?;
    }
    Some(interval)
}

/// The hull of the alternatives, or `Exact` when one alternative names one
/// version.
fn from_alternatives(alternatives: Vec<Interval>) -> Spec {
    if let [Interval {
        min: Some(min),
        max: Some((max, true)),
    }] = alternatives.as_slice()
    {
        if cmp_nums(min, max) == Ordering::Equal {
            return version(min).map_or(Spec::Unreadable, Spec::Exact);
        }
    }
    let mut hull = Interval::default();
    let mut min: Option<Option<Nums>> = None;
    let mut max: Option<Option<(Nums, bool)>> = None;
    for alt in alternatives {
        min = Some(match (min, alt.min) {
            (None, mine) => mine,
            (Some(None), _) | (Some(_), None) => None,
            (Some(Some(a)), Some(b)) => Some(if cmp_nums(&b, &a) == Ordering::Less {
                b
            } else {
                a
            }),
        });
        max = Some(match (max, alt.max) {
            (None, theirs) => theirs,
            (Some(None), _) | (Some(_), None) => None,
            (Some(Some(a)), Some(b)) => Some(if cmp_nums(&b.0, &a.0) == Ordering::Greater {
                b
            } else {
                a
            }),
        });
    }
    hull.min = min.flatten();
    hull.max = max.flatten();
    let max_inclusive = hull.max.as_ref().is_some_and(|(_, inclusive)| *inclusive);
    Spec::Range(Bounds {
        min: hull.min.as_deref().and_then(version),
        max: hull.max.as_ref().and_then(|(nums, _)| version(nums)),
        max_inclusive,
    })
}

fn is_local_npm(text: &str) -> bool {
    let prefixed = ["file:", "link:", "workspace:", "portal:", "patch:"]
        .iter()
        .any(|prefix| text.starts_with(prefix));
    let path = text.starts_with(['.', '/', '~']) && text.contains(['/', '\\']);
    prefixed || path
}

fn is_external_npm(text: &str) -> bool {
    text.contains("://")
        || text.starts_with("git+")
        || text.starts_with("git@")
        || text.starts_with("npm:")
        || text.starts_with("github:")
        || text.starts_with("gitlab:")
        || text.starts_with("bitbucket:")
        || text.starts_with("gist:")
        // `user/repo`, a GitHub shorthand.
        || (text.contains('/') && !text.contains(char::is_whitespace) && !text.starts_with('.'))
}

fn nuget(raw: &str) -> Spec {
    let interval = raw.starts_with(['[', '(']);
    if interval {
        let inner = raw
            .trim_start_matches(['[', '('])
            .trim_end_matches([']', ')']);
        let upper_inclusive = raw.ends_with(']');
        let Some((low, high)) = inner.split_once(',') else {
            // `[1.0]`: exactly this version.
            return Version::parse(inner.trim()).map_or(Spec::Unreadable, Spec::Exact);
        };
        // An empty side is open; a side that is text but not a version makes
        // the whole range unreadable rather than half-bounded.
        let side = |s: &str| -> Option<Option<Version>> {
            let s = s.trim();
            if s.is_empty() {
                return Some(None);
            }
            let partial = Partial::parse(s).filter(|p| !p.nums.is_empty() && !p.wild)?;
            Some(Some(version(&partial.nums)?))
        };
        let (Some(min), Some(max)) = (side(low), side(high)) else {
            return Spec::Unreadable;
        };
        return Spec::Range(Bounds {
            min,
            max,
            max_inclusive: upper_inclusive,
        });
    }
    // Floating: `1.*`, `1.0.*`, `*`, `1.0.0-*`.
    if raw.contains('*') {
        let base = raw.split('-').next().unwrap_or("");
        return match Partial::parse(base) {
            Some(p) if p.nums.is_empty() => Spec::Range(Bounds::default()),
            Some(p) => Spec::Range(Bounds {
                min: version(&p.nums),
                max: next_of(&p.nums).and_then(|n| version(&n)),
                max_inclusive: false,
            }),
            None => Spec::Unreadable,
        };
    }
    Version::parse(raw).map_or(Spec::Unreadable, Spec::Exact)
}

/// What a Python specifier is, before it is a range.
enum Rewritten {
    Local,
    External,
    /// Npm grammar.
    Text(String),
}

/// `1.4.5rc1` is `1.4.5`, `2.0.post1` is `2.0`; `1.*` keeps its wildcard. An
/// epoch (`1!2.0`) or any other text is `None`.
fn python_version(raw: &str) -> Option<String> {
    let raw = raw.trim().trim_start_matches(['v', 'V']);
    let (core, wild) = match raw.strip_suffix(".*") {
        Some(core) => (core, true),
        None => (raw, false),
    };
    let end = core
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(core.len());
    let tail = &core[end..];
    // The rest of the version may only be a PEP 440 suffix (`.post1`,
    // `rc1`, `+local`). Anything else, such as an npm `||` alternative or
    // a second comparator, makes the whole constraint unreadable.
    if tail.contains('!')
        || !tail
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-' | b'_'))
    {
        return None;
    }
    let number = core[..end].trim_end_matches('.');
    if number.is_empty() || number.starts_with('.') || number.contains("..") {
        return None;
    }
    Some(if wild {
        format!("{number}.x")
    } else {
        number.to_string()
    })
}

/// The comparators of a Python specifier as `(operator, version)`: an
/// operator may be written apart from its version, and `,` or a space joins
/// comparators.
fn python_comparators(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut pending = String::new();
    for token in raw.split(|c: char| c.is_whitespace() || c == ',') {
        if token.is_empty() {
            continue;
        }
        let split = token
            .find(|c: char| !matches!(c, '<' | '>' | '=' | '!' | '^' | '~'))
            .unwrap_or(token.len());
        let (op, rest) = token.split_at(split);
        let op = format!("{pending}{op}");
        if rest.is_empty() {
            pending = op;
        } else {
            pending.clear();
            out.push((op, rest.to_string()));
        }
    }
    out
}

fn python(raw: &str) -> Option<Rewritten> {
    let raw = raw.split(';').next().unwrap_or("").trim();
    let raw = raw.trim_start_matches('(').trim_end_matches(')').trim();
    if raw.starts_with("file:") || raw.starts_with(['.', '/']) {
        return Some(Rewritten::Local);
    }
    if raw.contains("://") || raw.starts_with("git+") || raw.starts_with('@') {
        return Some(Rewritten::External);
    }
    let mut clauses: Vec<String> = Vec::new();
    for (op, version) in python_comparators(raw) {
        if version == "*" {
            continue;
        }
        let number = python_version(&version)?;
        match op.as_str() {
            "!=" => {}
            "~=" => {
                let nums: Vec<u64> = number
                    .split('.')
                    .map(|n| n.parse().ok())
                    .collect::<Option<_>>()?;
                let (_, prefix) = nums.split_last()?;
                let (upper_last, upper_prefix) = prefix.split_last()?;
                let mut upper = upper_prefix.to_vec();
                upper.push(upper_last.checked_add(1)?);
                clauses.push(format!(">={number} <{}", text(&upper)));
            }
            // PEP 440 pads with zeros (`==1.0` is 1.0.0), where npm reads a
            // short version as a range.
            "==" | "===" | "=" | "" if !number.contains(['x', '*']) => {
                let parts = number.split('.').count();
                clauses.push(format!(
                    "{number}{}",
                    ".0".repeat(3usize.saturating_sub(parts))
                ));
            }
            "==" | "===" | "=" | "" => clauses.push(number),
            "^" | "~" | ">=" | ">" | "<=" | "<" | "~>" => clauses.push(format!("{op}{number}")),
            _ => return None,
        }
    }
    Some(Rewritten::Text(if clauses.is_empty() {
        "*".to_string()
    } else {
        clauses.join(" ")
    }))
}

impl Spec {
    /// Reads a version constraint. The text is never kept.
    pub fn parse(dialect: Dialect, raw: &str) -> Self {
        let raw = raw.trim();
        if raw.is_empty() || raw.len() > 256 {
            return Self::Unreadable;
        }
        if dialect == Dialect::Python {
            return match python(raw) {
                Some(Rewritten::Local) => Self::Local,
                Some(Rewritten::External) => Self::External,
                Some(Rewritten::Text(text)) => Self::parse(Dialect::Npm, &text),
                None => Self::Unreadable,
            };
        }
        if dialect == Dialect::Nuget {
            return nuget(raw);
        }
        if matches!(dialect, Dialect::Npm | Dialect::Pub | Dialect::Cargo) {
            if is_local_npm(raw) {
                return Self::Local;
            }
            if is_external_npm(raw) {
                return Self::External;
            }
            // `latest`, `next`, `beta`: a tag follows whatever is published.
            if raw.starts_with(|c: char| c.is_ascii_alphabetic())
                && !matches!(raw.chars().next(), Some('v' | 'V' | 'x' | 'X'))
            {
                return Self::Range(Bounds::default());
            }
        }
        let composer_raw;
        let raw = if dialect == Dialect::Composer {
            let mut text = raw;
            if let Some((before, _)) = text.split_once(" as ") {
                text = before.trim();
            }
            if let Some(at) = text.find('@') {
                text = &text[..at];
            }
            // `dev-master`, `2.x-dev`, `1.0.x-dev as 1.0.0`, `dev-x#hash`: a
            // branch follows whatever is pushed, like `*`.
            if text.starts_with("dev-") || text.ends_with("-dev") || text.contains('#') {
                return Self::Range(Bounds::default());
            }
            composer_raw = text.to_string();
            composer_raw.as_str()
        } else {
            raw
        };
        // `1.2.3-beta.1`: one version, if its tag is in the closed grammar.
        // A bare Cargo version is a caret requirement even with a tag, so
        // only `=1.2.3-beta.1` is one version there.
        let bare = raw.trim_start_matches(['v', 'V', '=']);
        let cargo_caret = dialect == Dialect::Cargo && !raw.starts_with('=');
        if !cargo_caret
            && bare.starts_with(|c: char| c.is_ascii_digit())
            && bare.contains(['-', '+'])
            && bare
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'))
        {
            return Version::parse(bare).map_or(Self::Unreadable, Self::Exact);
        }
        let mut raw = raw.to_string();
        if dialect == Dialect::Composer {
            raw = raw.replace('|', "||").replace("||||", "||");
        }
        let mut alternatives = Vec::new();
        for alt in raw.split("||") {
            match alternative(dialect, alt) {
                Some(interval) => alternatives.push(interval),
                None => return Self::Unreadable,
            }
        }
        if alternatives.is_empty() {
            return Self::Unreadable;
        }
        from_alternatives(alternatives)
    }
}

/// The family of a target framework moniker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Framework {
    /// .NET Framework (`net48`, `v4.5.2`).
    NetFramework,
    /// .NET Core (`netcoreapp3.1`).
    NetCore,
    /// .NET Standard (`netstandard2.0`).
    NetStandard,
    /// .NET 5 and later (`net8.0`).
    Net,
}

/// Reads a target framework moniker (`net8.0-windows`, `net472`,
/// `netstandard2.0`, `netcoreapp3.1`) or a legacy `TargetFrameworkVersion`
/// (`v4.5.2`). Platform suffixes are dropped; a moniker of another family
/// (Xamarin, UWP, Windows Phone) is `None`.
pub fn target_framework(raw: &str) -> Option<(Framework, Version)> {
    let lower = raw.trim().to_ascii_lowercase();
    let moniker = lower.split('-').next().unwrap_or("");
    if let Some(rest) = moniker.strip_prefix("netstandard") {
        return Some((Framework::NetStandard, dotted(rest)?));
    }
    if let Some(rest) = moniker.strip_prefix("netcoreapp") {
        return Some((Framework::NetCore, dotted(rest)?));
    }
    if let Some(rest) = moniker.strip_prefix("net") {
        if rest.contains('.') {
            return Some((Framework::Net, dotted(rest)?));
        }
        if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) && rest.len() <= 3 {
            let nums: Vec<String> = rest.chars().map(String::from).collect();
            return Some((Framework::NetFramework, Version::parse(&nums.join("."))?));
        }
        return None;
    }
    if let Some(rest) = moniker.strip_prefix('v') {
        if rest.starts_with(|c: char| c.is_ascii_digit()) {
            return Some((Framework::NetFramework, dotted(rest)?));
        }
    }
    None
}

fn dotted(text: &str) -> Option<Version> {
    let partial = Partial::parse(text)?;
    if partial.wild || partial.nums.is_empty() {
        return None;
    }
    version(&partial.nums)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    fn range(dialect: Dialect, raw: &str) -> (Option<String>, Option<String>, bool) {
        match Spec::parse(dialect, raw) {
            Spec::Range(b) => (
                b.min.map(|v| v.as_str().to_string()),
                b.max.map(|v| v.as_str().to_string()),
                b.max_inclusive,
            ),
            other => panic!("{raw}: {other:?}"),
        }
    }

    fn some(min: &str, max: &str) -> (Option<String>, Option<String>, bool) {
        (Some(min.into()), Some(max.into()), false)
    }

    #[test]
    fn npm_constraints_become_bounds_or_a_closed_form() {
        use Dialect::Npm;
        assert_eq!(Spec::parse(Npm, "1.2.3"), Spec::Exact(v("1.2.3")));
        assert_eq!(Spec::parse(Npm, "=1.2.3"), Spec::Exact(v("1.2.3")));
        assert_eq!(Spec::parse(Npm, "v1.2.3"), Spec::Exact(v("1.2.3")));
        assert_eq!(range(Npm, "^1.2.3"), some("1.2.3", "2"));
        assert_eq!(range(Npm, "^0.2.3"), some("0.2.3", "0.3"));
        assert_eq!(range(Npm, "^0.0.3"), some("0.0.3", "0.0.4"));
        assert_eq!(range(Dialect::Pub, "^1.2.3"), some("1.2.3", "2"));
        assert_eq!(range(Dialect::Pub, "^0.2.3"), some("0.2.3", "0.3"));
        assert_eq!(range(Dialect::Pub, "^0.0.3"), some("0.0.3", "0.1"));
        assert_eq!(range(Dialect::Cargo, "1.2.3"), some("1.2.3", "2"));
        assert_eq!(range(Dialect::Cargo, "1.2"), some("1.2", "2"));
        assert_eq!(range(Dialect::Cargo, "0.2.3"), some("0.2.3", "0.3"));
        assert_eq!(range(Dialect::Cargo, "0.0.3"), some("0.0.3", "0.0.4"));
        assert_eq!(range(Dialect::Cargo, "~1.2.3"), some("1.2.3", "1.3"));
        assert_eq!(range(Dialect::Cargo, ">=1.2, <1.5"), some("1.2", "1.5"));
        assert_eq!(range(Dialect::Cargo, "1.*"), some("1", "2"));
        assert_eq!(
            Spec::parse(Dialect::Cargo, "=1.2.3"),
            Spec::Exact(Version::parse("1.2.3").unwrap())
        );
        assert_eq!(
            Spec::parse(Dialect::Cargo, "=1.0.0-beta.1"),
            Spec::Exact(Version::parse("1.0.0-beta.1").unwrap())
        );
        assert_eq!(range(Dialect::Cargo, "1.0.0-beta.1"), some("1.0.0", "2"));
        assert_eq!(Spec::parse(Dialect::Cargo, "file:"), Spec::Local);
        assert_eq!(Spec::parse(Dialect::Cargo, "git+https:"), Spec::External);
        assert_eq!(range(Npm, "~1.2.3"), some("1.2.3", "1.3"));
        use Dialect::Python as Py;
        assert_eq!(range(Py, ">=1.0,<2"), range(Npm, ">=1.0 <2"));
        assert_eq!(range(Py, "~=1.4.5"), some("1.4.5", "1.5"));
        assert_eq!(range(Py, "~=1.4"), some("1.4", "2"));
        assert_eq!(range(Py, "==1.2.*"), some("1.2", "1.3"));
        assert_eq!(Spec::parse(Py, "==1.2.3"), Spec::Exact(v("1.2.3")));
        assert_eq!(Spec::parse(Py, "1.2.3"), Spec::Exact(v("1.2.3")));
        assert_eq!(Spec::parse(Py, "==1.0"), Spec::Exact(v("1.0.0")));
        assert_eq!(Spec::parse(Py, "=== 2"), Spec::Exact(v("2.0.0")));
        assert_eq!(Spec::parse(Py, "== 2.0.0rc1"), Spec::Exact(v("2.0.0")));
        assert_eq!(range(Py, ">=3.8, !=3.9.1, <4.0.post1"), some("3.8", "4.0"));
        assert_eq!(range(Py, "^3.8"), some("3.8", "4"));
        assert_eq!(range(Py, "*"), (None, None, false));
        assert_eq!(Spec::parse(Py, "~=1"), Spec::Unreadable);
        assert_eq!(Spec::parse(Py, "1!2.0"), Spec::Unreadable);
        // `||` alternatives are not Python syntax: unreadable, not the first
        // alternative.
        assert_eq!(Spec::parse(Py, ">=1.0||<0.5"), Spec::Unreadable);
        assert_eq!(Spec::parse(Py, ">=1.0 || <0.5"), Spec::Unreadable);
        assert_eq!(Spec::parse(Py, "file:../x"), Spec::Local);
        assert_eq!(Spec::parse(Py, "git+https:"), Spec::External);
        assert_eq!(
            range(Py, ">=1.0 ; python_version < '3.9'"),
            (Some("1.0".into()), None, false)
        );
        assert_eq!(range(Npm, "~1.2"), some("1.2", "1.3"));
        assert_eq!(range(Npm, "~1"), some("1", "2"));
        assert_eq!(range(Npm, ">=18"), (Some("18".into()), None, false));
        assert_eq!(range(Npm, ">= 16.0.0 < 20"), some("16.0.0", "20"));
        assert_eq!(
            range(Npm, ">=14 <=18"),
            (Some("14".into()), Some("18".into()), true)
        );
        assert_eq!(range(Npm, "1.x"), some("1", "2"));
        assert_eq!(range(Npm, "1.2.x"), some("1.2", "1.3"));
        assert_eq!(range(Npm, "1.2"), some("1.2", "1.3"));
        assert_eq!(range(Npm, "*"), (None, None, false));
    }

    #[test]
    fn npm_alternatives_and_hyphens_report_the_hull() {
        use Dialect::Npm;
        assert_eq!(range(Npm, "^14 || ^16 || ^18"), some("14", "19"));
        assert_eq!(
            range(Npm, "1.2.3 - 2.3.4"),
            (Some("1.2.3".into()), Some("2.3.4".into()), true)
        );
        assert_eq!(range(Npm, "1.2.3 - 2.3"), some("1.2.3", "2.4"));
        assert_eq!(range(Npm, ">=1 || <0.5"), (None, None, false));
    }

    #[test]
    fn npm_non_version_specs_drop_their_text() {
        use Dialect::Npm;
        for local in [
            "file:../x",
            "link:../x",
            "workspace:*",
            "workspace:^1.0.0",
            "./local",
            "../x",
            "portal:../p",
        ] {
            assert_eq!(Spec::parse(Npm, local), Spec::Local, "{local}");
        }
        for external in [
            "git+https://github.com/acme/secret.git",
            "git@github.com:acme/secret.git",
            "https://example.com/x.tgz",
            "github:acme/secret",
            "acme/secret",
            "npm:other@^1.0.0",
        ] {
            assert_eq!(Spec::parse(Npm, external), Spec::External, "{external}");
        }
        for tag in ["latest", "next", "beta", "canary"] {
            assert_eq!(range(Npm, tag), (None, None, false), "{tag}");
        }
        assert_eq!(Spec::parse(Npm, "1.0.0-acmesecret.1"), Spec::Unreadable);
        assert_eq!(
            Spec::parse(Npm, "1.0.0-beta.1"),
            Spec::Exact(v("1.0.0-beta.1"))
        );
        assert_eq!(
            Spec::parse(Npm, "^1.0.0-acmesecret"),
            Spec::Range(Bounds {
                min: Some(v("1.0.0")),
                max: Some(v("2")),
                max_inclusive: false,
            })
        );
    }

    #[test]
    fn composer_constraints_read_like_composer() {
        use Dialect::Composer;
        assert_eq!(Spec::parse(Composer, "1.2.3"), Spec::Exact(v("1.2.3")));
        assert_eq!(range(Composer, "^7.4"), some("7.4", "8"));
        assert_eq!(range(Composer, "~7.4"), some("7.4", "8"));
        assert_eq!(range(Composer, "~7.4.1"), some("7.4.1", "7.5"));
        assert_eq!(
            range(Composer, ">=5.3.0"),
            (Some("5.3.0".into()), None, false)
        );
        assert_eq!(range(Composer, ">=5.3,<7"), some("5.3", "7"));
        assert_eq!(range(Composer, "5.6.*"), some("5.6", "5.7"));
        assert_eq!(range(Composer, "^7.2|^8.0"), some("7.2", "9"));
        assert_eq!(range(Composer, "^7.2 || ^8.0"), some("7.2", "9"));
        assert_eq!(range(Composer, "*"), (None, None, false));
        assert_eq!(range(Composer, "dev-master"), (None, None, false));
        assert_eq!(
            range(Composer, "dev-acme-secret-branch"),
            (None, None, false)
        );
        assert_eq!(range(Composer, "^1.0@dev"), some("1.0", "2"));
        assert_eq!(range(Composer, "1.x-dev as 1.0.0"), (None, None, false));
        assert_eq!(range(Composer, "^0.3"), some("0.3", "0.4"));
    }

    #[test]
    fn nuget_versions_and_intervals() {
        use Dialect::Nuget;
        assert_eq!(Spec::parse(Nuget, "13.0.3"), Spec::Exact(v("13.0.3")));
        assert_eq!(
            Spec::parse(Nuget, "6.0.0-preview.7.21377.19"),
            Spec::Exact(v("6.0.0-preview.7.21377.19"))
        );
        assert_eq!(Spec::parse(Nuget, "[1.0.0]"), Spec::Exact(v("1.0.0")));
        assert_eq!(range(Nuget, "[1.0,2.0)"), some("1.0", "2.0"));
        assert_eq!(range(Nuget, "(,2.0]"), (None, Some("2.0".into()), true));
        assert_eq!(range(Nuget, "[1.5,)"), (Some("1.5".into()), None, false));
        assert_eq!(range(Nuget, "1.*"), some("1", "2"));
        assert_eq!(range(Nuget, "1.2.*"), some("1.2", "1.3"));
        assert_eq!(range(Nuget, "*"), (None, None, false));
        assert_eq!(Spec::parse(Nuget, "1.0.0-acmesecret"), Spec::Unreadable);
        assert_eq!(Spec::parse(Nuget, "$(AcmeVersion)"), Spec::Unreadable);
        assert_eq!(Spec::parse(Nuget, "(1.0,abc]"), Spec::Unreadable);
        assert_eq!(Spec::parse(Nuget, "[abc,2.0)"), Spec::Unreadable);
        assert_eq!(Spec::parse(Nuget, "[1.0,2.*)"), Spec::Unreadable);
    }

    /// One documented status for a constraint with no bounds: `range`, no
    /// `min`, no `max`, in every dialect.
    #[test]
    fn unbounded_constraints_are_one_status() {
        let open = Spec::Range(Bounds::default());
        for raw in ["*", "latest", "x", "next"] {
            assert_eq!(Spec::parse(Dialect::Npm, raw), open, "npm {raw}");
        }
        for raw in [
            "*",
            "dev-master",
            "2.x-dev",
            "1.0.x-dev as 1.0.0",
            "dev-main#abc",
        ] {
            assert_eq!(Spec::parse(Dialect::Composer, raw), open, "composer {raw}");
        }
        for raw in ["*", "(,)"] {
            assert_eq!(Spec::parse(Dialect::Nuget, raw), open, "nuget {raw}");
        }
    }

    #[test]
    fn target_frameworks_become_a_family_and_a_version() {
        let tfm = |raw: &str| target_framework(raw).map(|(f, v)| (f, v.as_str().to_string()));
        assert_eq!(tfm("net8.0"), Some((Framework::Net, "8.0".into())));
        assert_eq!(tfm("net6.0-windows"), Some((Framework::Net, "6.0".into())));
        assert_eq!(tfm("net48"), Some((Framework::NetFramework, "4.8".into())));
        assert_eq!(
            tfm("net472"),
            Some((Framework::NetFramework, "4.7.2".into()))
        );
        assert_eq!(tfm("net35"), Some((Framework::NetFramework, "3.5".into())));
        assert_eq!(
            tfm("v4.5.2"),
            Some((Framework::NetFramework, "4.5.2".into()))
        );
        assert_eq!(
            tfm("netcoreapp3.1"),
            Some((Framework::NetCore, "3.1".into()))
        );
        assert_eq!(
            tfm("netstandard2.0"),
            Some((Framework::NetStandard, "2.0".into()))
        );
        assert_eq!(tfm("NET8.0"), Some((Framework::Net, "8.0".into())));
        for none in [
            "",
            "uap10.0",
            "xamarinios10",
            "$(Acme)",
            "net",
            "monoandroid90",
            "netacme",
        ] {
            assert_eq!(tfm(none), None, "{none}");
        }
    }
}
