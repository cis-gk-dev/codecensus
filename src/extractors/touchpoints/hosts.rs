//! External hosts. A URL literal is cut to its host, the host is sorted by the
//! `HOSTS` table in `vendors`, and a host no row matches is kept as a name to
//! count (and to list in `plain`). Path, query, port and user are dropped.

use super::names::Hit;
use super::vendors::HOSTS;

/// Stands for a part of a string that is only known at run time.
const RUNTIME: char = '\u{1}';

/// A host the scanned code names, and what the table makes of it.
pub(super) struct External {
    pub host: String,
    pub hits: Vec<Hit>,
}

/// Replaces `${...}`, `{...}`, `\(...)`, `$name` and `%s` with [`RUNTIME`].
fn mark_runtime(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    let mut out = String::with_capacity(value.len());
    let mut i = 0;
    let skip_group = |mut at: usize, open: char, close: char| {
        let mut depth = 0;
        while at < chars.len() {
            if chars[at] == open {
                depth += 1;
            } else if chars[at] == close {
                depth -= 1;
                if depth == 0 {
                    return at + 1;
                }
            }
            at += 1;
        }
        chars.len()
    };
    while i < chars.len() {
        let next = chars.get(i + 1).copied();
        match (chars[i], next) {
            ('$', Some('{')) => {
                i = skip_group(i + 1, '{', '}');
                out.push(RUNTIME);
            }
            ('$' | '\\', Some('(')) => {
                i = skip_group(i + 1, '(', ')');
                out.push(RUNTIME);
            }
            ('{', _) => {
                i = skip_group(i, '{', '}');
                out.push(RUNTIME);
            }
            ('<', _) => {
                i = skip_group(i, '<', '>');
                out.push(RUNTIME);
            }
            ('$', Some(c)) if c.is_ascii_alphabetic() || c == '_' => {
                i += 1;
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                out.push(RUNTIME);
            }
            ('%', Some('s' | 'd' | '@')) => {
                i += 2;
                out.push(RUNTIME);
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// The host and path of a value that starts with an `http`, `https`, `ws` or
/// `wss` URL. A host with a runtime part keeps the literal domain after it
/// (`https://${id}.vendor.com` is `vendor.com`); with none it is not a host.
fn split(value: &str) -> Option<(String, String)> {
    let value = value.trim();
    if value.len() > 2048 {
        return None;
    }
    let (scheme, rest) = value.split_once("://")?;
    if !["http", "https", "ws", "wss"]
        .iter()
        .any(|known| scheme.eq_ignore_ascii_case(known))
    {
        return None;
    }
    let rest = mark_runtime(rest);
    // `https://acme.io/a, as published` is a sentence, `https://a https://b` a list.
    let mut words = rest.split_whitespace().skip(1);
    if words.next().is_some_and(|word| !word.contains("://")) {
        return None;
    }
    let end = rest
        .find(|c: char| matches!(c, '/' | '?' | '#' | '"' | '\'' | '\\' | ',') || c.is_whitespace())
        .unwrap_or(rest.len());
    let (authority, path) = rest.split_at(end);
    let host = authority.rsplit('@').next().unwrap_or("");
    let host = host.split(':').next().unwrap_or("");
    let host = match host.rfind(RUNTIME) {
        Some(at) => host[at + 1..].strip_prefix('.')?,
        None => host,
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    Some((
        host.trim_start_matches("www.").to_string(),
        path.to_string(),
    ))
}

const RESERVED_DOMAINS: &[&str] = &[
    "example.com",
    "example.org",
    "example.net",
    "localhost",
    "local",
    "internal",
    "localdomain",
    "lan",
    "test",
    "example",
    "invalid",
    "arpa",
];

/// Labels that only stand in for a name the reader is to fill in.
const PLACEHOLDER_LABELS: &[&str] = &[
    "your-domain",
    "yourdomain",
    "your-app",
    "yourapp",
    "your-site",
    "yoursite",
    "your-project",
    "your-server",
    "mydomain",
    "domain",
    "host",
];

/// XML namespaces, schema hosts, license texts and package registries: a URL
/// there is an identifier or a build input, not a system the software uses.
const NOT_SYSTEMS: &[&str] = &[
    "w3.org",
    "xmlsoap.org",
    "oasis-open.org",
    "schemas.microsoft.com",
    "schemas.android.com",
    "schemas.openxmlformats.org",
    "json-schema.org",
    "json.schemastore.org",
    "schemastore.org",
    "schema.org",
    "purl.org",
    "ns.adobe.com",
    "java.sun.com",
    "xmlns.jcp.org",
    "jakarta.ee",
    "springframework.org",
    "hibernate.org",
    "maven.apache.org",
    "logging.apache.org",
    "ogp.me",
    "sitemaps.org",
    "opengis.net",
    "xml.org",
    "dublincore.org",
    "opensource.org",
    "creativecommons.org",
    "gnu.org",
    "spdx.org",
    "mozilla.org/mpl",
    "choosealicense.com",
    "registry.npmjs.org",
    "npmjs.com",
    "registry.yarnpkg.com",
    "npm.pkg.github.com",
    "pypi.org",
    "files.pythonhosted.org",
    "crates.io",
    "index.crates.io",
    "static.crates.io",
    "repo.maven.apache.org",
    "repo1.maven.org",
    "maven.google.com",
    "plugins.gradle.org",
    "services.gradle.org",
    "repo.spring.io",
    "jitpack.io",
    "nuget.org",
    "packagist.org",
    "rubygems.org",
    "pub.dev",
    "proxy.golang.org",
];

fn is_under(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|head| head.ends_with('.'))
}

fn is_ipv4(host: &str) -> bool {
    host.split('.').count() == 4 && host.split('.').all(|part| part.parse::<u8>().is_ok())
}

fn is_private_ipv4(host: &str) -> bool {
    let parts: Vec<u8> = host.split('.').filter_map(|p| p.parse().ok()).collect();
    matches!(
        parts.as_slice(),
        [0 | 10 | 127, ..] | [192, 168, ..] | [169, 254, ..] | [172, 16..=31, ..]
    ) || matches!(
        parts.as_slice(),
        [192, 0, 2, _] | [198, 51, 100, _] | [203, 0, 113, _] | [255, 255, 255, 255]
    )
}

fn is_name(host: &str) -> bool {
    host.contains('.')
        && host.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
        && host.rsplit('.').next().is_some_and(|top| {
            top.len() >= 2
                && top.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                && top.starts_with(|c: char| c.is_ascii_alphabetic())
        })
}

/// The domain a company registers: `api.acme.io` is `acme.io`, and
/// `api.acme.co.jp` is `acme.co.jp`.
fn registered(host: &str) -> &str {
    let dots: Vec<usize> = host.rmatch_indices('.').map(|(at, _)| at).collect();
    let country = dots.first().is_some_and(|at| host.len() - at == 3);
    let short_second = dots.len() > 1 && dots[0] - dots[1] <= 4;
    let keep = if country && short_second { 2 } else { 1 };
    dots.get(keep).map_or(host, |at| &host[at + 1..])
}

/// Domains under which a vendor runs many services: `fonts.googleapis.com` says
/// nothing of `maps.googleapis.com`.
const PLATFORMS: &[&str] = &[
    "google.com",
    "googleapis.com",
    "amazonaws.com",
    "microsoft.com",
    "windows.net",
    "facebook.com",
];

/// What the table names at other hosts of the same registered domain. None for
/// a platform of many services.
pub(super) fn siblings(host: &str) -> impl Iterator<Item = Hit> + '_ {
    let domain = registered(host);
    HOSTS
        .iter()
        .filter(move |(row, _, _)| registered(row) == domain && !PLATFORMS.contains(&domain))
        .map(|(_, _, hit)| *hit)
}

/// Hosts that many projects share: an address there is not a product's own.
const SHARED: &[&str] = &[
    "github.com",
    "gitlab.com",
    "bitbucket.org",
    "codeberg.org",
    "npmjs.com",
    "notion.site",
    "google.com",
];

/// Names of settings that hold the product's own address, in upper case and
/// without `_`.
const SELF_NAMES: &[&str] = &[
    "SITEURL",
    "SITEORIGIN",
    "SITEBASEURL",
    "SITEDOMAIN",
    "APPURL",
    "APPORIGIN",
    "APPBASEURL",
    "PUBLICURL",
    "PUBLICORIGIN",
    "PUBLICBASEURL",
    "WEBSITEURL",
    "CANONICALURL",
    "CANONICALORIGIN",
    "HOMEPAGEURL",
    "SELFURL",
    "NEXTAUTHURL",
    "BETTERAUTHURL",
    "METADATABASE",
];

/// True for the name of a setting that holds the product's own address,
/// whatever its case and with the prefix a bundler asks for.
pub(super) fn names_itself(name: &str) -> bool {
    if name.len() > 60 {
        return false;
    }
    let name: String = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    [
        "",
        "NEXTPUBLIC",
        "NUXTPUBLIC",
        "NUXT",
        "VITE",
        "REACTAPP",
        "PUBLIC",
    ]
    .iter()
    .filter_map(|prefix| name.strip_prefix(prefix))
    .any(|rest| SELF_NAMES.contains(&rest))
}

/// True for a name that only the settings of the product itself have. A partner
/// in a list can have a `siteUrl` too.
pub(super) fn names_only_itself(name: &str) -> bool {
    names_itself(name)
        && (!name.contains(|c: char| c.is_ascii_lowercase())
            || matches!(name, "metadataBase" | "nextAuthUrl" | "betterAuthUrl"))
}

/// The product's own host in a value: a URL, or a bare host such as the line of
/// a `CNAME` file or the pattern of a route (`acme.io/*`).
pub(super) fn own(value: &str) -> Option<String> {
    let value = value.trim();
    let found = if value.contains("://") {
        external(value)?
    } else {
        let bare = value.trim_start_matches("*.");
        external(&format!("https://{bare}"))?
    };
    let shared = SHARED.iter().any(|domain| is_under(&found.host, domain));
    (found.hits.is_empty() && !shared).then_some(found.host)
}

/// The external host a value names, or `None` when it names none: no URL, a
/// local or reserved name, or one of [`NOT_SYSTEMS`].
pub(super) fn external(value: &str) -> Option<External> {
    let (host, path) = split(value)?;
    let public_ip = is_ipv4(&host) && !is_private_ipv4(&host);
    if !public_ip {
        if is_ipv4(&host) || !is_name(&host) {
            return None;
        }
        let excluded =
            RESERVED_DOMAINS
                .iter()
                .chain(NOT_SYSTEMS)
                .any(|domain| match domain.split_once('/') {
                    Some((domain, prefix)) => {
                        is_under(&host, domain)
                            && path
                                .trim_start_matches('/')
                                .to_ascii_lowercase()
                                .starts_with(prefix)
                    }
                    None => is_under(&host, domain),
                });
        let license = is_under(&host, "apache.org") && path.starts_with("/licenses");
        let placeholder = host
            .split('.')
            .any(|label| PLACEHOLDER_LABELS.contains(&label) || label.starts_with("xxx"));
        if excluded || license || placeholder {
            return None;
        }
    }
    let mut hits = Vec::new();
    for (domain, prefix, hit) in HOSTS {
        if is_under(&host, domain) && path.starts_with(prefix) && !hits.contains(hit) {
            hits.push(*hit);
        }
    }
    Some(External { host, hits })
}

#[cfg(test)]
mod tests {
    use super::{external, names_itself, own, registered, siblings};
    use crate::extractors::touchpoints::names::Hit;
    use crate::report::{CloudKind, ProviderKind as E, StorageKind};

    fn host(value: &str) -> Option<String> {
        external(value).map(|found| found.host)
    }

    fn hits(value: &str) -> Vec<Hit> {
        external(value).map(|found| found.hits).unwrap_or_default()
    }

    #[test]
    fn a_host_shares_the_registered_domain_of_its_vendor() {
        assert_eq!(registered("api.acme.io"), "acme.io");
        assert_eq!(registered("api.acme.co.jp"), "acme.co.jp");
        assert_eq!(registered("shop.acme.jp"), "acme.jp");
        assert!(siblings("eu.posthog.com").any(|hit| hit == Hit::Provider(E::Posthog)));
        assert_eq!(siblings("posthog.acme.io").count(), 0);
        assert_eq!(siblings("fonts.googleapis.com").count(), 0);
    }

    #[test]
    fn an_exact_api_host_names_the_provider() {
        assert_eq!(
            hits("https://api.openai.com/v1/responses"),
            vec![Hit::Provider(E::Openai)]
        );
        assert_eq!(
            hits("wss://api.x.ai/v1/realtime"),
            vec![Hit::Provider(E::Xai)]
        );
        assert_eq!(
            hits("https://discord.com/api/webhooks/1"),
            vec![Hit::Provider(E::Discord)]
        );
        assert_eq!(
            hits("https://${account}.r2.cloudflarestorage.com"),
            vec![Hit::Storage(StorageKind::CloudflareR2)]
        );
        assert_eq!(
            hits("https://api.cloudflare.com/client/v4"),
            vec![Hit::Cloud(CloudKind::Cloudflare)]
        );
    }

    #[test]
    fn a_lookalike_or_a_plain_link_is_not_the_provider() {
        for value in [
            "https://notapi.openai.com.acme.io/x",
            "https://discord.com/invite/abc",
            "https://acme-openai.com",
        ] {
            assert_eq!(hits(value), vec![], "{value}");
            assert!(host(value).is_some(), "{value}");
        }
        for value in [
            "https://acme.io/a.txt, as published",
            "https://acme.io is the site",
        ] {
            assert_eq!(host(value), None, "{value}");
        }
        assert_eq!(
            host("https://acme.io https://b.io").as_deref(),
            Some("acme.io")
        );
        for value in ["openai", "see https://api.openai.com", "api.openai.com"] {
            assert_eq!(host(value), None, "{value}");
        }
    }

    #[test]
    fn a_setting_names_the_product_itself() {
        for name in ["SITE_URL", "siteUrl", "NEXT_PUBLIC_APP_URL", "PUBLIC_URL"] {
            assert!(names_itself(name), "{name}");
        }
        for name in ["BASE_URL", "API_URL", "baseURL", "WEBSITE", "URL"] {
            assert!(!names_itself(name), "{name}");
        }
        assert_eq!(own("*.acme.io/*").as_deref(), Some("acme.io"));
        assert_eq!(own("https://github.com/acme/a"), None);
        assert_eq!(own("https://api.openai.com"), None);
    }

    #[test]
    fn a_host_keeps_no_port_user_path_or_www() {
        assert_eq!(
            host("https://u:p@www.Acme.io:8443/a?b=c").as_deref(),
            Some("acme.io")
        );
        assert_eq!(
            host("https://{region}.acme.io/x").as_deref(),
            Some("acme.io")
        );
        assert_eq!(host("http://8.8.8.8/x").as_deref(), Some("8.8.8.8"));
    }

    #[test]
    fn local_reserved_schema_registry_and_runtime_hosts_are_not_external() {
        for value in [
            "http://localhost:3000",
            "http://127.0.0.1:80",
            "http://192.168.1.10/x",
            "http://db:5432",
            "https://example.com/x",
            "https://billing.acme.internal",
            "https://api.acme.test",
            "http://www.w3.org/2000/svg",
            "http://schemas.android.com/apk/res/android",
            "https://json-schema.org/draft",
            "http://www.apache.org/licenses/LICENSE-2.0",
            "https://registry.npmjs.org/left-pad",
            "https://your-domain.com",
            "https://${host}/x",
            "https://api.${host}/x",
            "https://",
            "http://x",
        ] {
            assert_eq!(host(value), None, "{value}");
        }
    }
}
