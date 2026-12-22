//! The `touchpoints` and `infra` sections: what the system talks to and how it
//! is built and shipped, as counts by closed kind.
//!
//! No host, user, password, database name, image name, registry, queue or
//! topic name, service name or path is ever kept. A connection string reduces
//! to a [`DatabaseKind`], a Dockerfile `FROM` to a [`BaseImageFamily`], and a
//! configuration key is named only when it is a variant of [`ConfigKey`].

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

use super::ecosystems::Tally;
use crate::privacy::Ident;

mod delivery;
mod services;

pub use delivery::{CiRunner, ReleaseChannel, ScriptFacts};
pub use services::{
    AuthKind, CloudflareBindingKind, DeviceCapability, EnvironmentVariables, EvidenceRole,
    ExternalHosts, HttpSurface, ProviderCategory, ProviderKind, RouteFramework,
    RuntimeDependencies, SessionReplay, StorageKind, WebScrapingKind,
};

/// What the code and configuration of first-party files reach out to. Each
/// map is keyed by a closed kind and holds a `Tally` of `files` and
/// `evidence`: a file that only imports a library adds one to `evidence` for
/// that kind, and a file with uses of it (a created or declared type, a call,
/// a connection string, a configuration entry) adds one per use. A `class`
/// attribute in an XML configuration file (a Spring bean, for example) is
/// evidence for the kind its class name maps to. The
/// evidence lists below name the main sources; the full rules are in
/// `src/extractors/touchpoints/`. Names, hosts and credentials are not
/// recorded, only the kind. A kind with no evidence is absent from its map.
/// Privacy level does not change this section, except `findings` and
/// `external_hosts.unrecognized_names`, which are in `plain` only.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Touchpoints {
    /// Database kinds in use, keyed by vendor (`mysql`, `postgresql`,
    /// `oracle`, `sql_server`, `mongodb`, `redis`, ...). `other_jdbc` is JDBC
    /// in use with the vendor not told: a `jdbc:` URL whose subprotocol the
    /// JDBC vendor table does not map (`jdbc:odbc:` and `jdbc:mongodb:` among
    /// them), or vendor-neutral JDBC (`DriverManager`, `JdbcTemplate`,
    /// `java.sql.Connection`, `javax.sql.DataSource`). The same code can report
    /// `other_jdbc` and a vendor, so `other_jdbc` is not a second database.
    /// `other` is a database whose vendor has no key here or cannot be told,
    /// such as a `new PDO(...)` whose DSN is not a string literal or a
    /// `ConnectionStrings` value of no recognized shape, or an ORM (Prisma,
    /// Drizzle, TypeORM, Sequelize, Knex, SQLAlchemy, ...) in a scan that shows
    /// no database kind at all. `cloudflare_d1` counts D1 bindings in a
    /// Wrangler file and D1 use in code, and `durable_object_sqlite` counts
    /// Durable Object classes with their own SQLite. Evidence includes
    /// driver and client imports, manifest packages, types such as
    /// `SqlConnection`, PHP connect functions such as `mysqli_connect`,
    /// connection strings (`jdbc:` URLs, URL schemes, PDO DSNs, ADO.NET
    /// strings, driver class names), driver names under keys such as
    /// `DB_CONNECTION`, the `provider` of a Prisma `datasource` and the `dialect`
    /// of a Drizzle config. A URL in a code string counts only when its host is
    /// plausible: it has a dot, a port, a user or a runtime value, or is
    /// `localhost`. Each value is the files and evidence showing that kind.
    pub databases: BTreeMap<DatabaseKind, Tally>,
    /// Message queue and broker kinds in use, keyed by product (`jms`,
    /// `activemq`, `rabbitmq`, `kafka`, `ibm_mq`, `msmq`, `azure_service_bus`,
    /// `sqs`, `google_pubsub`; `amqp` is an `amqp://` or `amqps://` URL with
    /// the broker unknown), or by job-queue library (`bullmq`, `celery`,
    /// `pg_boss`). `cloudflare_queues` counts the producers and consumers of a
    /// Wrangler file. `database_queue` is a table used as a queue, told by
    /// `FOR UPDATE SKIP LOCKED` in SQL or its ORM option; a queue built on
    /// plain status columns is not recognized. Evidence includes client
    /// imports, manifest packages, types such as `KafkaTemplate`, URLs, and
    /// driver names under keys such as `QUEUE_CONNECTION`. Each value is the files and evidence
    /// showing that kind. Queue and topic names are not recorded.
    pub queues: BTreeMap<QueueKind, Tally>,
    /// HTTP and REST client libraries in use, keyed by library (for example
    /// `spring_rest_template`, `okhttp`, `dotnet_http_client`, `axios`,
    /// `fetch`, `guzzle`, `curl`). `other_js` is one of these JS libraries
    /// that has no key of its own: `got`, `superagent`, `ky`, `needle`,
    /// `request` or `request-promise`. Evidence includes imports, manifest
    /// packages, created types and calls. `node_http` is Node's own `http` or
    /// `https` module used to send a request, not to serve one. Each value is
    /// the files and evidence showing that client.
    pub http_clients: BTreeMap<HttpClientKind, Tally>,
    /// SOAP, WCF and WSDL usage, keyed by `soap_api` (a SOAP or WCF stack),
    /// `wsdl_file` (a `.wsdl` file) or `asmx_file` (an `.asmx` file). Evidence
    /// for `soap_api` includes an import or type of a SOAP or WCF stack in
    /// code, a SOAP or WCF package a manifest declares, and a
    /// `<client><endpoint>` element in an XML configuration file. Each value is
    /// the files and evidence showing that kind; a `.wsdl` or `.asmx` file
    /// counts one piece of evidence.
    pub web_services: BTreeMap<WebServiceKind, Tally>,
    /// Mail, file transfer and directory protocols in use, keyed by `smtp`,
    /// `ftp`, `sftp` or `ldap`. Evidence includes client imports, manifest
    /// packages,
    /// created types, PHP functions such as `mail`, URL schemes, a
    /// `<mailSettings><smtp>` element in .NET configuration, and a bare `smtp`
    /// value under a driver key such as `MAIL_MAILER` or a PHP config
    /// `'mailer'`. Each value is the files and evidence showing that
    /// protocol.
    pub protocols: BTreeMap<ProtocolKind, Tally>,
    /// Files and evidence for reads and writes by file path: Java and .NET
    /// file types, JS `fs` modules and calls, PHP file functions such as
    /// `fopen`. Zeros when none is found.
    pub file_io: Tally,
    /// Scheduled and batch job mechanisms in use, keyed by mechanism
    /// (`quartz`, `spring_scheduled`, `spring_batch`, `hangfire`,
    /// `js_scheduler`, `python_scheduler`, `celery_beat`, `laravel_schedule`,
    /// `crontab`, `windows_task`, `systemd_timer`, `kubernetes_cron_job`,
    /// `cloudflare_cron`, `ci_schedule`, `durable_object_alarm`,
    /// `android_alarm`, `android_work`, ...). `recurring_timer` is an in-process
    /// timer in server code (`setInterval` and equivalents), and
    /// `cron_expression` is a cron-shaped value in YAML, compose or an
    /// environment file, which can be a setting no code reads. Evidence
    /// includes scheduler imports and annotations,
    /// manifest packages, the Hangfire `RecurringJob` and `BackgroundJob`
    /// types, Laravel `$schedule` calls, and file kinds such as a `crontab`,
    /// `*.cron` or `*.crontab` file or a `.timer` unit. Each value is the files
    /// and evidence showing that mechanism.
    pub schedules: BTreeMap<ScheduleKind, Tally>,
    /// Cloud SDK families in use, keyed by `aws`, `azure`, `gcp` or
    /// `cloudflare`. Evidence is the package or namespace prefix of an import,
    /// of a package a manifest declares, or of a `class` attribute in XML
    /// configuration (a Spring bean, for example). `cloudflare` covers the
    /// `cloudflare`, `@cloudflare`, `wrangler`, `partyserver` and `cf/config`
    /// names, the `cloudflare:workers` runtime module, `api.cloudflare.com` and
    /// a Wrangler configuration file.
    /// An S3 client package is `aws` unless every S3 client the scan creates
    /// sets a custom endpoint; then it is under `storage` only. Each value is
    /// the files and evidence showing that family.
    pub cloud: BTreeMap<CloudKind, Tally>,
    /// Object, file and key-value stores in use, keyed by product (`amazon_s3`,
    /// `s3_compatible`, `cloudflare_r2`, `cloudflare_kv`,
    /// `google_cloud_storage`, `azure_blob`, `minio`, ...). Each value is the
    /// files and evidence showing that store.
    pub storage: BTreeMap<StorageKind, Tally>,
    /// Resources that Wrangler files bind to Workers, by kind: the number of
    /// distinct bindings per file, summed. A binding repeated under `env.<name>`
    /// counts once. Cron triggers are under `schedules.cloudflare_cron`. Names
    /// and ids are not recorded. Empty when no Wrangler file binds anything.
    pub cloudflare_bindings: BTreeMap<CloudflareBindingKind, u64>,
    /// External API and application-service providers that the product uses,
    /// keyed by provider, from a closed list. Evidence is a package an import
    /// names, a package a manifest declares, a created type (`ApifyClient`,
    /// `GoogleGenAI`), a URL of the provider's API host in a string literal,
    /// markup or configuration value, or one of the other signs that
    /// `ProviderKind` lists. A provider seen only in tests, tooling or
    /// documentation is not here: see `providers_by_role`. A provider outside the list is
    /// not named: see `external_hosts.unrecognized` and
    /// `runtime_dependencies.unclassified`. Browser automation libraries are
    /// tools and are under `browser_automation`. Names, accounts, actor ids and
    /// credentials are never recorded. Each value is the files and evidence
    /// showing that provider.
    pub providers: BTreeMap<ProviderKind, Tally>,
    /// The same evidence for every part of the repository: per provider, the
    /// parts it was seen in (`product`, `test`, `tooling`, `documentation`). The
    /// `product` value is the one in `providers`. A provider with no `product`
    /// entry is not something the running system needs.
    pub providers_by_role: BTreeMap<ProviderKind, BTreeMap<EvidenceRole, Tally>>,
    /// Number of distinct providers in `providers` per category. Every category
    /// is present, with 0 when no listed provider of that kind was found.
    pub providers_by_category: BTreeMap<ProviderCategory, u64>,
    /// Distinct external hosts in code and configuration, split by whether a
    /// table knows them.
    pub external_hosts: ExternalHosts,
    /// Direct runtime dependencies, split by whether a table knows them.
    pub runtime_dependencies: RuntimeDependencies,
    /// Environment variable names the code reads.
    pub environment_variables: EnvironmentVariables,
    /// Routes, pages, webhooks and authentication evidence.
    pub http_surface: HttpSurface,
    /// Device capabilities and permissions, by kind. Each value is the files
    /// and evidence: one per declared key or permission and one per file that
    /// only imports a package. A declared permission is not proof of use.
    pub devices: BTreeMap<DeviceCapability, Tally>,
    /// Session replay in analytics libraries. Zeros when none is turned on.
    pub session_replay: SessionReplay,
    /// Files and evidence that code outside tests sends messages to a webhook
    /// address it is given: a request whose address is a variable or setting that
    /// is a webhook by its name (`hooks.webhook`) or the address of one
    /// (`webhookUrl`), or a call named `send...`, `post...`, `deliver...` or
    /// `notify...` with the latter; a webhook client of a chat library; or a setting that names a
    /// chat service or another receiver and a webhook (`SLACK_WEBHOOK`,
    /// `ALERT_WEBHOOK_URL`). `WEBHOOK_URL` alone, a name for a secret, key or
    /// path, and a name for what arrived (`webhookEvent`) are not evidence. Zeros when none is found.
    pub outbound_webhooks: Tally,
    /// Crawling frameworks and proxy setup, by kind. Each value is the files
    /// and evidence showing that kind.
    pub web_scraping: BTreeMap<WebScrapingKind, Tally>,
    /// Browser automation tools in use, keyed by tool (`playwright`,
    /// `puppeteer`, `selenium`, `webdriverio`, `cypress`, `nightwatch`,
    /// `stagehand`). Evidence is a package an import names, a package a
    /// manifest declares, or a constructed tool (`Stagehand`). These are tools
    /// and not external service providers; providers such as `browserbase` are
    /// under `providers`. Each value is the files and evidence showing that
    /// tool.
    pub browser_automation: BTreeMap<BrowserToolKind, Tally>,
    /// Occurrences of allowlisted configuration keys, keyed by a fixed
    /// vocabulary (for example `database_url`, `database_password`,
    /// `server_port`, `broker_url`). Each value is the number of times that
    /// key appears across first-party configuration files: `.properties`, YAML
    /// and `.env` files, `appsettings*.json` and `local.settings.json`, and XML
    /// (`.xml` other than `pom.xml`, and `.config`), where XML keys are
    /// `appSettings` entries and `property` names. A YAML or JSON key is its
    /// full dotted path, so `Values.AWS_REGION` is not `aws_region`, and a YAML
    /// mapping header such as `cron:` counts. `connection_string` counts the
    /// entries of a `ConnectionStrings` JSON object or `connectionStrings` XML
    /// element; a key named `ConnectionString` elsewhere is not counted.
    /// Matching ignores case and `.`, `-`,
    /// `_`, `:` and spaces. Values are not recorded, and a key outside the
    /// allowlist is not counted.
    pub config_keys: BTreeMap<ConfigKey, u64>,
    /// One record per touchpoint finding with its file and 1-based line range,
    /// in `plain` privacy only. Absent in `hashed` and `aggregate`, and absent
    /// when no finding exists.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schemars(default)]
    pub findings: Vec<TouchpointFinding>,
}

/// One touchpoint finding at a source location, written in `plain` privacy only.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
pub struct TouchpointFinding {
    /// Identifier of the file: the path relative to the scan root in `plain`.
    pub file: Ident,
    /// First line of the finding, counting from 1.
    pub line_start: u64,
    /// Last line of the finding, counting from 1; equal to `line_start`.
    pub line_end: u64,
    /// The kind of touchpoint found at that location.
    pub target: TouchpointTarget,
}

/// The closed kind of a touchpoint finding: one variant per evidence family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TouchpointTarget {
    /// A database or data store.
    Database {
        #[schemars(description = "The database or data-store kind.")]
        kind: DatabaseKind,
    },
    /// A message queue or broker.
    Queue {
        #[schemars(description = "The message queue or broker kind.")]
        kind: QueueKind,
    },
    /// An HTTP or REST client library.
    HttpClient {
        #[schemars(description = "The HTTP or REST client library kind.")]
        kind: HttpClientKind,
    },
    /// A SOAP, WCF, WSDL or ASMX web service stack or file.
    WebService {
        #[schemars(description = "The web service stack or descriptor kind.")]
        kind: WebServiceKind,
    },
    /// A mail, file transfer or directory protocol.
    Protocol {
        #[schemars(description = "The mail, transfer or directory protocol kind.")]
        kind: ProtocolKind,
    },
    /// A scheduled or batch job mechanism.
    Schedule {
        #[schemars(description = "The scheduler or batch mechanism kind.")]
        kind: ScheduleKind,
    },
    /// A cloud provider SDK family.
    Cloud {
        #[schemars(description = "The cloud provider SDK family.")]
        kind: CloudKind,
    },
    /// An external API or application-service provider.
    Provider {
        #[schemars(description = "The external provider kind.")]
        kind: ProviderKind,
    },
    /// A browser automation tool.
    BrowserAutomation {
        #[schemars(description = "The browser automation tool kind.")]
        kind: BrowserToolKind,
    },
    /// An object, file or key-value store.
    Storage {
        #[schemars(description = "The storage kind.")]
        kind: StorageKind,
    },
    /// A device capability or permission.
    Device {
        #[schemars(description = "The device capability kind.")]
        kind: DeviceCapability,
    },
    /// A crawling framework or proxy setup.
    WebScraping {
        #[schemars(description = "The crawling tool kind.")]
        kind: WebScrapingKind,
    },
    /// Evidence of authentication.
    Authentication {
        #[schemars(description = "The authentication mechanism kind.")]
        kind: AuthKind,
    },
    /// File system read or write calls.
    FileIo,
    /// An allowlisted configuration key occurrence.
    ConfigKey {
        #[schemars(description = "The allowlisted configuration key name.")]
        key: ConfigKey,
    },
}

/// A database or data store, by vendor. Recognized from driver and client
/// package imports and packages declared in manifests, created or declared
/// types such as `SqlConnection`, PHP connect functions, `class` attributes in
/// XML configuration, and connection strings: `jdbc:` URLs, URL schemes such as `postgres://` and `mongodb://`,
/// PDO DSNs, ADO.NET connection strings and `providerName` values, JDBC driver
/// class names, and bare driver names in keys such as `DB_CONNECTION`. See
/// `src/extractors/touchpoints/`. Only the kind is kept, never the string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DatabaseKind {
    Mysql,
    Mariadb,
    Postgresql,
    Oracle,
    SqlServer,
    Db2,
    H2,
    Sqlite,
    Hsqldb,
    Derby,
    Mongodb,
    Redis,
    Cassandra,
    Odbc,
    Oledb,
    /// libSQL or Turso.
    Libsql,
    /// Cloudflare D1: a `d1_databases` binding, `drizzle-orm/d1`, or the
    /// `D1Database` type.
    CloudflareD1,
    /// A Durable Object class with its own SQLite (`new_sqlite_classes`).
    DurableObjectSqlite,
    Duckdb,
    Elasticsearch,
    Opensearch,
    Dynamodb,
    Firestore,
    Cosmosdb,
    Clickhouse,
    Bigquery,
    Snowflake,
    Influxdb,
    Neo4j,
    Memcached,
    /// JDBC in use, vendor not told: a `jdbc:` URL whose subprotocol the JDBC
    /// vendor table does not map, or vendor-neutral JDBC (`DriverManager`, `JdbcTemplate`,
    /// `java.sql.Connection`, `javax.sql.DataSource`). It can appear beside a
    /// vendor for the same code.
    OtherJdbc,
    /// A database whose vendor has no key in this list or cannot be told from
    /// the code, such as a `new PDO(...)` whose DSN is not a string literal.
    Other,
}

/// A message queue or broker. Recognized from client package imports and
/// manifest packages, `class` attributes in XML configuration, created types
/// such as `KafkaTemplate`, URLs such as `amqp://`, `amqps://` and `kafka://`,
/// SQS endpoint URLs, and driver names in keys such as `QUEUE_CONNECTION`. See
/// `src/extractors/touchpoints/`. Only the kind is kept, never a queue or topic name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QueueKind {
    Jms,
    Activemq,
    Rabbitmq,
    /// An `amqp://` or `amqps://` URL, broker not told.
    Amqp,
    Kafka,
    IbmMq,
    Msmq,
    AzureServiceBus,
    Sqs,
    GooglePubsub,
    CloudflareQueues,
    Nats,
    /// `bullmq`, `bull` or `bee-queue`: jobs in Redis.
    Bullmq,
    Celery,
    /// `pg-boss` or `graphile-worker`: jobs in PostgreSQL.
    PgBoss,
    /// A database table used as a queue: `FOR UPDATE SKIP LOCKED` in SQL, or
    /// `skipLocked` and `skip_locked` options of an ORM.
    DatabaseQueue,
}

/// An HTTP or REST client library. Recognized from package imports and
/// manifest packages, `class` attributes in XML configuration, created types
/// such as `RestTemplate` or `HttpClient`, and calls such as `fetch` and PHP
/// `curl_init`. Dart packages come from `package:` imports and `pubspec.yaml`;
/// Rust crates from `use` paths and `Cargo.toml`.
/// Python libraries come from `import` statements and the names a Python
/// manifest declares. Kotlin reads imports and the Java type names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HttpClientKind {
    SpringRestTemplate,
    SpringWebClient,
    SpringRestClient,
    Feign,
    JavaHttpClient,
    Okhttp,
    ApacheHttpClient,
    JaxRsClient,
    Retrofit,
    DotnetHttpClient,
    DotnetWebClient,
    DotnetHttpWebRequest,
    Restsharp,
    Refit,
    Axios,
    Fetch,
    XmlHttpRequest,
    /// Another JS HTTP library from a fixed list (`got`, `superagent`, `ky`,
    /// `needle`, `request`, `request-promise`).
    OtherJs,
    Guzzle,
    /// `curl_*` functions in PHP.
    Curl,
    /// A Dart or Flutter HTTP client: `package:http`, `dio` or `chopper`, or
    /// `dart:io`'s `HttpClient`.
    DartHttp,
    /// A Kotlin Ktor client: an import of `io.ktor.client`.
    Ktor,
    /// A Rust HTTP client crate: `reqwest`, `hyper`, `ureq`, `surf`, `isahc`
    /// or `attohttpc`.
    RustHttp,
    /// A Python HTTP client library: `requests`, `httpx`, `aiohttp`,
    /// `urllib3`, `urllib.request`, `http.client` or `pycurl`.
    PythonHttp,
    /// A Swift HTTP client: `URLSession`, `Alamofire` or `Moya`.
    SwiftHttp,
    /// Node's `http`, `https` or `http2` module used as a client: a `request`
    /// or `get` import or call, or `http2.connect`.
    NodeHttp,
    /// `java.net.HttpURLConnection` or `HttpsURLConnection`.
    JavaUrlConnection,
}

/// A SOAP, WCF or WSDL touchpoint. Recognized from SOAP package imports and
/// types in code, SOAP and WCF packages a manifest declares, `class`
/// attributes in XML configuration, a `<client><endpoint>` element in an XML
/// configuration file, and the file extensions `.wsdl` and `.asmx`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WebServiceKind {
    /// A SOAP or WCF stack in code: JAX-WS, CXF, Axis, `System.ServiceModel`,
    /// `SoapClient`.
    SoapApi,
    /// A `.wsdl` file.
    WsdlFile,
    /// An `.asmx` service file.
    AsmxFile,
}

/// A mail, file transfer or directory protocol: SMTP mail, FTP, SFTP and
/// LDAP. Recognized from client package imports and manifest packages, `class`
/// attributes in XML configuration, created types, PHP functions such as `mail` and `ldap_connect`, URL schemes such
/// as `ldap://` and `sftp://`, a `<mailSettings><smtp>` element in .NET
/// configuration, and a bare `smtp` value under a driver key such as
/// `MAIL_MAILER`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProtocolKind {
    Smtp,
    Ftp,
    Sftp,
    Ldap,
}

/// A scheduled or batch job mechanism. Recognized from scheduler package
/// imports, annotations and manifest packages, `class` attributes in XML
/// configuration, the Hangfire `RecurringJob` and `BackgroundJob`
/// types, Laravel `$schedule` calls, and file kinds: a `crontab`, `*.cron` or
/// `*.crontab` file, a Windows Task Scheduler XML export, a Quartz job XML, a
/// Spring Batch XML namespace and a systemd `.timer` unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleKind {
    Quartz,
    SpringScheduled,
    SpringBatch,
    Hangfire,
    /// `node-cron`, `cron`, `croner`, `node-schedule`, `agenda`, `bree`,
    /// `toad-scheduler`, `@nestjs/schedule`, and repeating BullMQ jobs.
    JsScheduler,
    LaravelSchedule,
    /// A `crontab` file.
    Crontab,
    /// A Windows Task Scheduler XML export.
    WindowsTask,
    /// A systemd `.timer` unit.
    SystemdTimer,
    /// An AWS EventBridge rule or schedule in Terraform (`aws_cloudwatch_event_rule`,
    /// `aws_cloudwatch_event_target`, `aws_scheduler_schedule`).
    AwsEventBridge,
    /// A GCP Cloud Scheduler job in Terraform (`google_cloud_scheduler_job`).
    GcpCloudScheduler,
    /// An Azure Automation schedule in Terraform (`azurerm_automation_schedule`).
    AzureAutomation,
    /// APScheduler or a `schedule.every(...)` call in Python.
    PythonScheduler,
    /// Celery beat: `celery.schedules` or a `beat_schedule` setting.
    CeleryBeat,
    /// A Rust scheduler crate: `tokio-cron-scheduler` or `clokwerk`.
    RustScheduler,
    /// A recurring in-process timer in code that is neither test nor UI code:
    /// `setInterval` in JavaScript, `scheduleAtFixedRate` and
    /// `scheduleWithFixedDelay` in Java and Kotlin, `PeriodicTimer` in C#,
    /// `tokio::time::interval` in Rust, `@tasks.loop` in Python. A JavaScript
    /// file is server code when it imports a Node module, reads `process`, sits
    /// in a server directory, or shows no UI marker in a scan whose
    /// `package.json` files declare no UI framework. A `<script>` of an HTML,
    /// Vue, Svelte or Astro file is UI code whatever it reads, and Astro
    /// frontmatter and markup expressions are server code.
    RecurringTimer,
    /// A cron-shaped value (five or six fields with a `*`) in YAML, compose or
    /// an environment file. It can be a setting that no code reads.
    CronExpression,
    /// A `schedule` trigger in a CI file: GitHub Actions or Azure Pipelines.
    /// One per cron line.
    CiSchedule,
    /// A cron in the `triggers` of a Wrangler file. One per distinct cron.
    CloudflareCron,
    /// A Kubernetes `CronJob` resource.
    KubernetesCronJob,
    /// `storage.setAlarm(...)` of a Cloudflare Durable Object.
    DurableObjectAlarm,
    /// Android's `AlarmManager`.
    AndroidAlarm,
    /// Android's WorkManager (`androidx.work`), or Flutter's `workmanager`.
    AndroidWork,
    /// Android's `JobScheduler` (`android.app.job`).
    AndroidJob,
}

/// The provider of a Terraform `resource` or `data` block, from the first
/// part of its type: `aws` is `aws`, `azurerm`, `azuread` and `azuredevops`
/// are `azure`, `google` is `gcp`, and every other provider is `other`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TerraformProvider {
    Aws,
    Azure,
    Gcp,
    Other,
}

/// The service family of a Terraform `resource` or `data` block, from an
/// exact table on its type (`aws_sqs_queue` is `queue`,
/// `google_cloud_scheduler_job` is `scheduler`, `aws_s3_bucket` is
/// `storage`). A type outside the table is `other`. Resource names are never
/// read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TerraformService {
    /// Schedules and event rules (`aws_cloudwatch_event_rule`, `aws_scheduler_schedule`,
    /// `google_cloud_scheduler_job`, `azurerm_automation_schedule`).
    Scheduler,
    /// Queues and messaging (`aws_sqs_queue`, `google_pubsub_topic`,
    /// `azurerm_servicebus_queue`, `aws_sns_topic`, `aws_mq_broker`).
    Queue,
    /// Databases (`aws_db_instance`, `aws_dynamodb_table`, `google_sql_database_instance`,
    /// `azurerm_mssql_server`).
    Database,
    /// In-memory caches (`aws_elasticache_cluster`, `azurerm_redis_cache`,
    /// `google_redis_instance`).
    Cache,
    /// Virtual machines and functions (`aws_instance`, `aws_lambda_function`,
    /// `azurerm_linux_virtual_machine`, `google_compute_instance`).
    Compute,
    /// Containers and orchestrators (`aws_ecs_service`, `aws_eks_cluster`,
    /// `aws_ecr_repository`, `azurerm_kubernetes_cluster`, `google_cloud_run_service`).
    Container,
    /// Object, block and file storage (`aws_s3_bucket`, `aws_ebs_volume`,
    /// `azurerm_storage_account`, `google_storage_bucket`).
    Storage,
    /// Networks, load balancers and DNS (`aws_vpc`, `aws_lb`, `azurerm_virtual_network`,
    /// `google_compute_network`).
    Network,
    /// Roles, policies and service accounts (`aws_iam_role`, `azurerm_role_assignment`,
    /// `google_service_account`).
    Identity,
    /// Metrics, alarms and log sinks (`aws_cloudwatch_metric_alarm`,
    /// `azurerm_monitor_metric_alert`, `google_monitoring_alert_policy`).
    Monitoring,
    /// Secret stores and keys (`aws_secretsmanager_secret`, `azurerm_key_vault`,
    /// `google_secret_manager_secret`).
    Secret,
    /// A resource type outside the table.
    Other,
}

/// A cloud provider SDK family: `aws`, `azure`, `gcp` or `cloudflare`.
/// Recognized from the package or namespace prefix of an import, of a package
/// a manifest declares, or of a `class` attribute in XML configuration, such
/// as `com.amazonaws`, `@azure`, `google.cloud`, `cloudflare`, `@cloudflare`,
/// `wrangler`, `partyserver` or `cf/config`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CloudKind {
    Aws,
    Azure,
    Gcp,
    Cloudflare,
}

/// A browser automation tool: `playwright`, `puppeteer`, `selenium`,
/// `webdriverio`, `cypress`, `nightwatch` or `stagehand`. Recognized from
/// package imports, manifest packages and a constructed `Stagehand` client. A
/// tool is kept apart from external providers, which are under `providers`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BrowserToolKind {
    Playwright,
    Puppeteer,
    Selenium,
    Webdriverio,
    Cypress,
    Nightwatch,
    Stagehand,
}

/// The closed list of configuration key names the report may count: database
/// URL, driver, user name and password, connection string, broker and mail
/// settings, server port, active profiles, cron expression, and similar. A key
/// outside this list is not counted. Keys are matched with case, `.`, `-`, `_`,
/// `:` and spaces ignored, so `spring.datasource.url` and
/// `SPRING_DATASOURCE_URL` are one key. Values are never recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConfigKey {
    DatabaseUrl,
    DatabaseDriver,
    DatabaseUsername,
    DatabasePassword,
    ConnectionString,
    HibernateDialect,
    JpaDdlAuto,
    BrokerUrl,
    KafkaBootstrapServers,
    RabbitmqHost,
    RedisHost,
    MongoUri,
    MailHost,
    MailPort,
    LdapUrl,
    ServerPort,
    ContextPath,
    ActiveProfiles,
    CronExpression,
    QuartzJobStore,
    AwsRegion,
    QueueConnection,
    CacheDriver,
    MailMailer,
}

/// How first-party files build, package and ship the system: container,
/// Kubernetes, Helm, infrastructure-as-code, CI, deployment and server files.
/// Counts are of files or declarations by closed kind. File names, image
/// names, registries, tags and service names are never recorded. A kind with
/// no evidence is absent from its map. Privacy level does not change this
/// section.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Infra {
    /// Count of files named `Dockerfile`, `Containerfile`, `Dockerfile.*`,
    /// `Containerfile.*`, `*.dockerfile` or `*.containerfile`.
    pub dockerfiles: u64,
    /// Count of Dockerfile `FROM` stages by base image family (`openjdk`,
    /// `node`, `nginx`, `alpine`, `ubuntu`, ...). Registry, name and tag are
    /// dropped. A stage that builds on an earlier stage is not counted; an
    /// image outside the list is `other`, and a reference through a variable is
    /// `unresolved`.
    pub base_images: BTreeMap<BaseImageFamily, u64>,
    /// Count of Docker Compose files: YAML files named `docker-compose*` or
    /// `compose.*`.
    pub compose_files: u64,
    /// Count of services declared in block style under a top-level
    /// `services:` across all compose files; a service written in flow style
    /// (`web: {image: nginx}`) is not counted.
    pub compose_services: u64,
    /// Count of `image:` entries of block-style compose services by image
    /// family, with the same keys as `base_images`.
    pub compose_images: BTreeMap<BaseImageFamily, u64>,
    /// Count of YAML files with at least one Kubernetes resource, a document
    /// with a top-level `apiVersion` and `kind`. CI files, compose files and
    /// Helm `Chart.yaml` files are not counted here, and a `kind` that has a
    /// `{` (a template expression) is skipped.
    pub kubernetes_files: u64,
    /// Count of Kubernetes resources, one per YAML document, keyed by the
    /// resource `kind` (`deployment`, `service`, `config_map`, ...; `other` for
    /// a `kind` not in the list).
    pub kubernetes_kinds: BTreeMap<KubernetesKind, u64>,
    /// Count of Helm `Chart.yaml` files with a top-level `apiVersion` and
    /// `name`.
    pub helm_charts: u64,
    /// Count of infrastructure-as-code files, keyed by `terraform` (a `.tf`
    /// file) or `cloudformation` (a YAML, JSON, `.template` or `.cfn` file whose
    /// text contains `AWSTemplateFormatVersion`, or `Resources` and
    /// `Type: AWS::`, or `"Resources"` and `"Type": "AWS::`, in any of those
    /// file types, written with exactly that spacing and quoting).
    pub iac: BTreeMap<IacKind, u64>,
    /// Count of CI configuration files, keyed by system (`github_actions`,
    /// `gitlab_ci`, `jenkins`, `azure_pipelines`, `circleci`, `bitbucket`) and
    /// recognized from the file's name or path: a `.yml` or `.yaml` file with
    /// directories named `.github` and `workflows` in its path; a `config.yml`
    /// or `config.yaml` with a `.circleci` directory in its path;
    /// `.gitlab-ci.yml`
    /// or `.yaml`; `azure-pipelines.yml` or `.yaml`; `bitbucket-pipelines.yml`;
    /// and `Jenkinsfile`, `Jenkinsfile.*` or `*.jenkinsfile`.
    pub ci: BTreeMap<CiSystem, u64>,
    /// Files with deployment, packaging or platform-marker evidence, keyed
    /// by `war`, `ear`, `iis_config`, `procfile`, `systemd_service`,
    /// `systemd_timer`, `cloudflare_wrangler`, `cloudflare_durable_objects`,
    /// `windows_win_exe`, `windows_library`, `windows_installer`,
    /// `windows_installer_artifact` or `apify_actor`. These are file observations, not proof
    /// that a deployment exists or works. `war` and `ear` count each binary
    /// `.war` or `.ear` file, each `pom.xml` with that `<packaging>`, and each
    /// `build.gradle` or `build.gradle.kts` that applies the Gradle plugin of
    /// that name: in a `plugins` block on one line or many, or with
    /// `apply plugin:`. A plugin declared `apply false` is not counted.
    /// `cloudflare_wrangler` counts Wrangler and Cloudflare Worker config
    /// files. `cloudflare_durable_objects` counts files with Durable Objects
    /// bindings, migrations or source types. `windows_win_exe` and
    /// `windows_library` count Windows project files by `OutputType`;
    /// `windows_installer` counts installer projects and scripts, and
    /// `windows_installer_artifact` counts built packages separately.
    pub deployment: BTreeMap<DeploymentKind, u64>,
    /// Count of application and web server configuration or descriptor files,
    /// keyed by server (`tomcat`, `jetty`, `wildfly`, `weblogic`, `websphere`,
    /// `glassfish`, `liberty`, `iis`, `nginx`, `apache_httpd`). A server is
    /// recognized from the file's name, or from `server.xml` and
    /// `context.xml`: a `Server` root in `server.xml` or a `Context` root in
    /// `context.xml` is `tomcat`, and a `server` root with a `featureManager`
    /// element is `liberty`. Any other `server.xml` is not counted.
    pub application_platforms: BTreeMap<AppServer, u64>,
    /// Count of Terraform `resource` and `data` blocks in `.tf` files by
    /// provider, from the first part of the type (`aws`, `azurerm`,
    /// `google`, ...; any other provider is `other`).
    pub terraform_providers: BTreeMap<TerraformProvider, u64>,
    /// Count of Terraform `resource` and `data` blocks in `.tf` files by
    /// service family, from the type (`queue` for `aws_sqs_queue`, `scheduler`
    /// for `google_cloud_scheduler_job`, `other` outside the table). Resource
    /// names are never read.
    pub terraform_services: BTreeMap<TerraformService, u64>,
    /// Count of CI jobs that deploy: one per GitHub Actions, GitLab CI,
    /// CircleCI or Azure Pipelines job, Bitbucket step, Azure `- job:` item
    /// or Jenkinsfile stage whose block runs `terraform apply`, `kubectl
    /// apply`, a cloud deploy action (`uses:` or `task:` naming a deploy),
    /// a `cdk`/`sam`/`serverless`/`firebase`/`wrangler`/`flyctl`/`vercel`/
    /// `amplify` deploy, or a mobile store upload (`fastlane pilot`/`deliver`/
    /// `supply`/`release`, `upload-google-play`, `upload-testflight`,
    /// `eas submit`). A CI file with no job blocks that runs a deploy command
    /// counts one.
    ///
    /// A GitHub Actions job switched off with `if: false` is not counted.
    pub ci_deploy_jobs: u64,
    /// Count of GitHub Actions jobs by where they run. A job that only calls a
    /// reusable workflow has no runner and is not counted. Empty with no
    /// GitHub Actions job.
    pub ci_runners: BTreeMap<CiRunner, u64>,
    /// Count of GitHub Actions jobs switched off with a constant `if: false`.
    pub ci_disabled_jobs: u64,
    /// Count of CI jobs that publish a release: a GitHub release, a package or
    /// container push, or an app store upload. A job can also be in
    /// `ci_deploy_jobs`.
    pub ci_release_jobs: u64,
    /// Evidence of how a release reaches users, by channel: matching lines in
    /// CI files and build scripts, bundle settings and updater packages. Empty
    /// when none is found.
    pub release_channels: BTreeMap<ReleaseChannel, u64>,
    /// Signing, packaging and deploy commands in build scripts.
    pub scripts: ScriptFacts,
    /// Database migration tools in use, by tool: the number of files that show
    /// it. A file shows a tool by its name or place (`prisma.config.ts`,
    /// `migration_lock.toml`, `drizzle.config.ts`, `V1__a.sql`, `alembic.ini`),
    /// by what a migration of the tool always holds (`MigrationInterface`,
    /// `down_revision`, `ActiveRecord::Migration`), or by its command (`prisma
    /// migrate`, `wrangler d1 migrations`) in a manifest, script, CI or compose
    /// file. SQL files in a `migrations` directory beside a Wrangler file are
    /// `cloudflare_d1`, unless they are another tool's. Empty when none is found.
    pub migration_tools: BTreeMap<MigrationTool, u64>,
    /// Operations and build facts: observability, migrations, signing, lint
    /// and format configs, toolchain pins, image pinning and CI test commands.
    pub ops: OpsFacts,
    /// Node.js versions declared in Dockerfiles and version files, keyed by
    /// source and numeric version: `docker_final:<version>` for a Node `FROM`
    /// stage that is the last stage (the final image), `docker_build:<version>`
    /// for a Node `FROM` stage before the last stage, and
    /// `version_file:<version>` for the first numeric version in a `.nvmrc`
    /// or `.node-version` file. The value is the count of stages or files.
    /// Versions are numeric only: a leading `v` is dropped and an image tag
    /// keeps only its leading numeric version (`node:22-bookworm` gives `22`,
    /// `node:20.11.0-alpine` gives `20.11.0`). A stage alias resolves to the
    /// stage it names. A non-numeric value (`latest`, `lts`, `current`,
    /// `lts/*`, `22.x`) is not counted.
    pub node_versions: BTreeMap<String, u64>,
}

/// Operations and build facts, each a count. Every field is present and 0
/// when nothing was found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct OpsFacts {
    /// Observability libraries and configuration.
    pub observability: ObservabilityFacts,
    /// Database migration tools and migration files.
    pub migrations: MigrationFacts,
    /// Signing and mobile store upload settings in build files and CI.
    pub signing: SigningFacts,
    /// Count of lint and format configuration files (`.eslintrc*`,
    /// `eslint.config.*`, `.prettierrc*`, `ruff.toml`, `.flake8`, `.golangci.yml`,
    /// `.rubocop.yml`, `.clang-format`, `rustfmt.toml`, `checkstyle.xml`,
    /// `.editorconfig`, and a `pyproject.toml` holding a `[tool.ruff]`,
    /// `[tool.black]`, `[tool.isort]`, `[tool.mypy]` or `[tool.flake8]` table).
    pub lint_format_configs: u64,
    /// Count of toolchain pin files: `.nvmrc`, `.node-version`,
    /// `.tool-versions`, `.mise.toml`, `rust-toolchain`, `rust-toolchain.toml`,
    /// `.fvmrc`, `.flutter-version`, `global.json`, `.python-version`,
    /// `.ruby-version`, `.java-version`, `.sdkmanrc`, `.go-version`.
    pub toolchain_pins: u64,
    /// Dockerfile base image pinning, one count per external `FROM` stage.
    pub image_pinning: ImagePinning,
    /// Count of test commands in CI configuration files: `npm test`,
    /// `yarn test`, `pnpm test`, `vitest`, `jest`, `mocha`, `mvn test`,
    /// `mvn verify`, `gradle test`, `gradlew test`, `pytest`, `tox`,
    /// `go test`, `cargo test`, `dotnet test`, `phpunit`, `rspec`,
    /// `flutter test`, `swift test`, `xcodebuild test`, `ctest`, `bazel test`,
    /// `make test`, `just test`, `ng test`.
    pub ci_test_commands: u64,
}

/// Observability evidence, a count per kind. In source files only import lines
/// are read; elsewhere only manifests, build files, CI, container and
/// deployment files and known configuration files are. A name must stand alone
/// as a word (`Scrollbar` is not `rollbar`), so vendor names in tables, content
/// and test data are not counted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ObservabilityFacts {
    /// Logging library evidence: log4j, logback, slf4j, winston, pino,
    /// logrus, zap, zerolog, log4net, nlog, serilog, monolog, structlog,
    /// loguru, env_logger, logging.
    pub logging: u64,
    /// Metrics library evidence: micrometer, prometheus, dropwizard
    /// metrics, statsd, datadog, graphite, prom-client, newrelic, kamon.
    pub metrics: u64,
    /// Tracing library evidence: opentelemetry, otel, jaeger, zipkin,
    /// sleuth, aws-xray, dd-trace, tracing-subscriber, tracing-opentelemetry.
    pub tracing: u64,
    /// Error reporting library evidence: sentry, rollbar, bugsnag,
    /// airbrake, honeybadger, raygun, exceptionless, crashlytics, elmah.
    pub error_reporting: u64,
    /// Alerting library or configuration evidence: alertmanager, pagerduty,
    /// opsgenie, grafana, victorops, alerta.
    pub alerting: u64,
    /// Observability configuration files: `log4j2.xml`, `log4j2.properties`,
    /// `log4j.properties`, `logback.xml`, `logback-spring.xml`, `prometheus.yml`,
    /// `prometheus.yaml`, `alertmanager.yml`, `alertmanager.yaml`,
    /// `otel-collector.yaml`, `otel-collector-config.yaml`, `datadog.yaml`,
    /// `fluentd.conf`, `fluent-bit.conf`, `vector.toml`, `filebeat.yml`,
    /// `logstash.conf`.
    pub config_files: u64,
}

/// A tool that changes the structure of a database in steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MigrationTool {
    Prisma,
    Drizzle,
    Knex,
    Typeorm,
    Sequelize,
    CloudflareD1,
    Supabase,
    Flyway,
    Liquibase,
    EntityFramework,
    Alembic,
    Django,
    Rails,
    Laravel,
    Doctrine,
    Goose,
    GolangMigrate,
    Diesel,
    Sqlx,
}

/// Database migration evidence. `tools` reads the same places as
/// `ObservabilityFacts`, by the same word rule.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct MigrationFacts {
    /// Migration tool evidence: flyway, liquibase, alembic, prisma migrate,
    /// knex, typeorm, sequelize, django migrations, diesel_migrations,
    /// sqlx migrate, refinery, goose, golang-migrate, entityframeworkcore
    /// migrations, activerecord migrations, doctrine migrations. A file that
    /// shows a tool of `migration_tools` and holds none of these words adds one.
    pub tools: u64,
    /// Migration files: a file under a `migrations`, `Migrations`, `migrate` or
    /// `migration` directory, a Flyway `V<number>__` or `R__` name, a Liquibase
    /// changelog, an Alembic revision under `versions`, or a SQL file beside
    /// Drizzle's `meta/_journal.json`. Snapshots and journals in those
    /// directories count.
    pub files: u64,
    /// Of `files`, those that hold a change: SQL, code or a changelog, without
    /// snapshots, journals, lock files and designer files.
    pub scripts: u64,
    /// Of `scripts`, those that change a table that exists: add, alter or rename
    /// a column, a key or a table, or change a type. A script counts in each of
    /// the three groups it fits. In SQL, a statement about a table that the same
    /// script creates is a part of creating it, and counts in none but
    /// `changing_data`. The part or file that takes a change back (`down`) is not
    /// read, nor is the body of a function, procedure or trigger, which runs
    /// later, or SQL that is built at run time. SQLite's copy into a new table
    /// that then takes the old name, or back from one that is dropped, is an
    /// alteration, not a drop or a data change. SQL in a string of a migration in code is read by the same rules.
    pub altering: u64,
    /// Of `scripts`, those that drop a table or a column.
    pub dropping: u64,
    /// Of `scripts`, those that write rows: insert, update, delete, truncate, or
    /// a data step of the tool (`RunPython`, `InsertData`). A temporary table has
    /// no rows that count.
    pub changing_data: u64,
}

/// Signing and store upload evidence in build files, build scripts and CI.
/// Comments and disabled signing (`--no-codesign`) are not counted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SigningFacts {
    /// Android signing config occurrences (`signingConfigs` in Gradle files).
    pub android_signing_configs: u64,
    /// iOS export options: `ExportOptions*.plist` files and
    /// `-exportOptionsPlist` or `--export-options-plist` flags.
    pub ios_export_options: u64,
    /// Fastlane files: `Fastfile`, `Appfile`, `Matchfile`, `Deliverfile`,
    /// `Scanfile`, `Snapfile`, `Gymfile`, `Pilotfile`, and anything under
    /// `fastlane/`.
    pub fastlane_configs: u64,
    /// Code-signing steps in build files, build scripts and CI: `codesign`, `signtool`,
    /// `jarsigner`, `apksigner`, `osslsigncode`.
    pub code_signing_steps: u64,
    /// Mobile store upload settings: `fastlane pilot`, `fastlane deliver`,
    /// `fastlane supply`, `upload_to_play_store`, `upload_to_app_store`,
    /// `upload-google-play`, `upload-testflight`, `app-store-connect`.
    pub store_upload_settings: u64,
}

/// Dockerfile base image pinning: `latest`, a named or numeric tag, or a
/// digest.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ImagePinning {
    /// Base images with no tag or the `latest` tag.
    pub latest: u64,
    /// Base images pinned to a named or numeric tag other than `latest`.
    pub tag: u64,
    /// Base images pinned to a digest (`@sha256:...`).
    pub digest: u64,
}

impl OpsFacts {
    /// Adds the counts of `other` into this one.
    pub fn add(&mut self, other: &OpsFacts) {
        self.observability.logging += other.observability.logging;
        self.observability.metrics += other.observability.metrics;
        self.observability.tracing += other.observability.tracing;
        self.observability.error_reporting += other.observability.error_reporting;
        self.observability.alerting += other.observability.alerting;
        self.observability.config_files += other.observability.config_files;
        self.migrations.tools += other.migrations.tools;
        self.migrations.files += other.migrations.files;
        self.migrations.scripts += other.migrations.scripts;
        self.migrations.altering += other.migrations.altering;
        self.migrations.dropping += other.migrations.dropping;
        self.migrations.changing_data += other.migrations.changing_data;
        self.signing.android_signing_configs += other.signing.android_signing_configs;
        self.signing.ios_export_options += other.signing.ios_export_options;
        self.signing.fastlane_configs += other.signing.fastlane_configs;
        self.signing.code_signing_steps += other.signing.code_signing_steps;
        self.signing.store_upload_settings += other.signing.store_upload_settings;
        self.lint_format_configs += other.lint_format_configs;
        self.toolchain_pins += other.toolchain_pins;
        self.image_pinning.latest += other.image_pinning.latest;
        self.image_pinning.tag += other.image_pinning.tag;
        self.image_pinning.digest += other.image_pinning.digest;
        self.ci_test_commands += other.ci_test_commands;
    }
}

/// The family of a container image, read from a Dockerfile `FROM` or a compose
/// `image:`. Registry, namespace, name and tag are matched against a fixed
/// table and then dropped. `scratch` is the empty image, `other` is an image
/// not in the table, and `unresolved` is a reference through a variable
/// (it contains `$`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BaseImageFamily {
    Scratch,
    Openjdk,
    Temurin,
    Corretto,
    Ibm,
    Tomcat,
    Jetty,
    Wildfly,
    Payara,
    Liberty,
    Node,
    Nginx,
    Httpd,
    Php,
    Python,
    Ruby,
    Golang,
    Dotnet,
    Maven,
    Gradle,
    Alpine,
    Ubuntu,
    Debian,
    Centos,
    Rhel,
    Amazonlinux,
    Busybox,
    Mysql,
    Postgres,
    Mariadb,
    Mongo,
    Redis,
    Rabbitmq,
    Kafka,
    Other,
    Unresolved,
}

/// A Kubernetes resource `kind`, matched exactly. A `kind` not in the list is
/// `other`; a `kind` that is a template expression is skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum KubernetesKind {
    Deployment,
    StatefulSet,
    DaemonSet,
    ReplicaSet,
    Job,
    CronJob,
    Pod,
    Service,
    Ingress,
    ConfigMap,
    Secret,
    PersistentVolumeClaim,
    PersistentVolume,
    Namespace,
    ServiceAccount,
    Role,
    ClusterRole,
    RoleBinding,
    ClusterRoleBinding,
    HorizontalPodAutoscaler,
    NetworkPolicy,
    StorageClass,
    CustomResourceDefinition,
    Kustomization,
    Other,
}

/// An infrastructure-as-code tool. `terraform` is a file with the `.tf`
/// extension. `cloudformation` is a YAML, JSON, `.template` or `.cfn` file
/// whose text contains `AWSTemplateFormatVersion`, or `Resources` and
/// `Type: AWS::`, or `"Resources"` and `"Type": "AWS::`, in any of those file
/// types, written with exactly that spacing and quoting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IacKind {
    Terraform,
    Cloudformation,
}

/// A CI system, recognized from the configuration file's name or path: a
/// `.yml` or `.yaml` file with directories named `.github` and `workflows` in
/// its path, `.gitlab-ci.yml` or `.yaml`, `Jenkinsfile`, `Jenkinsfile.*` or
/// `*.jenkinsfile`, `azure-pipelines.yml` or `.yaml`, a `config.yml` or
/// `config.yaml` with a `.circleci` directory in its path, and
/// `bitbucket-pipelines.yml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CiSystem {
    GithubActions,
    GitlabCi,
    Jenkins,
    AzurePipelines,
    Circleci,
    Bitbucket,
}

/// A packaging or deployment descriptor kind. `procfile` is a file named
/// `Procfile`. `systemd_service` is a `.service` file with a `[Service]`
/// section and `systemd_timer` is a `.timer` file with a `[Timer]` section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DeploymentKind {
    /// A binary `.war` file, a Maven `war` packaging, or a `build.gradle` or
    /// `build.gradle.kts` that applies the Gradle `war` plugin: in a
    /// `plugins` block on one line or many (`id 'war'`, `id("war")`, `war`),
    /// or with `apply plugin: 'war'` or `apply(plugin = "war")`. A plugin
    /// declared `apply false` is not counted. Counted once per build file.
    War,
    /// A binary `.ear` file, a Maven `ear` packaging, or a Gradle build file
    /// that applies the `ear` plugin, read as for `war`.
    Ear,
    /// A `web.config` file.
    IisConfig,
    Procfile,
    SystemdService,
    SystemdTimer,
    /// A Wrangler or Cloudflare Worker configuration file: `wrangler.toml`,
    /// `wrangler.json`, `wrangler.jsonc`, `wrangler.<name>.toml`/`.json`/
    /// `.jsonc`, `wrangler.config.*` or `cloudflare.config.*`. One per file.
    CloudflareWrangler,
    /// A file with Durable Objects evidence, counted once per file: a Wrangler
    /// or Cloudflare config that names `durable_objects`, `durableObject`,
    /// `new_classes` or `new_sqlite_classes`, or a first-party source file
    /// that names `DurableObject`/`durableObject` types or bindings or
    /// references `partyserver`.
    CloudflareDurableObjects,
    /// A `.csproj`, `.vbproj` or `.fsproj` project whose `OutputType` is
    /// `WinExe`: a Windows GUI executable. One per project file.
    WindowsWinExe,
    /// A Windows-targeted `.csproj`, `.vbproj` or `.fsproj` project whose
    /// `OutputType` is `Library`: a legacy non-SDK .NET Framework project, a
    /// project whose target framework contains `-windows`, or one that uses
    /// WPF, Windows Forms, WinUI or the Windows App SDK. One per project file.
    WindowsLibrary,
    /// A Windows installer file: `.vdproj`, `.wixproj`, `.wxs`, `.iss`,
    /// `.nsi`, `.aip`, `.msi`, `.msix` or `.msixbundle`. One per file.
    WindowsInstaller,
    WindowsInstallerArtifact,
    /// An Apify Actor: an `actor.json` in an `.actor` directory. One per file.
    ApifyActor,
}

/// An application or web server, recognized from the name of a configuration
/// or descriptor file (`weblogic.xml`, `jboss-web.xml`, `nginx.conf`,
/// `httpd.conf`, `web.config`, and similar) or from `server.xml` and
/// `context.xml`: a `Server` root in `server.xml` or a `Context` root in
/// `context.xml` is Tomcat, and a `server` root in `server.xml` with a
/// `featureManager` element is Liberty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AppServer {
    Tomcat,
    Jetty,
    Wildfly,
    Weblogic,
    Websphere,
    Glassfish,
    Liberty,
    Iis,
    Nginx,
    ApacheHttpd,
}
