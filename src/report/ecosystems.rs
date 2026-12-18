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
    pub java: JavaFacts,
    pub csharp: CsharpFacts,
    pub js: JsFacts,
    pub php: PhpFacts,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct JavaFacts {
    /// First-party `.java` files read.
    pub source_files: u64,
    pub indicators: BTreeMap<JavaIndicator, Tally>,
    pub annotations: BTreeMap<JavaAnnotation, u64>,
    pub namespaces: BTreeMap<JavaNamespace, u64>,
    pub counts: BTreeMap<JavaCount, u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct CsharpFacts {
    /// First-party `.cs` files read.
    pub source_files: u64,
    pub indicators: BTreeMap<CsharpIndicator, Tally>,
    pub attributes: BTreeMap<CsharpAttribute, u64>,
    pub namespaces: BTreeMap<CsharpNamespace, u64>,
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
    Jakarta,
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CsharpCount {
    AspxFiles,
    AscxFiles,
    MasterFiles,
    AsmxFiles,
    SvcFiles,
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
