//! What a page loads and where it posts, from the tags of its markup. One pass:
//! a tag that does not close ends the reading, so no file is read twice.

use crate::extract::FileInput;

use super::Seen;

const EXTENSIONS: &[&str] = &[
    "html", "htm", "xhtml", "vue", "svelte", "astro", "jsp", "cshtml", "erb", "ejs", "hbs", "twig",
    "njk", "liquid",
];

pub(super) fn wants(file: &FileInput) -> bool {
    EXTENSIONS
        .iter()
        .any(|extension| file.has_extension(extension))
        || file.name_lowercase().ends_with(".blade.php")
}

/// Relations of a `link` that a browser follows by itself.
pub(super) const LOADING_RELS: &[&str] = &[
    "stylesheet",
    "preload",
    "modulepreload",
    "preconnect",
    "dns-prefetch",
    "prefetch",
    "icon",
    "manifest",
];

/// Attributes that hold an address a page loads or sends to, by element.
const LOADING: &[(&str, &[&str])] = &[
    ("script", &["src"]),
    ("iframe", &["src"]),
    ("embed", &["src"]),
    ("object", &["data"]),
    ("form", &["action"]),
    ("button", &["formaction"]),
    ("input", &["formaction", "src"]),
    ("img", &["src", "srcset"]),
    ("source", &["src", "srcset"]),
    ("video", &["src", "poster"]),
    ("audio", &["src"]),
    ("track", &["src"]),
];

/// Elements whose content is not markup.
const RAW: &[&str] = &["script", "style", "textarea", "title"];

pub(super) fn read(text: &str, seen: &mut Seen) {
    let bytes = text.as_bytes();
    let mut at = frontmatter(text);
    let mut line = Line { at: 0, number: 1 };
    while let Some(found) = text[at..].find('<') {
        let start = at + found;
        let rest = &text[start..];
        let skipped = [
            ("<!--", "-->"),
            ("<%--", "--%>"),
            ("<%", "%>"),
            ("@*", "*@"),
        ]
        .iter()
        .find(|(open, _)| rest.starts_with(open));
        if let Some((open, close)) = skipped {
            let Some(end) = rest[open.len()..].find(close) else {
                return;
            };
            at = start + open.len() + end + close.len();
            continue;
        }
        if !bytes.get(start + 1).is_some_and(u8::is_ascii_alphabetic) {
            at = start + 1;
            continue;
        }
        let Some((tag, end)) = tag(text, start + 1) else {
            return;
        };
        seen.line = line.of(bytes, start);
        record(&tag, seen);
        at = end;
        if let Some(raw) = RAW.iter().find(|raw| tag.name == **raw) {
            let Some(close) = closing(bytes, at, raw) else {
                return;
            };
            at = close;
        }
    }
}

/// Counts lines from the last position asked for, which only moves on.
struct Line {
    at: usize,
    number: u64,
}

impl Line {
    fn of(&mut self, bytes: &[u8], position: usize) -> u64 {
        let passed = &bytes[self.at..position];
        self.number += passed.iter().filter(|byte| **byte == b'\n').count() as u64;
        self.at = position;
        self.number
    }
}

/// The end of the code block that an Astro file starts with.
fn frontmatter(text: &str) -> usize {
    if !text.starts_with("---") {
        return 0;
    }
    text[3..].find("\n---").map_or(0, |end| 3 + end + 4)
}

fn closing(bytes: &[u8], from: usize, name: &str) -> Option<usize> {
    let mut at = from;
    while let Some(found) = bytes[at..].windows(2).position(|pair| pair == b"</") {
        at += found + 2;
        let end = at + name.len();
        if bytes.get(at..end)?.eq_ignore_ascii_case(name.as_bytes()) {
            return Some(end);
        }
    }
    None
}

struct Tag<'a> {
    name: String,
    attributes: Vec<(String, &'a str)>,
}

impl<'a> Tag<'a> {
    fn get(&self, name: &str) -> Option<&'a str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| *value)
    }
}

/// The tag whose name starts at `at`, and where it ends. `None` when it does
/// not end in the file.
fn tag(text: &str, mut at: usize) -> Option<(Tag<'_>, usize)> {
    let bytes = text.as_bytes();
    let word = |from: usize| {
        let stop = |byte: &u8| byte.is_ascii_whitespace() || b"=>/\"'".contains(byte);
        bytes[from..].iter().position(stop).map(|n| from + n)
    };
    let end = word(at)?;
    let mut tag = Tag {
        name: text[at..end].to_ascii_lowercase(),
        attributes: Vec::new(),
    };
    at = end;
    loop {
        while bytes.get(at)?.is_ascii_whitespace() {
            at += 1;
        }
        match bytes[at] {
            b'>' => return Some((tag, at + 1)),
            b'/' | b'=' => at += 1,
            quote @ (b'"' | b'\'') => {
                at += 2 + bytes[at + 1..].iter().position(|byte| *byte == quote)?;
            }
            _ => {
                let end = word(at)?;
                let name = text[at..end].to_ascii_lowercase();
                at = end;
                while bytes.get(at)?.is_ascii_whitespace() {
                    at += 1;
                }
                if bytes[at] != b'=' {
                    tag.attributes.push((name, ""));
                    continue;
                }
                at += 1;
                while bytes.get(at)?.is_ascii_whitespace() {
                    at += 1;
                }
                let value = match bytes[at] {
                    quote @ (b'"' | b'\'') => {
                        let start = at + 1;
                        let len = bytes[start..].iter().position(|byte| *byte == quote)?;
                        at = start + len + 1;
                        &text[start..start + len]
                    }
                    _ => {
                        let start = at;
                        let stop = |byte: &u8| byte.is_ascii_whitespace() || *byte == b'>';
                        at += bytes[at..].iter().position(stop)?;
                        &text[start..at]
                    }
                };
                tag.attributes.push((name, value));
            }
        }
    }
}

fn record(tag: &Tag<'_>, seen: &mut Seen) {
    let url = |value: &str, seen: &mut Seen| {
        let first = value.trim().split([' ', ',']).next().unwrap_or("");
        match first.strip_prefix("//") {
            Some(rest) => seen.url(&format!("https://{rest}")),
            None => seen.url(first),
        }
    };
    if tag.name == "link" {
        let (rel, href) = (tag.get("rel").unwrap_or(""), tag.get("href").unwrap_or(""));
        let rel = rel.to_ascii_lowercase();
        if rel == "canonical" || (rel == "alternate" && tag.get("hreflang").is_some()) {
            seen.own_url(href);
        } else if rel
            .split_whitespace()
            .any(|word| LOADING_RELS.contains(&word))
        {
            url(href, seen);
        }
    } else if tag.name == "meta" {
        if tag.get("property") == Some("og:url") {
            seen.own_url(tag.get("content").unwrap_or(""));
        }
    } else if let Some((_, names)) = LOADING.iter().find(|(name, _)| *name == tag.name) {
        for value in names.iter().filter_map(|name| tag.get(name)) {
            url(value, seen);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::read;
    use crate::extractors::touchpoints::Seen;

    fn hosts(text: &str) -> Vec<(String, u64)> {
        let mut seen = Seen::default();
        read(text, &mut seen);
        let hosts = seen.hosts.into_iter();
        hosts.map(|(host, (_, line))| (host, line)).collect()
    }

    #[test]
    fn attributes_are_read_with_any_quotes_and_on_their_line() {
        let text = "<div data-a='>'>\n<IMG alt=\"a > b\" SRC=https://a.co/x>\n\
                    <script defer src='https://b.co/x'>if (a < b) '<img src=\"https://no.co\">'</script >\n\
                    <img srcset=\"https://c.co/1 1x, https://d.co/2 2x\"/>";
        let found = hosts(text);
        let expected = [("a.co", 2), ("b.co", 3), ("c.co", 4)];
        assert_eq!(found, expected.map(|(host, line)| (host.to_string(), line)));
    }

    #[test]
    fn a_link_loads_only_with_such_a_relation() {
        assert!(hosts("<link rel=license href=https://a.co>").is_empty());
        assert!(hosts("<a href=https://a.co>x</a>").is_empty());
        assert_eq!(
            hosts("<link rel='shortcut icon' href=https://a.co>").len(),
            1
        );
    }

    #[test]
    fn an_open_tag_quote_or_comment_ends_the_reading() {
        for text in [
            "<img src=\"https://a.co",
            "<!-- <img src=https://a.co>",
            "<",
            "<a",
            "<script>",
        ] {
            assert!(hosts(text).is_empty(), "{text}");
        }
    }
}
