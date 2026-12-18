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

/// What the code and configuration reach out to. Every `Tally` counts files
/// and references: an import counts once for a file with no other use of the
/// same kind, and each use (a created or declared type, a call, a connection
/// string) counts one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Touchpoints {
    /// Database drivers and connection-string types.
    pub databases: BTreeMap<DatabaseKind, Tally>,
    /// Message queues and brokers.
    pub queues: BTreeMap<QueueKind, Tally>,
    /// REST and HTTP client libraries.
    pub http_clients: BTreeMap<HttpClientKind, Tally>,
    /// SOAP, WCF and WSDL.
    pub web_services: BTreeMap<WebServiceKind, Tally>,
    /// Mail, file transfer and directory protocols.
    pub protocols: BTreeMap<ProtocolKind, Tally>,
    /// Reads and writes by file path: `File`, `fs`, `fopen`.
    pub file_io: Tally,
    /// Cron and batch definitions.
    pub schedules: BTreeMap<ScheduleKind, Tally>,
    /// Cloud SDKs, by package family, from imports and manifests.
    pub cloud: BTreeMap<CloudKind, Tally>,
    /// Configuration keys from a fixed allowlist, and how often they are set.
    /// Values are never read into the Report, only the key's name when it is
    /// a variant of [`ConfigKey`].
    pub config_keys: BTreeMap<ConfigKey, u64>,
}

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
    /// JDBC in use, vendor not told.
    OtherJdbc,
    /// A connection string or driver of a kind not in this list.
    Other,
}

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
    /// Another JS HTTP library from a fixed list (`got`, `superagent`, `ky`).
    OtherJs,
    Guzzle,
    /// `curl_*` functions in PHP.
    Curl,
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProtocolKind {
    Smtp,
    Ftp,
    Sftp,
    Ldap,
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CloudKind {
    Aws,
    Azure,
    Gcp,
}

/// The configuration key names the report may carry. A key outside this list
/// is not counted. Keys are matched with case, `.`, `-` and `_` ignored, so
/// `spring.datasource.url` and `SPRING_DATASOURCE_URL` are one key.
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

#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Infra {
    /// Dockerfiles and Containerfiles.
    pub dockerfiles: u64,
    /// `FROM` stages by base image family. A stage that builds on an earlier
    /// stage is not counted; an image outside the list is `other`, and a
    /// reference through a build argument is `unresolved`.
    pub base_images: BTreeMap<BaseImageFamily, u64>,
    pub compose_files: u64,
    /// Services across all compose files.
    pub compose_services: u64,
    /// Compose `image:` entries by family.
    pub compose_images: BTreeMap<BaseImageFamily, u64>,
    /// Files with at least one Kubernetes resource.
    pub kubernetes_files: u64,
    /// Kubernetes resources by `kind`.
    pub kubernetes_kinds: BTreeMap<KubernetesKind, u64>,
    /// `Chart.yaml` files.
    pub helm_charts: u64,
    /// Infrastructure-as-code files by tool.
    pub iac: BTreeMap<IacKind, u64>,
    /// CI configuration files by system.
    pub ci: BTreeMap<CiSystem, u64>,
    /// Packaging and deployment descriptors, one per file or declaration.
    pub deployment: BTreeMap<DeploymentKind, u64>,
    /// Application and web servers whose config or descriptor files exist.
    pub application_platforms: BTreeMap<AppServer, u64>,
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IacKind {
    Terraform,
    Cloudformation,
}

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
