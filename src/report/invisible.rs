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

/// The `invisible_logic` section: counts of logic that reading the source
/// does not show, by closed kind. Only counts are kept, never SQL text, string
/// literals or names, so the section is the same at `plain`, `hashed` and
/// `aggregate` privacy. A kind with a count of zero is absent from its map.
/// Counts are heuristics over syntax. Generated files are read only for
/// generator headers, and vendored files are not read.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct InvisibleLogic {
    /// Facts about SQL files: how many there are, the objects they create and
    /// the routines they define.
    pub sql: SqlFacts,
    /// Tables by where the statement that creates them stands.
    pub created_tables: CreatedTables,
    /// SQL inside code, keyed by language (`java`, `csharp`, `js`, `php`).
    /// Each value counts SQL-looking string literals and query API uses in that
    /// language's first-party files.
    pub embedded_sql: BTreeMap<CodeLanguage, EmbeddedSql>,
    /// Reflection, `eval` and other late-bound calls, keyed by language
    /// (`java`, `csharp`, `js`, `php`) and then by pattern (for example
    /// `class_lookup`, `member_invoke`, `code_eval`, `variable_call`). Each
    /// value counts occurrences in that language's first-party files.
    pub dynamic_code: BTreeMap<CodeLanguage, BTreeMap<DynamicKind, u64>>,
    /// Config-driven wiring: XML bean, Struts, servlet, filter and container
    /// configuration, and code registrations. Keys name the kind (for example
    /// `spring_xml_files`, `spring_beans`, `servlets`). A value counts files
    /// (`spring_xml_files`, `struts_config_files`), XML elements (such as
    /// `spring_beans`, `struts_actions`, `servlets`, `filters`,
    /// `unity_registrations`), C# registration calls (`csharp_di_registrations`)
    /// or Java `@Bean` methods (`java_bean_methods`). An XML kind is told by
    /// content: the root element, or for `unity`, `castle` and `autofac` a
    /// section anywhere in the file. Servlet and filter counts also need the
    /// file name `web.xml`. See `src/extractors/invisible/xml.rs`.
    pub wiring: BTreeMap<WiringKind, u64>,
    /// Template files and template code blocks, keyed by template engine
    /// (for example `razor_code_blocks`, `thymeleaf_files`, `twig_files`).
    /// Each value counts files, or blocks for `razor_code_blocks`.
    pub templates: BTreeMap<TemplateKind, u64>,
    /// Inputs and outputs of code generators, keyed by kind (for example
    /// `proto_files`, `xsd_files`, `openapi_documents`, `jaxb_output`). Each
    /// value counts files, except `grpc_services` (`service` declarations in
    /// `.proto` files), `annotation_processor_registrations` (entries in the
    /// annotation processor service file) and `annotation_processor_classes`
    /// (Java classes that extend `AbstractProcessor`). Input kinds are found by
    /// file name or extension, and by content for `openapi_documents` (a
    /// top-level `openapi` or `swagger` key whose value is text starting with
    /// a digit, so a JSON number such as `3.1` does not count but `"3.1.0"`
    /// and an unquoted YAML `3.0.0` do; in YAML, within the first 40 lines), `jaxb_bindings` and
    /// `mybatis_generator_configs` (the XML root). Output kinds are found by a
    /// generator header in the first 2000 bytes of a Java, C#, JavaScript or
    /// TypeScript, PHP, Python or `.h` file, whatever generator the header
    /// names. Other files are not checked, so a protocol buffer header in a
    /// `.pb.go`, `.cc` or `.kt` file is not counted (`is_source`). See `src/extractors/invisible/files.rs`.
    pub generators: BTreeMap<GeneratorKind, u64>,
    /// ORM and data-mapping files and statements, keyed by kind
    /// (`hibernate_mapping_files`, `jpa_orm_files`, `mybatis_mapper_files`,
    /// `mybatis_statements`, `edmx_files`, `dbml_files`). Each value counts
    /// files, or statements for `mybatis_statements`.
    pub orm_mappings: BTreeMap<OrmMappingKind, u64>,
}

/// Distinct names in `CREATE TABLE` statements, in lower case and without the
/// schema. No name is recorded. Every language that the touchpoints read counts,
/// test code does not. Only a statement of its own counts: not one in a comment,
/// inside another string, in the body of a function, in a sentence, or in a text
/// that the code prints or raises. Temporary tables, a table that the same text
/// renames or drops after it creates it, and a name built at run time are left
/// out. A table that another file drops later still counts, and one that only an object mapper defines does not.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct CreatedTables {
    /// Tables that a string in the code creates: a schema that no SQL file shows.
    pub in_code: u64,
    /// Tables that a `.sql` file creates.
    pub in_sql_files: u64,
    /// Tables in both counts, so `in_code + in_sql_files - in_both` is the
    /// number of distinct tables.
    pub in_both: u64,
}

/// Facts about `.sql` and related SQL files, and what they define.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SqlFacts {
    /// Count of first-party files with a SQL extension (`.sql`, `.ddl`, `.pks`,
    /// `.pkb`, `.prc`, `.fnc`, `.trg`, `.plsql`, `.tsql`, `.psql`), in any letter
    /// case.
    pub files: u64,
    /// Count of `CREATE` statements for objects that are not routines, keyed
    /// by `create_table`, `create_view`, `create_index`, `create_sequence` or
    /// `create_synonym`. Comments and string literals are skipped, so a keyword
    /// inside one is not a hit. A MySQL `/*! ... */` executable comment is read
    /// as code.
    pub ddl: BTreeMap<DdlKind, u64>,
    /// Count of routine and trigger definitions, keyed by SQL dialect
    /// (`tsql`, `pl_pgsql`, `mysql`, `pl_sql`, `other`) and then by routine
    /// kind (`procedure`, `function`, `package`, `trigger`). The dialect is
    /// read from markers in the routine's header and body, and from a `GO` or
    /// `DELIMITER` line elsewhere in the file. See
    /// `src/extractors/invisible/sql.rs`.
    pub routines: BTreeMap<SqlDialect, BTreeMap<RoutineKind, u64>>,
}

/// SQL inside code of one language.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct EmbeddedSql {
    /// Count of string literals that look like SQL: after leading whitespace,
    /// quotes or `(`, they start the way a statement does (`SELECT`,
    /// `INSERT INTO`, `UPDATE .. SET`, `DELETE FROM`, `MERGE INTO`, `CALL`,
    /// `{call`, `EXEC`/`EXECUTE`). The exact rule is `looks_like_sql` in
    /// `src/extractors/invisible/literal.rs`. Each string literal is checked
    /// on its own: the parts of a concatenation are not joined, so a
    /// statement split across literals is not counted, and a later part that
    /// looks like SQL is.
    pub literals: u64,
    /// Count of uses of a query API or query annotation, keyed by API (for
    /// example `jpa_query_annotation`, `jdbc_statement`, `dapper`, `pdo`). A
    /// literal passed to one is also in `literals`: the two measures overlap
    /// on purpose.
    pub query_apis: BTreeMap<QueryApi, u64>,
}

/// A source language the section reads: `java`, `csharp`, `js` or `php`. Used
/// as a map key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CodeLanguage {
    Java,
    Csharp,
    Js,
    Php,
}

/// A kind of SQL object created by a non-routine `CREATE` statement: table,
/// view, index, sequence or synonym.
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

/// A kind of SQL routine definition: procedure, function, package or trigger.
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

/// A kind of dynamic or late-bound call. Each value in the map counts
/// occurrences of that pattern. The patterns for each language are named by
/// the variant descriptions.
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

/// A kind of config-driven wiring. Counts are of files, XML elements, calls or
/// annotated methods, as the variant says: XML bean, Struts, servlet and filter
/// configuration, DI container configuration, and code registrations.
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

/// A kind of template, recognized from file extension or name, a `views` or
/// `templates` folder (PHP), a `th:` attribute (Thymeleaf) or code blocks
/// (Razor): Razor, PHP, Laravel, Thymeleaf, Freemarker, Velocity, Twig, Smarty,
/// Handlebars, EJS and Mustache.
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

/// A kind of code generator input or output, recognized from file name,
/// extension, XML root, a top-level `openapi` or `swagger` key, `service`
/// lines in `.proto` files, a class that extends `AbstractProcessor`, or a
/// generator header in the first 2000 bytes of a source file. See
/// `src/extractors/invisible/files.rs`.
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
    /// Files with the protocol buffer compiler header, among the file types
    /// checked for generator headers (see `generators`); a `.pb.go` file is
    /// not checked.
    ProtobufOutput,
}

/// A kind of ORM or data-mapping file or statement: Hibernate, JPA, MyBatis,
/// Entity Framework `.edmx` and LINQ to SQL `.dbml`.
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
