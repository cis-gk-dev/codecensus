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

/// What the code and configuration of first-party files reach out to. Each
/// map is keyed by a closed kind and holds a `Tally` of files and references:
/// a file that only imports a library counts one reference for that kind, and
/// a file with uses of it (a created or declared type, a call, a connection
/// string, a configuration entry) counts one reference per use. Names, hosts
/// and credentials are never recorded, only the kind. A kind with no evidence
/// is absent from its map. Privacy level does not change this section.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Touchpoints {
    /// Database kinds in use, keyed by vendor (`mysql`, `postgresql`,
    /// `oracle`, `sql_server`, `mongodb`, `redis`, ...). `other_jdbc` is JDBC
    /// in use with the vendor not told: a `jdbc:` URL of a vendor that has no
    /// key of its own, or vendor-neutral JDBC (`DriverManager`,
    /// `JdbcTemplate`, `java.sql.Connection`, `javax.sql.DataSource`). The same
    /// code can report `other_jdbc` and a vendor, so `other_jdbc` is not a
    /// second database. `other` is a connection string or driver of a kind not
    /// in the list. Evidence is driver and client imports, manifest packages,
    /// types such as `SqlConnection`, and connection strings (`jdbc:` URLs, URL
    /// schemes, PDO DSNs, ADO.NET strings, driver class names). Each value is
    /// the files and references showing that kind.
    pub databases: BTreeMap<DatabaseKind, Tally>,
    /// Message queue and broker kinds in use, keyed by product (`jms`,
    /// `activemq`, `rabbitmq`, `kafka`, `ibm_mq`, `msmq`, `azure_service_bus`,
    /// `sqs`, `google_pubsub`; `amqp` is an `amqp://` URL with the broker
    /// unknown). Evidence is client imports, manifest packages, types such as
    /// `KafkaTemplate`, and URLs. Each value is the files and references
    /// showing that kind. Queue and topic names are not recorded.
    pub queues: BTreeMap<QueueKind, Tally>,
    /// HTTP and REST client libraries in use, keyed by library (for example
    /// `spring_rest_template`, `okhttp`, `dotnet_http_client`, `axios`,
    /// `fetch`, `guzzle`, `curl`). `other_js` is one of these JS libraries
    /// that has no key of its own: `got`, `superagent`, `ky`, `needle`,
    /// `request` or `request-promise`. Evidence is imports, manifest packages,
    /// created types and calls. Each value is the files and references showing
    /// that client.
    pub http_clients: BTreeMap<HttpClientKind, Tally>,
    /// SOAP, WCF and WSDL usage, keyed by `soap_api` (a SOAP or WCF stack),
    /// `wsdl_file` (a `.wsdl` file) or `asmx_file` (an `.asmx` file). Evidence
    /// for `soap_api` is an import or type of a SOAP or WCF stack in code, a
    /// SOAP or WCF package a manifest declares, and a `<client><endpoint>`
    /// element in .NET configuration. Each value is the files and references
    /// showing that kind; a `.wsdl` or `.asmx` file counts one reference.
    pub web_services: BTreeMap<WebServiceKind, Tally>,
    /// Mail, file transfer and directory protocols in use, keyed by `smtp`,
    /// `ftp`, `sftp` or `ldap`. Evidence is client imports, manifest packages,
    /// created types, PHP functions such as `mail`, URL schemes, a
    /// `<mailSettings><smtp>` element in .NET configuration, and a bare `smtp`
    /// value under a driver key such as `MAIL_MAILER` or a PHP config
    /// `'mailer'`. Each value is the files and references showing that
    /// protocol.
    pub protocols: BTreeMap<ProtocolKind, Tally>,
    /// Files and references for reads and writes by file path: Java and .NET
    /// file types, JS `fs` modules and calls, PHP file functions such as
    /// `fopen`. Zeros when none is found.
    pub file_io: Tally,
    /// Scheduled and batch job mechanisms in use, keyed by mechanism
    /// (`quartz`, `spring_scheduled`, `spring_batch`, `hangfire`,
    /// `js_scheduler`, `laravel_schedule`, `crontab`, `windows_task`,
    /// `systemd_timer`). Evidence is scheduler imports and annotations, the
    /// Hangfire `RecurringJob` and `BackgroundJob` types, Laravel `$schedule`
    /// calls, and file kinds such as a `crontab`, `*.cron` or `*.crontab` file
    /// or a `.timer` unit. Each value is the files and references showing that
    /// mechanism.
    pub schedules: BTreeMap<ScheduleKind, Tally>,
    /// Cloud SDK families in use, keyed by `aws`, `azure` or `gcp`. Evidence
    /// is the package or namespace prefix of an import, of a package a
    /// manifest declares, or of a `class` attribute in XML configuration (a
    /// Spring bean, for example). Each value is the files and references
    /// showing that family.
    pub cloud: BTreeMap<CloudKind, Tally>,
    /// Occurrences of allowlisted configuration keys, keyed by a fixed
    /// vocabulary (for example `database_url`, `database_password`,
    /// `server_port`, `broker_url`). Each value is the number of times that
    /// key is set across first-party configuration files: `.properties`, YAML
    /// and `.env` files, `appsettings*.json` and `local.settings.json`, and XML
    /// (`.xml` other than `pom.xml`, and `.config`), where XML keys are
    /// `appSettings` entries and `property` names. `connection_string` also
    /// counts each entry of a `ConnectionStrings` JSON object or
    /// `connectionStrings` XML element. Matching ignores case and `.`, `-`,
    /// `_`, `:` and spaces. Values are not recorded, and a key outside the
    /// allowlist is not counted.
    pub config_keys: BTreeMap<ConfigKey, u64>,
}

/// A database or data store, by vendor. Recognized from driver and client
/// package imports and packages declared in manifests, created or declared
/// types such as `SqlConnection`, PHP connect functions, and connection
/// strings: `jdbc:` URLs, URL schemes such as `postgres://` and `mongodb://`,
/// PDO DSNs, ADO.NET connection strings and `providerName` values, JDBC driver
/// class names, and bare driver names in keys such as `DB_CONNECTION`. Only
/// the kind is kept, never the string.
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
    /// JDBC in use, vendor not told: a `jdbc:` URL of a vendor not in this
    /// list, or vendor-neutral JDBC (`DriverManager`, `JdbcTemplate`,
    /// `java.sql.Connection`, `javax.sql.DataSource`). It can appear beside a
    /// vendor for the same code.
    OtherJdbc,
    /// A connection string or driver of a kind not in this list.
    Other,
}

/// A message queue or broker. Recognized from client package imports and
/// manifest packages, created types such as `KafkaTemplate`, `amqp://` and
/// `kafka://` URLs, SQS endpoint URLs, and driver names in keys such as
/// `QUEUE_CONNECTION`. Only the kind is kept, never a queue or topic name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QueueKind {
    Jms,
    Activemq,
    Rabbitmq,
    /// An `amqp://` URL, broker not told.
    Amqp,
    Kafka,
    IbmMq,
    Msmq,
    AzureServiceBus,
    Sqs,
    GooglePubsub,
}

/// An HTTP or REST client library. Recognized from package imports and
/// manifest packages, created types such as `RestTemplate` or `HttpClient`,
/// and calls such as `fetch` and PHP `curl_init`.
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
}

/// A SOAP, WCF or WSDL touchpoint. Recognized from SOAP package imports and
/// types in code, SOAP and WCF packages a manifest declares, a
/// `<client><endpoint>` element in .NET configuration, and the file extensions
/// `.wsdl` and `.asmx`.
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
/// LDAP. Recognized from client package imports and manifest packages, created
/// types, PHP functions such as `mail` and `ldap_connect`, URL schemes such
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
/// imports and annotations, the Hangfire `RecurringJob` and `BackgroundJob`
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
    /// `node-cron`, `node-schedule`, `agenda`.
    JsScheduler,
    LaravelSchedule,
    /// A `crontab` file.
    Crontab,
    /// A Windows Task Scheduler XML export.
    WindowsTask,
    /// A systemd `.timer` unit.
    SystemdTimer,
}

/// A cloud provider SDK family: `aws`, `azure` or `gcp`. Recognized from the
/// package or namespace prefix of an import, of a package a manifest
/// declares, or of a `class` attribute in XML configuration, such as
/// `com.amazonaws`, `@azure` or `google.cloud`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CloudKind {
    Aws,
    Azure,
    Gcp,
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
    /// Count of services declared under `services:` across all compose files.
    pub compose_services: u64,
    /// Count of `image:` entries of compose services by image family, with
    /// the same keys as `base_images`.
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
    /// file) or `cloudformation` (a YAML, JSON, `.template` or `.cfn` file that
    /// matches by text: `AWSTemplateFormatVersion`, or `Resources` with
    /// `Type: AWS::` in YAML, or `"Resources"` with `"Type": "AWS::` in JSON,
    /// written with exactly that spacing and quoting).
    pub iac: BTreeMap<IacKind, u64>,
    /// Count of CI configuration files, keyed by system (`github_actions`,
    /// `gitlab_ci`, `jenkins`, `azure_pipelines`, `circleci`, `bitbucket`) and
    /// recognized from the file's name or path: a `.yml` or `.yaml` file under
    /// `.github/workflows`; `.circleci/config.yml` or `.yaml`; `.gitlab-ci.yml`
    /// or `.yaml`; `azure-pipelines.yml` or `.yaml`; `bitbucket-pipelines.yml`;
    /// and `Jenkinsfile`, `Jenkinsfile.*` or `*.jenkinsfile`.
    pub ci: BTreeMap<CiSystem, u64>,
    /// Count of packaging and deployment descriptors, keyed by `war`, `ear`,
    /// `iis_config`, `procfile`, `systemd_service` or `systemd_timer`, one per
    /// file or build declaration.
    pub deployment: BTreeMap<DeploymentKind, u64>,
    /// Count of application and web server configuration or descriptor files,
    /// keyed by server (`tomcat`, `jetty`, `wildfly`, `weblogic`, `websphere`,
    /// `glassfish`, `liberty`, `iis`, `nginx`, `apache_httpd`). A server is
    /// recognized from the file's name, or from `server.xml` and
    /// `context.xml`: a `Server` root in `server.xml` or a `Context` root in
    /// `context.xml` is `tomcat`, and a `server` root with a `featureManager`
    /// element is `liberty`. Any other `server.xml` is not counted.
    pub application_platforms: BTreeMap<AppServer, u64>,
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
/// extension. `cloudformation` is a YAML, JSON, `.template` or `.cfn` file that
/// matches by text: `AWSTemplateFormatVersion`, or `Resources` with
/// `Type: AWS::` in YAML, or `"Resources"` with `"Type": "AWS::` in JSON,
/// written with exactly that spacing and quoting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IacKind {
    Terraform,
    Cloudformation,
}

/// A CI system, recognized from the configuration file's name or path: a
/// `.yml` or `.yaml` file under `.github/workflows`, `.gitlab-ci.yml` or
/// `.yaml`, `Jenkinsfile`, `Jenkinsfile.*` or `*.jenkinsfile`,
/// `azure-pipelines.yml` or `.yaml`, `.circleci/config.yml` or `.yaml`, and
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
    /// A `.war` file, a Maven `war` packaging or a Gradle `war` plugin.
    War,
    /// A `.ear` file or a Maven `ear` packaging.
    Ear,
    /// A `web.config` file.
    IisConfig,
    Procfile,
    SystemdService,
    SystemdTimer,
}

/// An application or web server, recognized from the name of a configuration
/// or descriptor file (`weblogic.xml`, `jboss-web.xml`, `nginx.conf`,
/// `httpd.conf`, `web.config`, and similar) or from `server.xml` and
/// `context.xml`: a `Server` or `Context` root is Tomcat, and a `server` root
/// with a `featureManager` element is Liberty.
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
