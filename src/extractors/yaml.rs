//! A line reader for the YAML the touchpoints care about: block mappings and
//! lists, as `key: value` entries with their path. Flow style, anchors and
//! multi-line scalars are not interpreted; a block scalar's lines are skipped.
//! Nothing is evaluated.

use std::rc::Rc;

/// One `key: value` line, or a list item with a bare value (empty `key`).
pub(in crate::extractors) struct Entry {
    /// Document index, bumped at each `---`.
    pub doc: usize,
    pub key: String,
    /// Keys above this one. Shared, so a long key is held once and not once
    /// for every entry below it.
    pub parents: Vec<Rc<str>>,
    pub value: String,
    /// One of several: an item of a list, or a key of one.
    pub in_list: bool,
    /// 1-based line of this entry in the file.
    pub line: u64,
}

impl Entry {
    /// Nesting depth: the number of keys above this one.
    pub fn depth(&self) -> usize {
        self.parents.len()
    }

    /// Keys above this one, then the key, joined with `.`.
    pub fn path(&self) -> String {
        let mut keys: Vec<&str> = self.parents.iter().map(|key| &**key).collect();
        if !self.key.is_empty() {
            keys.push(&self.key);
        }
        keys.join(".")
    }

    /// The nth key above this one, from the top.
    pub fn parent(&self, n: usize) -> Option<&str> {
        self.parents.get(n).map(|key| &**key)
    }
}

fn unquote(raw: &str) -> &str {
    let raw = raw.trim();
    for quote in ['"', '\''] {
        if raw.len() >= 2 && raw.starts_with(quote) && raw.ends_with(quote) {
            return &raw[1..raw.len() - 1];
        }
    }
    raw
}

/// Cuts a ` #` comment from a value. A `#` inside quotes is a part of it.
fn strip_comment(value: &str) -> &str {
    let value = value.trim();
    if let Some(quote) = value.chars().next().filter(|c| matches!(c, '"' | '\'')) {
        let close = value[1..].find(quote).map(|at| at + 2);
        return match close {
            Some(close)
                if value[close..].trim_start().starts_with('#')
                    && !value[close..].contains(quote) =>
            {
                &value[..close]
            }
            _ => value,
        };
    }
    match value.find(" #") {
        Some(at) => value[..at].trim_end(),
        None => value,
    }
}

/// YAML allows no longer key on the line of its value.
const MAX_KEY: usize = 1024;

/// Splits `key: value`. The colon must be followed by a space or end the
/// line, so `http://x` is not a mapping.
fn split_pair(content: &str) -> Option<(&str, &str)> {
    let bytes = content.as_bytes();
    let (start, key_end) = if content.starts_with(['"', '\'']) {
        let quote = bytes[0];
        let close = content[1..].find(quote as char)? + 1;
        (1, close)
    } else {
        (0, content.find(':')?)
    };
    let after = if start == 1 { key_end + 1 } else { key_end };
    let rest = content.get(after..)?;
    let rest = rest.strip_prefix(':')?;
    if !(rest.is_empty() || rest.starts_with(' ') || rest.starts_with('\t')) {
        return None;
    }
    if content[start..key_end].chars().nth(MAX_KEY).is_some() {
        return None;
    }
    Some((&content[start..key_end], rest.trim()))
}

pub(in crate::extractors) fn entries(text: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut stack: Vec<(usize, Rc<str>)> = Vec::new();
    let mut doc = 0;
    let mut block_indent: Option<usize> = None;
    let mut list_indent: Option<usize> = None;
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim_end();
        let content = line.trim_start();
        if content.is_empty() {
            continue;
        }
        let mut indent = line.len() - content.len();
        if let Some(limit) = block_indent {
            if indent > limit {
                continue;
            }
            block_indent = None;
        }
        if content.starts_with('#') {
            continue;
        }
        if content == "---" || content.starts_with("--- ") || content == "..." {
            doc += 1;
            stack.clear();
            list_indent = None;
            continue;
        }
        let mut content = content;
        let mut is_item = false;
        while content == "-" || content.starts_with("- ") {
            is_item = true;
            let rest = content[1..].trim_start();
            indent += content.len() - rest.len();
            content = rest;
        }
        while stack.last().is_some_and(|(at, _)| *at >= indent) {
            stack.pop();
        }
        list_indent = list_indent.filter(|list| *list <= indent);
        if is_item {
            list_indent = list_indent.or(Some(indent));
        }
        let in_list = list_indent.is_some();
        let parents: Vec<Rc<str>> = stack.iter().map(|(_, k)| Rc::clone(k)).collect();
        match split_pair(content) {
            Some((key, value)) => {
                let key = unquote(key).to_string();
                let value = strip_comment(value);
                let opens_block = value.starts_with(['|', '>']);
                let value = unquote(value).to_string();
                if opens_block {
                    block_indent = Some(indent);
                }
                if value.is_empty() && !opens_block {
                    stack.push((indent, key.as_str().into()));
                }
                out.push(Entry {
                    doc,
                    key,
                    parents,
                    value: if opens_block { String::new() } else { value },
                    in_list,
                    line: index as u64 + 1,
                });
            }
            None if is_item || !content.is_empty() => {
                let value = unquote(strip_comment(content)).to_string();
                out.push(Entry {
                    doc,
                    key: String::new(),
                    parents,
                    value,
                    in_list,
                    line: index as u64 + 1,
                });
            }
            None => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::entries;

    #[test]
    fn nests_by_indent_and_keeps_url_values_whole() {
        let list = entries(
            "spring:\n  datasource:\n    url: jdbc:mysql://h/x # c\n    username: 'u'\n  profiles:\n    active: dev\nserver:\n  port: 8080\n",
        );
        let pairs: Vec<(String, &str)> =
            list.iter().map(|e| (e.path(), e.value.as_str())).collect();
        let has = |path: &str, value: &str| pairs.contains(&(path.to_string(), value));
        assert!(has("spring.datasource.url", "jdbc:mysql://h/x"));
        assert!(has("spring.datasource.username", "u"));
        assert!(has("spring.profiles.active", "dev"));
        assert!(has("server.port", "8080"));
    }

    #[test]
    fn list_items_and_documents() {
        let list = entries("a: 1\n---\nitems:\n  - name: x\n    image: y\n  - plain\n");
        assert_eq!(list[0].doc, 0);
        let image = list.iter().find(|e| e.key == "image").unwrap();
        assert_eq!((image.doc, image.path().as_str()), (1, "items.image"));
        assert!(list.iter().any(|e| e.key.is_empty() && e.value == "plain"));
    }

    #[test]
    fn block_scalars_are_skipped() {
        let list = entries("run: |\n  a: b\n  c: d\nnext: 1\n");
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].path(), "next");
    }

    #[test]
    fn a_line_over_the_key_limit_of_yaml_is_not_a_mapping() {
        let long = "k".repeat(1025);
        let list = entries(&format!("{long}:\n  b: 1\n{}: 2\n", &long[1..]));
        let keys: Vec<(usize, usize)> = list.iter().map(|e| (e.key.len(), e.depth())).collect();
        assert_eq!(keys, [(0, 0), (1, 0), (1024, 0)]);
    }
}
