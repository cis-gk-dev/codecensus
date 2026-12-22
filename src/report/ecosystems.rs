//! The `ecosystems` section: which frameworks, descriptors and API families a
//! language's code and config files show.
//!
//! Facts only: closed enums as keys, numbers as values. A key is a name from a
//! fixed vocabulary written in code; nothing taken from the scanned tree can
//! become a key, so an annotation or attribute the vocabulary does not list is
//! counted under `other` and its name is dropped. The section is the same in
//! `plain`, `hashed` and `aggregate`: it holds no identifier and no name.
//!
//! One shape per language. Each language struct has the same four maps:
//!
//! - `indicators`: a framework or product, with the files that show it and the
//!   evidence found (an import, a config file, a descriptor, a builder call).
//! - `annotations` (Java) or `attributes` (C#): uses of a listed annotation or
//!   attribute.
//! - `namespaces`: import counts by namespace family (`javax`, `jakarta`).
//! - `counts`: files of a markup kind and blocks inside them (JSP scriptlets,
//!   `await`).
//!
//! To add an ecosystem, add a language struct of that
//! shape with its own key enums, a field on [`Ecosystems`], and a reader under
//! `extractors::ecosystems`. `Tally` and the section wiring do not change.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

use super::ecosystems_dart::DartFacts;
use super::ecosystems_kotlin::KotlinFacts;
use super::ecosystems_ml::MachineLearningFacts;
use super::ecosystems_python::PythonFacts;
use super::ecosystems_rust::RustFacts;
use super::ecosystems_swift::SwiftFacts;
use super::ecosystems_web::{JsFacts, PhpFacts};

/// How often a framework or product shows up.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Tally {
    /// Files that show it.
    pub files: u64,
    /// Pieces of evidence across those files: imports, annotation uses,
    /// descriptors and builder calls each count one.
    pub evidence: u64,
}

impl Tally {
    /// Adds one file that shows `evidence` pieces of evidence.
    pub fn add_file(&mut self, evidence: u64) {
        self.files += 1;
        self.evidence += evidence;
    }
}

/// The `ecosystems` section. A language with no files has an all-empty entry.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Ecosystems {
    /// Frameworks, descriptors and API families found in Java source, JSP and
    /// Facelets pages, and XML config files.
    pub java: JavaFacts,
    /// Frameworks, descriptors and API families found in C# and .NET files.
    pub csharp: CsharpFacts,
    /// Libraries, build tools and language features found in JavaScript and
    /// TypeScript source, `package.json` and `.parcelrc` files, and HTML
    /// `<script src>` tags. See `src/extractors/ecosystems/`.
    pub js: JsFacts,
    /// Frameworks, removed APIs and language features found in PHP files.
    pub php: PhpFacts,
    /// Frameworks, libraries, platform folders and widget classes found in
    /// Dart and Flutter files. See `src/extractors/ecosystems/dart.rs`.
    pub dart: DartFacts,
    /// Kotlin files. See `src/extractors/ecosystems/kotlin.rs`.
    pub kotlin: KotlinFacts,
    /// Frameworks, libraries and `unsafe`, `unwrap` and `expect` counts found
    /// in Rust files and `Cargo.toml`. See `src/extractors/ecosystems/rust.rs`.
    pub rust: RustFacts,
    /// Frameworks, libraries and legacy constructs found in Python files and
    /// manifests. See `src/extractors/ecosystems/python.rs`.
    pub python: PythonFacts,
    /// Frameworks, libraries and unsafe constructs found in Swift files and
    /// `Package.swift` manifests. See `src/extractors/ecosystems/swift.rs`.
    pub swift: SwiftFacts,
    /// Model files and machine learning frameworks, for every language. See
    /// `src/extractors/ecosystems/ml.rs`.
    pub machine_learning: MachineLearningFacts,
}

/// Java facts. Every map key comes from a fixed vocabulary.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct JavaFacts {
    /// First-party `.java` files read.
    pub source_files: u64,
    /// Frameworks, specifications and server descriptors found. Key is the
    /// indicator; value is the files that show it and the evidence count.
    pub indicators: BTreeMap<JavaIndicator, Tally>,
    /// Uses of each annotation, by name from a fixed list. Annotations not on
    /// the list are counted under `other`.
    pub annotations: BTreeMap<JavaAnnotation, u64>,
    /// Import statements by namespace family (`javax`, `jakarta`).
    pub namespaces: BTreeMap<JavaNamespace, u64>,
    /// Files of a markup kind and blocks inside JSP files.
    pub counts: BTreeMap<JavaCount, u64>,
}

/// C# facts. Every map key comes from a fixed vocabulary.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct CsharpFacts {
    /// First-party `.cs` files read.
    pub source_files: u64,
    /// Frameworks, API families and host configuration found. Key is the
    /// indicator; value is the files that show it and the evidence count.
    pub indicators: BTreeMap<CsharpIndicator, Tally>,
    /// Uses of each attribute, by name from a fixed list. Attributes not on
    /// the list are counted under `other`.
    pub attributes: BTreeMap<CsharpAttribute, u64>,
    /// Import statements by namespace family (`System`, `Microsoft`,
    /// `Interop`).
    pub namespaces: BTreeMap<CsharpNamespace, u64>,
    /// Files of a markup kind and blocks inside them, code-behind `.cs` files,
    /// and `async` and `await` uses in C# source.
    pub counts: BTreeMap<CsharpCount, u64>,
}

/// A Java framework, specification or application server descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JavaIndicator {
    /// `org.springframework.boot` imports.
    SpringBoot,
    /// Other `org.springframework` imports.
    SpringFramework,
    /// A Spring `beans` XML file (`applicationContext.xml` and kin).
    SpringXml,
    /// `org.apache.struts` imports, `struts-config.xml`.
    Struts1,
    /// `org.apache.struts2` and `xwork2` imports, `struts.xml`.
    Struts2,
    /// `javax.faces` or `jakarta.faces` imports, `faces-config.xml`, Facelets.
    Jsf,
    /// `ejb` imports, `ejb-jar.xml`.
    Ejb,
    /// `servlet` imports.
    Servlet,
    /// `persistence` imports, `persistence.xml`, `orm.xml`.
    Jpa,
    /// `org.hibernate` imports, `hibernate.cfg.xml`, `*.hbm.xml`.
    Hibernate,
    /// MyBatis or iBATIS imports, mapper XML, `mybatis-config.xml`.
    #[serde(rename = "mybatis")]
    MyBatis,
    /// `lombok` imports.
    Lombok,
    /// `android` and `androidx` imports.
    Android,
    /// `enterprise` imports (`javax.inject` is also Dagger and Guice, so it does
    /// not count), CDI `beans.xml`. A `<beans>` in the Spring namespace or with a
    /// Spring DTD is Spring XML even when named `beans.xml`.
    Cdi,
    /// `javax.ws.rs` or `jakarta.ws.rs` imports.
    JaxRs,
    /// `web.xml` and `web-fragment.xml`.
    WebXml,
    /// An EAR `application.xml`.
    ApplicationXml,
    /// WebLogic descriptors (`weblogic.xml`, `weblogic-ejb-jar.xml`, ...).
    Weblogic,
    /// JBoss descriptors (`jboss-web.xml`, `jboss-app.xml`, `jboss-ejb3.xml`).
    Jboss,
    /// WildFly descriptors (`jboss-deployment-structure.xml`, `wildfly-*.xml`).
    Wildfly,
    /// WebSphere descriptors (`ibm-web-ext.xml`, `ibm-web-bnd.xml`, ...).
    Websphere,
    /// GlassFish and Sun descriptors (`glassfish-web.xml`, `sun-web.xml`).
    Glassfish,
    /// A Tomcat `META-INF/context.xml`.
    TomcatContext,
}

/// Annotations counted by name. Any other annotation is `other`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JavaAnnotation {
    Override,
    Deprecated,
    SuppressWarnings,
    FunctionalInterface,
    Controller,
    RestController,
    Service,
    Repository,
    Component,
    Configuration,
    Bean,
    Autowired,
    Inject,
    Resource,
    Qualifier,
    Value,
    Profile,
    SpringBootApplication,
    RequestMapping,
    /// `GetMapping`, `PostMapping`, `PutMapping`, `DeleteMapping`, `PatchMapping`.
    MethodMapping,
    Transactional,
    Entity,
    Table,
    Column,
    Id,
    GeneratedValue,
    OneToMany,
    ManyToOne,
    ManyToMany,
    OneToOne,
    NamedQuery,
    Stateless,
    Stateful,
    Singleton,
    MessageDriven,
    Ejb,
    Local,
    Remote,
    WebServlet,
    WebFilter,
    WebListener,
    WebService,
    Path,
    Named,
    ManagedBean,
    RequestScoped,
    SessionScoped,
    ApplicationScoped,
    ViewScoped,
    Mapper,
    Select,
    Insert,
    Update,
    Delete,
    Param,
    Data,
    Getter,
    Setter,
    Builder,
    NoArgsConstructor,
    AllArgsConstructor,
    RequiredArgsConstructor,
    Slf4j,
    Test,
    /// Every annotation not listed above. The name is never emitted.
    Other,
}

/// A Java import namespace family. A `javax.*` import counts under `javax`
/// and a `jakarta.*` import under `jakarta`, and `javax_ee` counts on top of
/// `javax`. Other imports count under no family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JavaNamespace {
    /// Every `javax.*` import, the JDK's own packages included.
    Javax,
    /// `javax.*` imports of the exact Java EE packages and classes that moved to
    /// `jakarta.*`. JSR-305 `javax.annotation.*`, `javax.annotation.processing`
    /// and `javax.transaction.xa` do not count, nor does the wildcard
    /// `import javax.annotation.*;`.
    JavaxEe,
    /// Every `jakarta.*` import.
    Jakarta,
}

/// A count of files of a Java markup kind or of blocks inside JSP files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JavaCount {
    /// `.jsp`, `.jspx` and `.jspf` files.
    JspFiles,
    /// `<% ... %>` blocks in JSP files.
    JspScriptlets,
    /// `<%= ... %>` and `<%: ... %>` (HTML-encoded) blocks.
    JspExpressions,
    /// `<%! ... %>` blocks.
    JspDeclarations,
    /// `<%@ ... %>` blocks.
    JspDirectives,
    /// `.xhtml` files.
    XhtmlFiles,
}

/// A .NET framework, API family or host configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CsharpIndicator {
    /// `.aspx`, `.ascx`, `.master` files and `System.Web.UI` imports.
    WebForms,
    /// `System.Web.Mvc` imports.
    #[serde(rename = "aspnet_mvc")]
    AspNetMvc,
    /// `System.Web.Http` imports.
    #[serde(rename = "aspnet_web_api")]
    AspNetWebApi,
    /// Other `System.Web` imports.
    SystemWeb,
    /// `Microsoft.AspNetCore` imports.
    #[serde(rename = "aspnet_core")]
    AspNetCore,
    /// `WebApplication.CreateBuilder`, `UseStartup`, `ConfigureWebHostDefaults`. A
    /// bare `Host.CreateDefaultBuilder` (a worker service) does not count.
    #[serde(rename = "aspnet_core_startup")]
    AspNetCoreStartup,
    /// `System.ServiceModel` imports, `[ServiceContract]`, `.svc`, a
    /// `system.serviceModel` config element.
    Wcf,
    /// `.asmx` files.
    Asmx,
    /// `System.Windows.Forms` imports.
    #[serde(rename = "winforms")]
    WinForms,
    /// `System.Windows` imports (not Forms) and `.xaml` files. Every `.xaml`
    /// file counts, so MAUI, Xamarin and UWP XAML also set it.
    Wpf,
    /// `[ComImport]`, `Interop.*` and `Microsoft.Office.Interop` imports.
    ComInterop,
    /// `[DllImport]` and `[LibraryImport]`.
    #[serde(rename = "pinvoke")]
    PInvoke,
    /// `web.config`, `applicationHost.config`, or a `system.webServer` element.
    IisConfig,
    /// `Global.asax`.
    GlobalAsax,
    /// `System.Data.Entity` imports, an `entityFramework` config element.
    EntityFramework6,
    /// `Microsoft.EntityFrameworkCore` imports.
    EfCore,
}

/// Attributes counted by name (without the `Attribute` suffix). Any other
/// attribute is `other`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CsharpAttribute {
    Obsolete,
    Serializable,
    DllImport,
    LibraryImport,
    ComImport,
    ComVisible,
    ServiceContract,
    OperationContract,
    DataContract,
    DataMember,
    WebMethod,
    WebService,
    ApiController,
    Route,
    /// `HttpGet`, `HttpPost`, `HttpPut`, `HttpDelete`, `HttpPatch`.
    HttpVerb,
    Authorize,
    Table,
    Key,
    Required,
    Column,
    ForeignKey,
    NotMapped,
    Test,
    TestMethod,
    Fact,
    Theory,
    TestFixture,
    TestClass,
    /// Every attribute not listed above. The name is never emitted.
    Other,
}

/// A .NET import namespace family. A `using` of `System` or `Microsoft`
/// counts under that family, and a `using` of `Interop` or
/// `Microsoft.Office.Interop` counts under `interop`. A `using` of another namespace, such as `Newtonsoft.Json`,
/// counts under no family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CsharpNamespace {
    /// `System.*` imports.
    System,
    /// `Microsoft.*` imports.
    Microsoft,
    /// `Interop.*` and `Microsoft.Office.Interop.*` imports.
    Interop,
}

/// A count of .NET markup or code-behind files, of blocks inside markup, or
/// of `async` and `await` uses in C# source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CsharpCount {
    /// `.aspx` files.
    AspxFiles,
    /// `.ascx` files.
    AscxFiles,
    /// `.master` files.
    MasterFiles,
    /// `.asmx` files.
    AsmxFiles,
    /// `.svc` files.
    SvcFiles,
    /// `.xaml` files.
    XamlFiles,
    /// `.cshtml` and `.razor` files.
    RazorFiles,
    /// `.cs` files that sit behind a `.aspx`, `.ascx`, `.master`, `.asmx`,
    /// `.svc` or `.asax` file (`Page.aspx.cs`, `Global.asax.cs`).
    CodeBehindFiles,
    /// `<% ... %>` code blocks in `.aspx`, `.ascx`, `.master`, `.asmx` and `.svc`
    /// files.
    InlineCodeBlocks,
    /// `<%= ... %>` and `<%: ... %>` (HTML-encoded) blocks.
    InlineExpressions,
    /// `<%# ... %>` data-binding and `<%$ ... %>` expression-builder blocks.
    DataBindings,
    /// `<%@ ... %>` directives.
    Directives,
    /// Methods, local functions and lambdas marked `async`.
    AsyncFunctions,
    /// `await` expressions, `await foreach` and `await using`.
    AwaitExpressions,
}
