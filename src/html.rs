//! The HTML report: one self-contained file that renders the Report's JSON.
//!
//! The page holds the JSON as data and a generic renderer that walks it, so a
//! new section appears without any change here. It loads nothing from the
//! network: CSS and JS are inline. Labels are in `report.html`, in one table
//! with a Japanese and an English column.

const TEMPLATE: &str = include_str!("html/report.html");
const PLACEHOLDER: &str = "__CODECENSUS_DATA__";

/// Renders the page for `json`, the text of a Report.
pub fn render_html(json: &str) -> String {
    TEMPLATE.replacen(PLACEHOLDER, &embed(json), 1)
}

/// Makes JSON safe inside a `<script>` element: `<` becomes `<`, which
/// JSON parses back to `<`, so `</script>` and `<!--` cannot occur in the data.
fn embed(json: &str) -> String {
    json.replace('<', "\\u003c")
}
