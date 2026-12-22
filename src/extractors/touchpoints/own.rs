//! Files that say where the product itself lives: `CNAME`, `robots.txt`, a
//! sitemap and `homepage` of a `package.json`. Other places say it too:
//! `hosts::names_itself`, `markup` and `wrangler`.

use serde_json::Value;

use crate::extract::FileInput;

use super::Seen;

fn is_sitemap(name: &str) -> bool {
    name.starts_with("sitemap") && (name.ends_with(".xml") || name.ends_with(".txt"))
}

pub(super) fn wants(file: &FileInput) -> bool {
    file.has_name("CNAME") || file.has_name("robots.txt") || is_sitemap(&file.name_lowercase())
}

pub(super) fn read(file: &FileInput, text: &str, seen: &mut Seen) {
    if file.has_name("CNAME") {
        seen.own_url(text.lines().next().unwrap_or(""));
    } else if file.has_name("robots.txt") {
        for line in text.lines() {
            if let Some((name, value)) = line.split_once(':') {
                if name.trim().eq_ignore_ascii_case("sitemap") {
                    seen.own_url(value);
                }
            }
        }
    } else if is_sitemap(&file.name_lowercase()) {
        // Every entry of a sitemap is on the site itself.
        let first = text
            .split_once("<loc>")
            .and_then(|(_, rest)| rest.split('<').next());
        seen.own_url(first.unwrap_or(""));
    } else if file.has_name("package.json") {
        let homepage = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
            .ok()
            .and_then(|root| root.get("homepage")?.as_str().map(str::to_string));
        seen.own_url(&homepage.unwrap_or_default());
    }
}
