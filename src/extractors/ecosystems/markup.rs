//! Reading config and markup files: XML roots and `<% %>` blocks.

use roxmltree::Document;

use crate::extractors::manifests::xml;

/// Counts of the `<% ... %>` blocks in a JSP or an ASP.NET page.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct Blocks {
    /// `<% ... %>`.
    pub code: u64,
    /// `<%= ... %>` and `<%: ... %>` (an HTML-encoded expression).
    pub expressions: u64,
    /// `<%! ... %>`.
    pub declarations: u64,
    /// `<%# ... %>` and `<%$ ... %>` (an expression builder).
    pub bindings: u64,
    /// `<%@ ... %>`.
    pub directives: u64,
}

/// Counts the blocks. A `<%-- ... --%>` comment is skipped. Only the markers
/// are read: nothing of a block's content is kept.
pub(super) fn blocks(text: &str) -> Blocks {
    let mut found = Blocks::default();
    let mut rest = text;
    while let Some(at) = rest.find("<%") {
        let after = &rest[at + 2..];
        let (counter, end): (Option<&mut u64>, &str) = match after.as_bytes().first() {
            Some(b'-') if after.starts_with("--") => (None, "--%>"),
            Some(b'@') => (Some(&mut found.directives), "%>"),
            Some(b'=' | b':') => (Some(&mut found.expressions), "%>"),
            Some(b'!') => (Some(&mut found.declarations), "%>"),
            Some(b'#' | b'$') => (Some(&mut found.bindings), "%>"),
            _ => (Some(&mut found.code), "%>"),
        };
        if let Some(counter) = counter {
            *counter += 1;
        }
        rest = match after.find(end) {
            Some(close) => &after[close + end.len()..],
            None => "",
        };
    }
    found
}

/// A parsed XML file: the root element's local name and namespace, and
/// whether an element with a given local name appears anywhere.
pub(super) struct Xml<'a> {
    doc: Document<'a>,
}

impl<'a> Xml<'a> {
    pub fn parse(text: &'a str) -> Option<Self> {
        xml::parse(text).map(|doc| Self { doc })
    }

    pub fn root(&self) -> &str {
        self.doc.root_element().tag_name().name()
    }

    pub fn root_namespace(&self) -> &str {
        self.doc.root_element().tag_name().namespace().unwrap_or("")
    }

    pub fn has_element(&self, name: &str) -> bool {
        self.doc
            .descendants()
            .any(|n| n.is_element() && n.tag_name().name() == name)
    }
}

#[cfg(test)]
mod tests {
    use super::{blocks, Blocks};

    #[test]
    fn counts_each_kind_of_block_and_skips_comments() {
        let b = blocks(
            "<%@ page %><% a(); %><%= x %><%! int y; %><%# Eval() %><%: e %><%$ r %><%-- <% hidden %> --%><% b(); %>",
        );
        assert_eq!(
            b,
            Blocks {
                code: 2,
                expressions: 2,
                declarations: 1,
                bindings: 2,
                directives: 1
            }
        );
    }

    #[test]
    fn an_unclosed_block_ends_the_scan() {
        assert_eq!(blocks("<% a(); <% b(").code, 1);
    }
}
