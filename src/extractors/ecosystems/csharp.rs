//! C#: source (usings, attributes, `async`), ASP.NET pages and services, XAML,
//! and the config files that name IIS, WCF and Entity Framework settings.

use tree_sitter::Node;

use super::markup::{blocks, Xml};
use super::ml;
use crate::extract::{Failure, FileInput};
use crate::extractors::parse::syntax_tree;
use crate::report::{CsharpAttribute, CsharpCount, CsharpIndicator, CsharpNamespace};

pub(super) type Found =
    super::Found<CsharpIndicator, CsharpAttribute, CsharpNamespace, CsharpCount>;

/// Page and service files that have a code-behind `.cs`.
const PAGE_EXTENSIONS: &[&str] = &["aspx", "ascx", "master", "asmx", "svc", "asax"];

pub(super) fn wants(file: &FileInput) -> bool {
    is_source(file)
        || file.has_extension("config")
        || file.has_extension("asax")
        || file.has_extension("xaml")
        || file.has_extension("cshtml")
        || file.has_extension("razor")
        || PAGE_EXTENSIONS.iter().any(|e| file.has_extension(e))
}

fn is_source(file: &FileInput) -> bool {
    file.has_extension("cs")
}

pub(super) fn read(file: &FileInput, text: &str) -> Result<Found, Failure> {
    let mut found = Found::new(is_source(file));
    if is_source(file) {
        if is_code_behind(file) {
            found.count(CsharpCount::CodeBehindFiles, 1);
        }
        read_source(file, text, &mut found)?;
    } else if file.has_extension("config") {
        read_config(file, text, &mut found);
    } else if file.has_extension("asax") {
        if file.name_lowercase() == "global.asax" {
            found.present(CsharpIndicator::GlobalAsax);
        }
    } else if file.has_extension("xaml") {
        found.count(CsharpCount::XamlFiles, 1);
        found.present(CsharpIndicator::Wpf);
    } else if file.has_extension("cshtml") || file.has_extension("razor") {
        found.count(CsharpCount::RazorFiles, 1);
    } else {
        read_page(file, text, &mut found);
    }
    Ok(found)
}

/// `Page.aspx.cs` and `Page.aspx.designer.cs`: the stem keeps the page's own
/// extension.
fn is_code_behind(file: &FileInput) -> bool {
    let stem = file.file_stem().to_lowercase();
    let stem = stem.strip_suffix(".designer").unwrap_or(&stem);
    PAGE_EXTENSIONS
        .iter()
        .any(|e| stem.ends_with(&format!(".{e}")))
}

fn read_page(file: &FileInput, text: &str, found: &mut Found) {
    let (count, indicator) = if file.has_extension("aspx") {
        (CsharpCount::AspxFiles, CsharpIndicator::WebForms)
    } else if file.has_extension("ascx") {
        (CsharpCount::AscxFiles, CsharpIndicator::WebForms)
    } else if file.has_extension("master") {
        (CsharpCount::MasterFiles, CsharpIndicator::WebForms)
    } else if file.has_extension("asmx") {
        (CsharpCount::AsmxFiles, CsharpIndicator::Asmx)
    } else {
        (CsharpCount::SvcFiles, CsharpIndicator::Wcf)
    };
    found.count(count, 1);
    found.present(indicator);
    let b = blocks(text);
    found.count(CsharpCount::InlineCodeBlocks, b.code);
    found.count(CsharpCount::InlineExpressions, b.expressions);
    found.count(CsharpCount::DataBindings, b.bindings);
    found.count(CsharpCount::Directives, b.directives);
}

fn read_config(file: &FileInput, text: &str, found: &mut Found) {
    let name = file.name_lowercase();
    if name == "web.config" || name == "applicationhost.config" {
        found.present(CsharpIndicator::IisConfig);
    }
    let Some(xml) = Xml::parse(text) else { return };
    for (element, indicator) in [
        ("system.serviceModel", CsharpIndicator::Wcf),
        ("system.webServer", CsharpIndicator::IisConfig),
        ("entityFramework", CsharpIndicator::EntityFramework6),
    ] {
        if xml.has_element(element) {
            found.present(indicator);
        }
    }
}

fn read_source(file: &FileInput, text: &str, found: &mut Found) -> Result<(), Failure> {
    let grammar = tree_sitter_c_sharp::LANGUAGE.into();
    let tree = syntax_tree(file, &grammar).ok_or_else(Failure::parse)?;
    found.syntax_errors = tree.root_node().has_error();
    walk(tree.root_node(), text.as_bytes(), found);
    Ok(())
}

fn walk(root: Node<'_>, source: &[u8], found: &mut Found) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "using_directive" => {
                if let Some(path) = using_path(node, source) {
                    using(&path, found);
                    found.ml(ml::dotnet(&path));
                }
                continue;
            }
            "attribute" => {
                if let Some(name) = node.child_by_field_name("name") {
                    let name = name.utf8_text(source).unwrap_or("");
                    let simple = name.rsplit('.').next().unwrap_or(name).trim();
                    let attribute = attribute(simple.strip_suffix("Attribute").unwrap_or(simple));
                    found.annotate(attribute);
                    match attribute {
                        CsharpAttribute::DllImport | CsharpAttribute::LibraryImport => {
                            found.evidence(CsharpIndicator::PInvoke, 1)
                        }
                        CsharpAttribute::ComImport => {
                            found.evidence(CsharpIndicator::ComInterop, 1)
                        }
                        CsharpAttribute::ServiceContract => found.evidence(CsharpIndicator::Wcf, 1),
                        _ => {}
                    }
                }
            }
            "await_expression" => found.count(CsharpCount::AwaitExpressions, 1),
            // `await foreach (...)` and `await using (...)` / `await using var`.
            "foreach_statement"
            | "for_each_statement"
            | "using_statement"
            | "local_declaration_statement"
                if has_await_keyword(node) =>
            {
                found.count(CsharpCount::AwaitExpressions, 1)
            }
            "modifier" if node.utf8_text(source) == Ok("async") => {
                found.count(CsharpCount::AsyncFunctions, 1)
            }
            "invocation_expression" => {
                if let Some(function) = node.child_by_field_name("function") {
                    // Only a short callee text can name a host builder; a long
                    // method chain is not decoded again at every link.
                    if function.end_byte().saturating_sub(function.start_byte()) <= 256
                        && is_host_builder(function.utf8_text(source).unwrap_or(""))
                    {
                        found.evidence(CsharpIndicator::AspNetCoreStartup, 1);
                    }
                }
            }
            _ => {}
        }
        let mut cursor = node.walk();
        let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
}

/// `WebApplication.CreateBuilder`, `...UseStartup<T>` and
/// `...ConfigureWebHostDefaults`. A bare `Host.CreateDefaultBuilder` is a
/// generic host (a worker service) and does not count.
fn is_host_builder(function: &str) -> bool {
    let compact: String = function.chars().filter(|c| !c.is_whitespace()).collect();
    let without_generics = compact.split('<').next().unwrap_or("");
    matches!(
        without_generics,
        "WebApplication.CreateBuilder" | "WebApplication.CreateSlimBuilder" | "UseStartup"
    ) || without_generics.ends_with(".UseStartup")
        || without_generics.ends_with(".ConfigureWebHostDefaults")
        || without_generics.ends_with(".ConfigureWebHost")
}

fn has_await_keyword(node: Node<'_>) -> bool {
    let mut cursor = node.walk();
    let found = node.children(&mut cursor).any(|c| c.kind() == "await");
    found
}

/// `A.B` from `using A.B;`, `using static A.B;` and `using X = A.B;`.
fn using_path(node: Node<'_>, source: &[u8]) -> Option<String> {
    let text = node.utf8_text(source).ok()?;
    let body = text.trim().trim_end_matches(';');
    let body = body.rsplit('=').next().unwrap_or(body);
    let body = body.trim();
    let body = body.strip_prefix("global").map_or(body, str::trim_start);
    let body = body.strip_prefix("using").unwrap_or(body).trim_start();
    let body = body.strip_prefix("static").map_or(body, str::trim_start);
    let body = body.strip_prefix("global::").unwrap_or(body);
    Some(body.chars().filter(|c| !c.is_whitespace()).collect())
}

fn has_prefix(path: &str, prefix: &str) -> bool {
    path.strip_prefix(prefix)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

fn using(path: &str, found: &mut Found) {
    use CsharpIndicator as I;
    let is = |prefix: &str| has_prefix(path, prefix);
    if is("System") {
        found.namespace(CsharpNamespace::System);
    } else if is("Microsoft") {
        found.namespace(CsharpNamespace::Microsoft);
    }
    let interop = is("Interop") || is("Microsoft.Office.Interop");
    if interop {
        found.namespace(CsharpNamespace::Interop);
    }
    let indicator = if interop {
        Some(I::ComInterop)
    } else if is("System.Web.UI") {
        Some(I::WebForms)
    } else if is("System.Web.Mvc") {
        Some(I::AspNetMvc)
    } else if is("System.Web.Http") {
        Some(I::AspNetWebApi)
    } else if is("System.Web") {
        Some(I::SystemWeb)
    } else if is("Microsoft.AspNetCore") {
        Some(I::AspNetCore)
    } else if is("System.ServiceModel") {
        Some(I::Wcf)
    } else if is("System.Windows.Forms") {
        Some(I::WinForms)
    } else if is("System.Windows") {
        Some(I::Wpf)
    } else if is("System.Data.Entity") {
        Some(I::EntityFramework6)
    } else if is("Microsoft.EntityFrameworkCore") {
        Some(I::EfCore)
    } else {
        None
    };
    if let Some(indicator) = indicator {
        found.evidence(indicator, 1);
    }
}

fn attribute(name: &str) -> CsharpAttribute {
    use CsharpAttribute as A;
    match name {
        "Obsolete" => A::Obsolete,
        "Serializable" => A::Serializable,
        "DllImport" => A::DllImport,
        "LibraryImport" => A::LibraryImport,
        "ComImport" => A::ComImport,
        "ComVisible" => A::ComVisible,
        "ServiceContract" => A::ServiceContract,
        "OperationContract" => A::OperationContract,
        "DataContract" => A::DataContract,
        "DataMember" => A::DataMember,
        "WebMethod" => A::WebMethod,
        "WebService" => A::WebService,
        "ApiController" => A::ApiController,
        "Route" => A::Route,
        "HttpGet" | "HttpPost" | "HttpPut" | "HttpDelete" | "HttpPatch" => A::HttpVerb,
        "Authorize" => A::Authorize,
        "Table" => A::Table,
        "Key" => A::Key,
        "Required" => A::Required,
        "Column" => A::Column,
        "ForeignKey" => A::ForeignKey,
        "NotMapped" => A::NotMapped,
        "Test" => A::Test,
        "TestMethod" => A::TestMethod,
        "Fact" => A::Fact,
        "Theory" => A::Theory,
        "TestFixture" => A::TestFixture,
        "TestClass" => A::TestClass,
        _ => A::Other,
    }
}

#[cfg(test)]
pub(super) fn read_for_test(path: &str, text: &str) -> Found {
    let file = FileInput::for_test(path, text);
    read(&file, text).expect("reads")
}
