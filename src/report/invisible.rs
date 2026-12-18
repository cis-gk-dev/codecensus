//! The `invisible_logic` section: logic that reading the source statically
//! does not show. SQL files and routines, SQL inside code, dynamic code,
//! config-driven wiring, templating and code generators.
//!
//! Facts only: closed enums as keys, numbers as values. No SQL text, string
//! literal, object name, class name or path reaches the section, so it is the
//! same in `plain`, `hashed` and `aggregate`. A key is chosen by a `match` on
//! a fixed string written in code.
//!
//! Counts are heuristics over syntax, not proof: "looks like SQL" means a
//! string literal that starts the way a statement starts (see
//! [`EmbeddedSql`]). The section does not repeat what `ecosystems` already
//! counts: JSP scriptlets and expressions (`ecosystems.java.counts`), PHP
//! `eval` and dynamic includes (`ecosystems.php.counts`), Lombok
//! (`ecosystems.java.indicators.lombok`) and Razor, ASPX and JSP file counts.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

/// The `invisible_logic` section.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct InvisibleLogic {
    pub sql: SqlFacts,
    /// SQL-looking string literals and query API calls, per language.
    pub embedded_sql: BTreeMap<CodeLanguage, EmbeddedSql>,
    /// Reflection, `eval` and other late-bound calls, per language.
    pub dynamic_code: BTreeMap<CodeLanguage, BTreeMap<DynamicKind, u64>>,
    /// Config-driven wiring: XML bean, mapping and container configuration.
    pub wiring: BTreeMap<WiringKind, u64>,
    /// Template files and template code blocks.
    pub templates: BTreeMap<TemplateKind, u64>,
    /// Inputs and outputs of code generators.
    pub generators: BTreeMap<GeneratorKind, u64>,
    /// ORM and data-mapping files.
    pub orm_mappings: BTreeMap<OrmMappingKind, u64>,
}

/// `.sql` files and what they define.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SqlFacts {
    /// Files with a SQL extension (`.sql`, `.ddl`, `.pks`, `.pkb`, `.prc`,
    /// `.fnc`, `.trg`, `.plsql`, `.tsql`, `.psql`).
    pub files: u64,
    /// `CREATE` statements for objects that are not routines. Comments and
    /// string literals are skipped, so a keyword inside one is not a hit.
    pub ddl: BTreeMap<DdlKind, u64>,
    /// Routine and trigger definitions, by the dialect their markers show.
    pub routines: BTreeMap<SqlDialect, BTreeMap<RoutineKind, u64>>,
}

/// SQL inside code of one language.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct EmbeddedSql {
    /// String literals that look like SQL: after leading whitespace they start
    /// `SELECT` (with a `FROM`, a `*` or a comma), `INSERT INTO`, `UPDATE .. SET`,
    /// `DELETE FROM`, `MERGE INTO`, `CALL`, `{call`, or `EXEC`/`EXECUTE` of a
    /// qualified, bracketed or `sp_`-style name. Only the first fragment of a
    /// concatenation is read.
    pub literals: u64,
    /// Uses of a query API or query annotation. A literal passed to one is
    /// also in `literals`: the two measures overlap on purpose.
    pub query_apis: BTreeMap<QueryApi, u64>,
}

/// Languages the section reads source for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CodeLanguage {
    Java,
    Csharp,
    Js,
    Php,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DdlKind {
    CreateTable,
    CreateView,
    CreateIndex,
    CreateSequence,
    CreateSynonym,
}

/// The dialect of a routine, read from markers in its header and body.
///
/// - `tsql`: `CREATE PROC`, `CREATE OR ALTER`, `@` parameters, bracketed
///   names, `dbo`, `SCHEMABINDING`/`RECOMPILE`/`ENCRYPTION`, `SET NOCOUNT`,
///   `DECLARE @x`, a trigger that names its table before `AFTER`/`FOR`/
///   `INSTEAD OF`, or (when nothing says Oracle) a `GO` line in the file.
/// - `pl_pgsql`: a `LANGUAGE` clause, a dollar-quoted body, or a trigger that
///   runs `EXECUTE FUNCTION`/`EXECUTE PROCEDURE`. `LANGUAGE sql` counts here.
/// - `mysql`: `DEFINER`, a backtick-quoted name, a `DELIMITER` line, or a
///   body that starts at `BEGIN` with no `AS`/`IS`.
/// - `pl_sql` (Oracle): `IS` before the body, a package, `EDITIONABLE`,
///   `%TYPE`/`%ROWTYPE`, `AUTHID`, `VARCHAR2`/`NUMBER`/`PLS_INTEGER`,
///   `:NEW`/`:OLD`, a trigger with `DECLARE`, or `AS` before the body when
///   nothing else decides.
/// - `other`: none of those.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SqlDialect {
    Tsql,
    PlPgsql,
    Mysql,
    PlSql,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RoutineKind {
    Procedure,
    Function,
    /// `CREATE PACKAGE` and `CREATE PACKAGE BODY`, one each.
    Package,
    Trigger,
}

/// A query API or annotation, counted by name. Names are matched on the call
/// or annotation name, and the call-style ones only in a file that shows the
/// library (an import, a `new PDO`), because `query` and `execute` are too
/// common to count alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QueryApi {
    /// Java `@Query`, `@NamedQuery`, `@NamedNativeQuery`.
    JpaQueryAnnotation,
    /// Java `@Select`, `@Insert`, `@Update`, `@Delete`, `@SelectProvider` and
    /// the other MyBatis statement annotations.
    MybatisAnnotation,
    /// `prepareStatement`, `prepareCall`, `createStatement` calls.
    JdbcStatement,
    /// Dapper `Query*`, `Execute*` calls in a file that imports `Dapper`.
    Dapper,
    /// EF `FromSqlRaw`, `FromSqlInterpolated`, `FromSql`, `ExecuteSqlRaw`,
    /// `ExecuteSqlInterpolated`, `ExecuteSqlCommand`, `SqlQuery`, `SqlQueryRaw`.
    EfRawSql,
    /// `new SqlCommand`, `OleDbCommand`, `OdbcCommand`, `OracleCommand`,
    /// `NpgsqlCommand`, `MySqlCommand`, `SqliteCommand`.
    AdoNetCommand,
    /// `query`, `prepare`, `exec` calls in a PHP file that uses `PDO`.
    Pdo,
    /// `mysqli_*`, `mysql_*`, `pg_*`, `sqlsrv_*`, `oci_*` query functions, and
    /// `query`/`prepare`/`multi_query` calls in a PHP file that uses `mysqli`.
    PhpDbFunction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DynamicKind {
    /// Look up a type by name at run time: Java `Class.forName`, C#
    /// `Type.GetType` and `Assembly.GetType`.
    ClassLookup,
    /// A `ClassLookup` whose argument is not a plain string literal (built by
    /// concatenation, interpolation or a variable).
    StringBuiltClassName,
    /// Look up a method, field, property or constructor by name: Java
    /// `getMethod`, `getDeclaredField`; C# `GetMethod`, `GetProperty`.
    MemberLookup,
    /// Invoke a looked-up member: Java and C# `Invoke` in a file that also
    /// shows reflection.
    MemberInvoke,
    /// Create an object from a looked-up type: `newInstance`,
    /// `Activator.CreateInstance`, and PHP `new $class`.
    Instantiate,
    /// Load code at run time: Java `ServiceLoader.load`, `Proxy.newProxyInstance`;
    /// C# `Assembly.Load`, `Assembly.LoadFrom`, `Assembly.LoadFile`.
    ModuleLoad,
    /// C# `dynamic`.
    DynamicTyping,
    /// JS `eval`, `new Function`, `Function(...)`, and a string passed to
    /// `setTimeout`/`setInterval`. PHP `eval` is in `ecosystems.php.counts`.
    CodeEval,
    /// JS `with` statement.
    ScopeInjection,
    /// PHP `$f()`, and `$obj->$m()`, `Class::$m()`: the callee is a variable.
    VariableCall,
    /// PHP `$$name`.
    VariableVariable,
    /// PHP `call_user_func`, `call_user_func_array`, `forward_static_call*`.
    CallbackByName,
    /// PHP `create_function`.
    CreateFunction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WiringKind {
    /// Files that are a Spring XML bean file: a root `beans` in the Spring
    /// namespace or with the Spring DTD, or with no namespace and a name other
    /// than `beans.xml` (which is CDI).
    SpringXmlFiles,
    /// `<bean>` elements in those files.
    SpringBeans,
    /// `struts-config` (Struts 1) and `struts` (Struts 2) config files.
    StrutsConfigFiles,
    /// `<action>` elements in Struts 1 and 2 config.
    StrutsActions,
    /// `web.xml` `<servlet>` elements.
    Servlets,
    /// `<servlet-mapping>` elements.
    ServletMappings,
    /// `<filter>` elements.
    Filters,
    /// `<filter-mapping>` elements.
    FilterMappings,
    /// `<listener>` elements.
    Listeners,
    /// `<register>` elements under a `unity` section.
    UnityRegistrations,
    /// `<component>` elements under a `castle` section.
    CastleComponents,
    /// `<component>` elements under an `autofac` section.
    AutofacComponents,
    /// C# `AddScoped`, `AddTransient`, `AddSingleton`, `RegisterType`,
    /// `RegisterInstance`, `RegisterGeneric` calls.
    CsharpDiRegistrations,
    /// Java methods annotated `@Bean`.
    JavaBeanMethods,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TemplateKind {
    /// `@{ }`, `@code { }` and `@functions { }` blocks in `.cshtml`/`.razor`.
    RazorCodeBlocks,
    /// `.phtml` files, and `.php` files in a `views` or `templates` folder
    /// that are not Blade.
    PhpTemplateFiles,
    /// Laravel Blade templates, files named `*.blade.php`. (Named for the
    /// framework: an enum key that spells a file-name word would trip the
    /// leak checks that look for that word.)
    LaravelViewFiles,
    /// `.html` and `.xhtml` files with a `th:` attribute.
    ThymeleafFiles,
    /// `.ftl`, `.ftlh`, `.ftlx`.
    FreemarkerFiles,
    /// `.vm`, `.vtl`.
    VelocityFiles,
    /// `.twig`.
    TwigFiles,
    /// `.tpl`.
    SmartyFiles,
    /// `.hbs`, `.handlebars`.
    HandlebarsFiles,
    /// `.ejs`.
    EjsFiles,
    /// `.mustache`.
    MustacheFiles,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GeneratorKind {
    /// `.tt` and `.ttinclude` T4 templates.
    T4Templates,
    /// `.proto` files.
    ProtoFiles,
    /// `service` declarations in `.proto` files.
    GrpcServices,
    /// `.wsdl` files.
    WsdlFiles,
    /// `.xsd` files.
    XsdFiles,
    /// `.xjb` files and XML with a JAXB `bindings` root.
    JaxbBindings,
    /// OpenAPI or Swagger documents (a top-level `openapi` or `swagger` key).
    OpenapiDocuments,
    /// `openapitools.json`, `.openapi-generator-ignore`, `.swagger-codegen-ignore`
    /// and `swagger-codegen-config.json`.
    OpenapiGeneratorConfigs,
    /// MyBatis generator config: XML root `generatorConfiguration`.
    MybatisGeneratorConfigs,
    /// Entries in `META-INF/services/javax.annotation.processing.Processor`.
    AnnotationProcessorRegistrations,
    /// Java classes that extend `AbstractProcessor`.
    AnnotationProcessorClasses,
    /// Files with the JAXB `xjc` output header.
    JaxbOutput,
    /// Files with the JAX-WS `wsimport` output header.
    WsimportOutput,
    /// Files with the Apache CXF `wsdl2java` output header.
    CxfOutput,
    /// Files with the Apache Axis `WSDL2Java` output header.
    AxisOutput,
    /// Files with the protocol buffer compiler header.
    ProtobufOutput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OrmMappingKind {
    /// `*.hbm.xml` and XML with a `hibernate-mapping` root.
    HibernateMappingFiles,
    /// `orm.xml` and XML with an `entity-mappings` root.
    JpaOrmFiles,
    /// MyBatis mapper XML: a root `mapper` with a `namespace` attribute.
    MybatisMapperFiles,
    /// `select`, `insert`, `update`, `delete` statements in MyBatis mapper XML.
    MybatisStatements,
    /// `.edmx` Entity Framework models.
    EdmxFiles,
    /// `.dbml` LINQ to SQL models.
    DbmlFiles,
}
