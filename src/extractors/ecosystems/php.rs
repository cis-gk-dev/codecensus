//! PHP: frameworks, removed APIs, superglobals, procedural against object
//! oriented code, `eval`, dynamic includes, short open tags and `global`.
//!
//! Source is read with `tree-sitter-php`, so a name in a comment or a string is
//! not a hit. Frameworks come from `use` declarations, `extends` clauses and
//! framework-only calls; a function name is decided by [`removed_api`] and
//! [`is_wordpress_function`], exact tables, never by prefix. A function the
//! file declares itself (a polyfill `function split()`) is not a call of the
//! removed one.

use std::collections::BTreeSet;

use tree_sitter::Node;

use crate::extract::{Failure, FileInput};
use crate::extractors::graph::php::{include_path, is_include};
use crate::extractors::parse::syntax_tree;
use crate::report::{PhpCount, PhpFacts, PhpIndicator, PhpRemovedApi, PhpSuperglobal};

pub(super) type Found = super::Found<PhpIndicator, PhpRemovedApi, PhpSuperglobal, PhpCount>;

const EXTENSIONS: &[&str] = &["php", "phtml", "php3", "php4", "php5", "php7"];

pub(super) fn fold(found: Found, facts: &mut PhpFacts) {
    super::fold(
        found,
        &mut facts.source_files,
        &mut facts.indicators,
        &mut facts.removed_apis,
        &mut facts.superglobals,
        &mut facts.counts,
    );
}

pub(super) fn wants(file: &FileInput) -> bool {
    is_source(file) || file.has_name("artisan") || is_symfony_console(file)
}

fn is_source(file: &FileInput) -> bool {
    EXTENSIONS.iter().any(|e| file.has_extension(e))
}

fn is_symfony_console(file: &FileInput) -> bool {
    file.has_name("console") && file.in_dir("bin")
}

pub(super) fn read(file: &FileInput, text: &str) -> Result<Found, Failure> {
    let mut found = Found::new(is_source(file));
    if file.has_name("artisan") {
        found.present(PhpIndicator::Laravel);
    }
    if is_symfony_console(file) {
        found.present(PhpIndicator::Symfony);
    }
    if is_source(file) {
        let name = file.name_lowercase();
        if name == "wp-config.php" || name == "wp-config-sample.php" {
            found.present(PhpIndicator::Wordpress);
        }
        read_source(file, text, &mut found)?;
    }
    Ok(found)
}

fn read_source(file: &FileInput, text: &str, found: &mut Found) -> Result<(), Failure> {
    let grammar = tree_sitter_php::LANGUAGE_PHP.into();
    let tree = syntax_tree(file, &grammar).ok_or_else(Failure::parse)?;
    let root = tree.root_node();
    found.syntax_errors = root.has_error();
    let source = text.as_bytes();
    let mut declared = BTreeSet::new();
    declared_functions(root, source, &mut declared);
    walk(root, source, &declared, found);
    Ok(())
}

fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

/// The lowercase names of the functions the file declares.
fn declared_functions(root: Node<'_>, source: &[u8], names: &mut BTreeSet<String>) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.kind() == "function_definition" {
            if let Some(name) = node.child_by_field_name("name") {
                names.insert(text(name, source).to_ascii_lowercase());
            }
        }
        let mut cursor = node.walk();
        let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
}

fn walk(root: Node<'_>, source: &[u8], declared: &BTreeSet<String>, found: &mut Found) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "php_tag" if text(node, source) == "<?" => found.count(PhpCount::ShortOpenTags, 1),
            "function_definition" => found.count(PhpCount::ProceduralFunctions, 1),
            "method_declaration" => found.count(PhpCount::Methods, 1),
            "class_declaration"
            | "interface_declaration"
            | "trait_declaration"
            | "enum_declaration" => {
                found.count(PhpCount::Types, 1);
                let mut cursor = node.walk();
                for clause in node.children(&mut cursor) {
                    if clause.kind() == "base_clause" {
                        let mut names = clause.walk();
                        for base in clause.children(&mut names) {
                            if let Some(indicator) = indicator_for_base(text(base, source)) {
                                found.evidence(indicator, 1);
                            }
                        }
                    }
                }
            }
            "namespace_use_declaration" => {
                for root in use_roots(text(node, source)) {
                    if let Some(indicator) = indicator_for_namespace(root) {
                        found.evidence(indicator, 1);
                    }
                }
                continue;
            }
            "global_declaration" => found.count(PhpCount::GlobalStatements, 1),
            "variable_name" => {
                if let Some(superglobal) = superglobal(text(node, source)) {
                    found.namespace(superglobal);
                }
            }
            "function_call_expression" => call(node, source, declared, found),
            "scoped_call_expression" => scoped_call(node, source, found),
            "eval_expression" => found.count(PhpCount::Eval, 1),
            kind if is_include(kind) => {
                let argument = {
                    let mut cursor = node.walk();
                    let first = node.children(&mut cursor).find(Node::is_named);
                    first
                };
                if argument.is_some_and(|a| include_path(a, source).is_none()) {
                    found.count(PhpCount::DynamicIncludes, 1);
                }
            }
            _ => {}
        }
        let mut cursor = node.walk();
        let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
}

fn call(node: Node<'_>, source: &[u8], declared: &BTreeSet<String>, found: &mut Found) {
    let Some(function) = node.child_by_field_name("function") else {
        return;
    };
    let Some(name) = global_function_name(function, source) else {
        return;
    };
    if name == "eval" {
        found.count(PhpCount::Eval, 1);
    }
    if declared.contains(&name) {
        return;
    }
    if let Some(api) = removed_api(&name) {
        found.annotate(api);
    }
    if is_wordpress_function(&name) {
        found.evidence(PhpIndicator::Wordpress, 1);
    }
}

fn scoped_call(node: Node<'_>, source: &[u8], found: &mut Found) {
    let (Some(scope), Some(name)) = (
        node.child_by_field_name("scope"),
        node.child_by_field_name("name"),
    ) else {
        return;
    };
    if scope.kind() != "name" {
        return;
    }
    let (scope, name) = (text(scope, source), text(name, source));
    if scope.eq_ignore_ascii_case("Yii") {
        found.evidence(PhpIndicator::Yii, 1);
    } else if scope.eq_ignore_ascii_case("App") && name.eq_ignore_ascii_case("uses") {
        found.evidence(PhpIndicator::Cakephp, 1);
    }
}

/// The lowercase name of a function in the global namespace: `mysql_query` or
/// `\mysql_query`. `Foo\split` is another function and has none.
fn global_function_name(function: Node<'_>, source: &[u8]) -> Option<String> {
    if !matches!(function.kind(), "name" | "qualified_name") {
        return None;
    }
    let name = text(function, source);
    let name = name.strip_prefix('\\').unwrap_or(name);
    (!name.contains('\\')).then(|| name.to_ascii_lowercase())
}

/// `Illuminate` from `use Illuminate\Support\Str;`, one per clause of
/// `use A\B, C\D;` and of a group `use A\{B, C};`.
fn use_roots(declaration: &str) -> Vec<&str> {
    let body = declaration.trim().trim_start_matches("use").trim_start();
    let body = body.trim_end_matches(';');
    let body = ["function ", "const "]
        .iter()
        .find_map(|kw| body.strip_prefix(kw))
        .unwrap_or(body);
    let mut roots = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    for (at, c) in body.char_indices().chain([(body.len(), ',')]) {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth == 0 => {
                let clause = body[start..at].trim().trim_start_matches('\\');
                let root = clause
                    .split(|c: char| c == '\\' || c.is_whitespace() || c == '{')
                    .next()
                    .unwrap_or("");
                if !root.is_empty() {
                    roots.push(root);
                }
                start = at + 1;
            }
            _ => {}
        }
    }
    roots
}

/// The one rule that turns the first segment of a `use` into a framework.
fn indicator_for_namespace(root: &str) -> Option<PhpIndicator> {
    const TABLE: &[(&str, PhpIndicator)] = &[
        ("Illuminate", PhpIndicator::Laravel),
        ("Symfony", PhpIndicator::Symfony),
        ("CodeIgniter", PhpIndicator::Codeigniter),
        ("Cake", PhpIndicator::Cakephp),
        ("Zend", PhpIndicator::Laminas),
        ("Laminas", PhpIndicator::Laminas),
        ("yii", PhpIndicator::Yii),
    ];
    TABLE
        .iter()
        .find(|(name, _)| root.eq_ignore_ascii_case(name))
        .map(|(_, indicator)| *indicator)
}

/// A parent class that only a framework has: CodeIgniter 3's `CI_*` and Zend
/// Framework 1's `Zend_*`.
fn indicator_for_base(base: &str) -> Option<PhpIndicator> {
    let base = base.trim_start_matches('\\');
    if ["CI_Controller", "CI_Model", "CI_Loader"]
        .iter()
        .any(|b| base.eq_ignore_ascii_case(b))
    {
        return Some(PhpIndicator::Codeigniter);
    }
    let zend = base
        .get(..5)
        .is_some_and(|p| p.eq_ignore_ascii_case("Zend_"));
    zend.then_some(PhpIndicator::Laminas)
}

fn superglobal(name: &str) -> Option<PhpSuperglobal> {
    use PhpSuperglobal as S;
    Some(match name {
        "$_GET" => S::Get,
        "$_POST" => S::Post,
        "$_REQUEST" => S::Request,
        "$_COOKIE" => S::Cookie,
        "$_SESSION" => S::Session,
        "$_SERVER" => S::Server,
        "$_FILES" => S::Files,
        "$_ENV" => S::Env,
        "$GLOBALS" => S::Globals,
        _ => return None,
    })
}

const MYSQL: &[&str] = &[
    "mysql_affected_rows",
    "mysql_client_encoding",
    "mysql_close",
    "mysql_connect",
    "mysql_create_db",
    "mysql_data_seek",
    "mysql_db_name",
    "mysql_db_query",
    "mysql_drop_db",
    "mysql_errno",
    "mysql_error",
    "mysql_escape_string",
    "mysql_fetch_array",
    "mysql_fetch_assoc",
    "mysql_fetch_field",
    "mysql_fetch_lengths",
    "mysql_fetch_object",
    "mysql_fetch_row",
    "mysql_field_flags",
    "mysql_field_len",
    "mysql_field_name",
    "mysql_field_seek",
    "mysql_field_table",
    "mysql_field_type",
    "mysql_free_result",
    "mysql_get_client_info",
    "mysql_get_host_info",
    "mysql_get_proto_info",
    "mysql_get_server_info",
    "mysql_info",
    "mysql_insert_id",
    "mysql_list_dbs",
    "mysql_list_fields",
    "mysql_list_processes",
    "mysql_list_tables",
    "mysql_num_fields",
    "mysql_num_rows",
    "mysql_pconnect",
    "mysql_ping",
    "mysql_query",
    "mysql_real_escape_string",
    "mysql_result",
    "mysql_select_db",
    "mysql_set_charset",
    "mysql_stat",
    "mysql_tablename",
    "mysql_thread_id",
    "mysql_unbuffered_query",
];

const MCRYPT: &[&str] = &[
    "mcrypt_cbc",
    "mcrypt_cfb",
    "mcrypt_create_iv",
    "mcrypt_decrypt",
    "mcrypt_ecb",
    "mcrypt_enc_get_algorithms_name",
    "mcrypt_enc_get_block_size",
    "mcrypt_enc_get_iv_size",
    "mcrypt_enc_get_key_size",
    "mcrypt_enc_get_modes_name",
    "mcrypt_enc_get_supported_key_sizes",
    "mcrypt_enc_is_block_algorithm",
    "mcrypt_enc_is_block_algorithm_mode",
    "mcrypt_enc_is_block_mode",
    "mcrypt_enc_self_test",
    "mcrypt_encrypt",
    "mcrypt_generic",
    "mcrypt_generic_deinit",
    "mcrypt_generic_init",
    "mcrypt_get_block_size",
    "mcrypt_get_cipher_name",
    "mcrypt_get_iv_size",
    "mcrypt_get_key_size",
    "mcrypt_list_algorithms",
    "mcrypt_list_modes",
    "mcrypt_module_close",
    "mcrypt_module_get_algo_block_size",
    "mcrypt_module_get_algo_key_size",
    "mcrypt_module_get_supported_key_sizes",
    "mcrypt_module_is_block_algorithm",
    "mcrypt_module_is_block_algorithm_mode",
    "mcrypt_module_is_block_mode",
    "mcrypt_module_open",
    "mcrypt_module_self_test",
    "mcrypt_ofb",
    "mdecrypt_generic",
];

/// The one rule that turns a global function name (lowercase) into a removed
/// API family.
fn removed_api(name: &str) -> Option<PhpRemovedApi> {
    use PhpRemovedApi as R;
    Some(match name {
        "ereg" | "eregi" | "ereg_replace" | "eregi_replace" => R::Ereg,
        "split" | "spliti" => R::Split,
        "each" => R::Each,
        "create_function" => R::CreateFunction,
        "get_magic_quotes_gpc"
        | "get_magic_quotes_runtime"
        | "set_magic_quotes_runtime"
        | "magic_quotes_runtime" => R::MagicQuotes,
        _ if MYSQL.contains(&name) => R::Mysql,
        _ if MCRYPT.contains(&name) => R::Mcrypt,
        _ => return None,
    })
}

fn is_wordpress_function(name: &str) -> bool {
    matches!(
        name,
        "add_action"
            | "add_filter"
            | "do_action"
            | "apply_filters"
            | "add_shortcode"
            | "register_activation_hook"
            | "register_deactivation_hook"
            | "wp_enqueue_script"
            | "wp_enqueue_style"
    )
}

#[cfg(test)]
pub(super) fn read_for_test(path: &str, text: &str) -> Found {
    let file = FileInput::for_test(path, text);
    read(&file, text).expect("reads")
}
