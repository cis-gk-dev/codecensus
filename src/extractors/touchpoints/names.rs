//! The decision tables. Every name from the scanned tree that becomes a
//! touchpoint is decided here, by an exact row, and nothing else decides one:
//! a module or package name by [`name_hits`], a type, annotation or static
//! call object by [`type_hits`], a function by [`function_hits`], a string
//! value by [`value_hits`] and a configuration key by [`config_key`]. The rows
//! for external providers and other vendors are in `vendors`.

use crate::report::{
    AuthKind as A, BrowserToolKind as B, CloudKind as C, ConfigKey, DatabaseKind as D,
    DeviceCapability as V, HttpClientKind as H, ProtocolKind as P, ProviderKind as E,
    QueueKind as Q, ScheduleKind as S, StorageKind as T, WebScrapingKind as X, WebServiceKind as W,
};

use super::vendors;

/// One thing a file touches. The report maps it to its section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Hit {
    Db(D),
    Queue(Q),
    Http(H),
    Web(W),
    Proto(P),
    Sched(S),
    Cloud(C),
    Provider(E),
    Browser(B),
    Storage(T),
    Device(V),
    Scrape(X),
    Auth(A),
    FileIo,
    /// An S3 client. Which store it talks to is known only from the endpoints
    /// the whole scan sets, so `finish` replaces it.
    S3Client,
    /// `boto3`: AWS, unless every client the scan creates is an S3 client with
    /// another endpoint.
    Boto,
    /// An OpenAI client library, which also speaks to compatible endpoints.
    OpenaiSdk,
    /// An object mapper, with the database family its dialect names. It counts
    /// only when nothing else in the scan names that database.
    Orm(Option<D>),
}

/// Which language a name, type or function table applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Lang {
    Java,
    Csharp,
    Js,
    Php,
    Dart,
    Kotlin,
    Rust,
    Python,
    Swift,
}

/// Module and package rows, lowercase. A row matches a name that equals it or
/// continues it after `.`, `/`, `-`, `:` or `_` (so `org.h2` matches
/// `org.h2.Driver`, never `org.h2o`). A name can match several rows (a cloud
/// family and a queue).
const PREFIXES: &[(&str, Hit)] = &[
    // Databases.
    ("com.mysql", Hit::Db(D::Mysql)),
    ("mysql", Hit::Db(D::Mysql)),
    ("mysqlconnector", Hit::Db(D::Mysql)),
    ("org.mariadb", Hit::Db(D::Mariadb)),
    ("mariadb", Hit::Db(D::Mariadb)),
    ("org.postgresql", Hit::Db(D::Postgresql)),
    ("npgsql", Hit::Db(D::Postgresql)),
    ("pg", Hit::Db(D::Postgresql)),
    ("postgres", Hit::Db(D::Postgresql)),
    ("oracle.jdbc", Hit::Db(D::Oracle)),
    ("oracle.manageddataaccess", Hit::Db(D::Oracle)),
    ("oracle.dataaccess", Hit::Db(D::Oracle)),
    ("system.data.oracleclient", Hit::Db(D::Oracle)),
    ("oracledb", Hit::Db(D::Oracle)),
    ("com.microsoft.sqlserver", Hit::Db(D::SqlServer)),
    ("net.sourceforge.jtds", Hit::Db(D::SqlServer)),
    ("system.data.sqlclient", Hit::Db(D::SqlServer)),
    ("microsoft.data.sqlclient", Hit::Db(D::SqlServer)),
    ("mssql", Hit::Db(D::SqlServer)),
    ("tedious", Hit::Db(D::SqlServer)),
    ("com.ibm.db2", Hit::Db(D::Db2)),
    ("ibm.data.db2", Hit::Db(D::Db2)),
    ("ibm_db", Hit::Db(D::Db2)),
    ("org.h2", Hit::Db(D::H2)),
    ("org.sqlite", Hit::Db(D::Sqlite)),
    ("androidx.room", Hit::Db(D::Sqlite)),
    ("androidx.sqlite", Hit::Db(D::Sqlite)),
    ("android.database.sqlite", Hit::Db(D::Sqlite)),
    ("app.cash.sqldelight", Hit::Db(D::Sqlite)),
    ("com.squareup.sqldelight", Hit::Db(D::Sqlite)),
    ("org.jetbrains.exposed", Hit::Db(D::OtherJdbc)),
    ("org.litote.kmongo", Hit::Db(D::Mongodb)),
    ("system.data.sqlite", Hit::Db(D::Sqlite)),
    ("microsoft.data.sqlite", Hit::Db(D::Sqlite)),
    ("sqlite3", Hit::Db(D::Sqlite)),
    ("better-sqlite3", Hit::Db(D::Sqlite)),
    ("org.hsqldb", Hit::Db(D::Hsqldb)),
    ("org.apache.derby", Hit::Db(D::Derby)),
    ("com.mongodb", Hit::Db(D::Mongodb)),
    ("org.mongodb", Hit::Db(D::Mongodb)),
    ("mongodb", Hit::Db(D::Mongodb)),
    ("mongoose", Hit::Db(D::Mongodb)),
    ("redis.clients", Hit::Db(D::Redis)),
    ("io.lettuce", Hit::Db(D::Redis)),
    ("org.springframework.data.redis", Hit::Db(D::Redis)),
    ("stackexchange.redis", Hit::Db(D::Redis)),
    ("redis", Hit::Db(D::Redis)),
    ("ioredis", Hit::Db(D::Redis)),
    ("predis", Hit::Db(D::Redis)),
    ("com.datastax", Hit::Db(D::Cassandra)),
    ("cassandra-driver", Hit::Db(D::Cassandra)),
    ("system.data.odbc", Hit::Db(D::Odbc)),
    ("system.data.oledb", Hit::Db(D::Oledb)),
    ("java.sql.drivermanager", Hit::Db(D::OtherJdbc)),
    ("java.sql.connection", Hit::Db(D::OtherJdbc)),
    ("javax.sql.datasource", Hit::Db(D::OtherJdbc)),
    // Queues.
    ("javax.jms", Hit::Queue(Q::Jms)),
    ("jakarta.jms", Hit::Queue(Q::Jms)),
    ("org.springframework.jms", Hit::Queue(Q::Jms)),
    ("org.apache.activemq", Hit::Queue(Q::Activemq)),
    ("apache.nms", Hit::Queue(Q::Activemq)),
    ("com.rabbitmq", Hit::Queue(Q::Rabbitmq)),
    ("org.springframework.amqp", Hit::Queue(Q::Rabbitmq)),
    ("rabbitmq.client", Hit::Queue(Q::Rabbitmq)),
    ("amqplib", Hit::Queue(Q::Rabbitmq)),
    ("amqp-connection-manager", Hit::Queue(Q::Rabbitmq)),
    ("phpamqplib", Hit::Queue(Q::Rabbitmq)),
    ("org.apache.kafka", Hit::Queue(Q::Kafka)),
    ("org.springframework.kafka", Hit::Queue(Q::Kafka)),
    ("confluent.kafka", Hit::Queue(Q::Kafka)),
    ("kafkajs", Hit::Queue(Q::Kafka)),
    ("node-rdkafka", Hit::Queue(Q::Kafka)),
    ("rdkafka", Hit::Queue(Q::Kafka)),
    ("com.ibm.mq", Hit::Queue(Q::IbmMq)),
    ("com.ibm.msg.client", Hit::Queue(Q::IbmMq)),
    ("ibm.xms", Hit::Queue(Q::IbmMq)),
    ("system.messaging", Hit::Queue(Q::Msmq)),
    (
        "com.azure.messaging.servicebus",
        Hit::Queue(Q::AzureServiceBus),
    ),
    (
        "com.microsoft.azure.servicebus",
        Hit::Queue(Q::AzureServiceBus),
    ),
    ("azure.messaging.servicebus", Hit::Queue(Q::AzureServiceBus)),
    ("azure_messaging_servicebus", Hit::Queue(Q::AzureServiceBus)),
    ("aws_sdk_sqs", Hit::Queue(Q::Sqs)),
    ("google_cloud_pubsub", Hit::Queue(Q::GooglePubsub)),
    ("microsoft.azure.servicebus", Hit::Queue(Q::AzureServiceBus)),
    ("microsoft.servicebus", Hit::Queue(Q::AzureServiceBus)),
    ("@azure/service-bus", Hit::Queue(Q::AzureServiceBus)),
    ("software.amazon.awssdk.services.sqs", Hit::Queue(Q::Sqs)),
    ("com.amazonaws.services.sqs", Hit::Queue(Q::Sqs)),
    ("amazon.sqs", Hit::Queue(Q::Sqs)),
    ("aws.sqs", Hit::Queue(Q::Sqs)),
    ("@aws-sdk/client-sqs", Hit::Queue(Q::Sqs)),
    ("sqs-consumer", Hit::Queue(Q::Sqs)),
    ("com.google.cloud.pubsub", Hit::Queue(Q::GooglePubsub)),
    ("google.cloud.pubsub", Hit::Queue(Q::GooglePubsub)),
    ("@google-cloud/pubsub", Hit::Queue(Q::GooglePubsub)),
    // HTTP clients.
    (
        "org.springframework.web.client",
        Hit::Http(H::SpringRestTemplate),
    ),
    (
        "org.springframework.web.reactive.function.client",
        Hit::Http(H::SpringWebClient),
    ),
    ("org.springframework.cloud.openfeign", Hit::Http(H::Feign)),
    ("feign", Hit::Http(H::Feign)),
    ("java.net.http", Hit::Http(H::JavaHttpClient)),
    (
        "java.net.httpurlconnection",
        Hit::Http(H::JavaUrlConnection),
    ),
    (
        "javax.net.ssl.httpsurlconnection",
        Hit::Http(H::JavaUrlConnection),
    ),
    ("okhttp3", Hit::Http(H::Okhttp)),
    ("com.squareup.okhttp", Hit::Http(H::Okhttp)),
    ("org.apache.http", Hit::Http(H::ApacheHttpClient)),
    ("org.apache.hc", Hit::Http(H::ApacheHttpClient)),
    ("javax.ws.rs.client", Hit::Http(H::JaxRsClient)),
    ("jakarta.ws.rs.client", Hit::Http(H::JaxRsClient)),
    ("retrofit2", Hit::Http(H::Retrofit)),
    ("io.ktor.client", Hit::Http(H::Ktor)),
    ("restsharp", Hit::Http(H::Restsharp)),
    ("refit", Hit::Http(H::Refit)),
    ("axios", Hit::Http(H::Axios)),
    ("node-fetch", Hit::Http(H::Fetch)),
    ("cross-fetch", Hit::Http(H::Fetch)),
    ("isomorphic-fetch", Hit::Http(H::Fetch)),
    ("undici", Hit::Http(H::Fetch)),
    ("guzzlehttp", Hit::Http(H::Guzzle)),
    ("guzzlehttp/guzzle", Hit::Http(H::Guzzle)),
    // SOAP.
    ("javax.xml.ws", Hit::Web(W::SoapApi)),
    ("jakarta.xml.ws", Hit::Web(W::SoapApi)),
    ("javax.jws", Hit::Web(W::SoapApi)),
    ("jakarta.jws", Hit::Web(W::SoapApi)),
    ("javax.xml.soap", Hit::Web(W::SoapApi)),
    ("jakarta.xml.soap", Hit::Web(W::SoapApi)),
    ("org.apache.cxf", Hit::Web(W::SoapApi)),
    ("org.apache.axis", Hit::Web(W::SoapApi)),
    ("org.apache.axis2", Hit::Web(W::SoapApi)),
    ("org.springframework.ws", Hit::Web(W::SoapApi)),
    ("com.sun.xml.ws", Hit::Web(W::SoapApi)),
    ("system.servicemodel", Hit::Web(W::SoapApi)),
    ("system.web.services", Hit::Web(W::SoapApi)),
    ("soap", Hit::Web(W::SoapApi)),
    ("strong-soap", Hit::Web(W::SoapApi)),
    ("nusoap", Hit::Web(W::SoapApi)),
    // Mail, file transfer, directory.
    ("javax.mail", Hit::Proto(P::Smtp)),
    ("jakarta.mail", Hit::Proto(P::Smtp)),
    ("org.springframework.mail", Hit::Proto(P::Smtp)),
    ("org.apache.commons.mail", Hit::Proto(P::Smtp)),
    ("system.net.mail", Hit::Proto(P::Smtp)),
    ("mailkit", Hit::Proto(P::Smtp)),
    ("mimekit", Hit::Proto(P::Smtp)),
    ("nodemailer", Hit::Proto(P::Smtp)),
    ("phpmailer", Hit::Proto(P::Smtp)),
    ("swift_mailer", Hit::Proto(P::Smtp)),
    ("symfony.component.mailer", Hit::Proto(P::Smtp)),
    ("org.apache.commons.net.ftp", Hit::Proto(P::Ftp)),
    ("fluentftp", Hit::Proto(P::Ftp)),
    ("basic-ftp", Hit::Proto(P::Ftp)),
    ("jsftp", Hit::Proto(P::Ftp)),
    ("com.jcraft.jsch", Hit::Proto(P::Sftp)),
    ("org.apache.sshd.sftp", Hit::Proto(P::Sftp)),
    ("renci.sshnet", Hit::Proto(P::Sftp)),
    ("winscp", Hit::Proto(P::Sftp)),
    ("ssh2-sftp-client", Hit::Proto(P::Sftp)),
    ("ssh2", Hit::Proto(P::Sftp)),
    ("phpseclib.net.sftp", Hit::Proto(P::Sftp)),
    ("phpseclib3.net.sftp", Hit::Proto(P::Sftp)),
    ("javax.naming.ldap", Hit::Proto(P::Ldap)),
    ("javax.naming.directory", Hit::Proto(P::Ldap)),
    ("org.springframework.ldap", Hit::Proto(P::Ldap)),
    ("com.unboundid.ldap", Hit::Proto(P::Ldap)),
    ("system.directoryservices", Hit::Proto(P::Ldap)),
    ("novell.directory.ldap", Hit::Proto(P::Ldap)),
    ("ldapjs", Hit::Proto(P::Ldap)),
    ("ldapts", Hit::Proto(P::Ldap)),
    ("activedirectory", Hit::Proto(P::Ldap)),
    // File paths.
    ("java.nio.file", Hit::FileIo),
    ("java.io.file", Hit::FileIo),
    ("java.io.fileinputstream", Hit::FileIo),
    ("java.io.fileoutputstream", Hit::FileIo),
    ("java.io.filereader", Hit::FileIo),
    ("java.io.filewriter", Hit::FileIo),
    ("java.io.randomaccessfile", Hit::FileIo),
    ("fs-extra", Hit::FileIo),
    ("graceful-fs", Hit::FileIo),
    // Schedules.
    ("org.quartz", Hit::Sched(S::Quartz)),
    ("quartz", Hit::Sched(S::Quartz)),
    (
        "org.springframework.scheduling.annotation",
        Hit::Sched(S::SpringScheduled),
    ),
    ("org.springframework.batch", Hit::Sched(S::SpringBatch)),
    ("hangfire", Hit::Sched(S::Hangfire)),
    ("node-cron", Hit::Sched(S::JsScheduler)),
    ("node-schedule", Hit::Sched(S::JsScheduler)),
    ("agenda", Hit::Sched(S::JsScheduler)),
    // Cloud SDK families.
    ("aws", Hit::Cloud(C::Aws)),
    ("awssdk", Hit::Cloud(C::Aws)),
    ("amazon", Hit::Cloud(C::Aws)),
    ("@aws-sdk", Hit::Cloud(C::Aws)),
    ("@aws-cdk", Hit::Cloud(C::Aws)),
    ("software.amazon", Hit::Cloud(C::Aws)),
    ("com.amazonaws", Hit::Cloud(C::Aws)),
    ("azure", Hit::Cloud(C::Azure)),
    ("@azure", Hit::Cloud(C::Azure)),
    ("microsoft.azure", Hit::Cloud(C::Azure)),
    ("microsoft.windowsazure", Hit::Cloud(C::Azure)),
    ("microsoft.servicebus", Hit::Cloud(C::Azure)),
    ("microsoftazure", Hit::Cloud(C::Azure)),
    ("microsoft/azure", Hit::Cloud(C::Azure)),
    ("com.azure", Hit::Cloud(C::Azure)),
    ("com.microsoft.azure", Hit::Cloud(C::Azure)),
    ("google.cloud", Hit::Cloud(C::Gcp)),
    ("google_cloud", Hit::Cloud(C::Gcp)),
    ("rusoto", Hit::Cloud(C::Aws)),
    ("google/cloud", Hit::Cloud(C::Gcp)),
    ("@google-cloud", Hit::Cloud(C::Gcp)),
    ("com.google.cloud", Hit::Cloud(C::Gcp)),
    ("googleapis", Hit::Cloud(C::Gcp)),
    ("firebase-admin", Hit::Cloud(C::Gcp)),
    ("com.google.firebase", Hit::Cloud(C::Gcp)),
    // Cloudflare Workers and Durable Objects.
    ("cloudflare", Hit::Cloud(C::Cloudflare)),
    ("@cloudflare", Hit::Cloud(C::Cloudflare)),
    ("wrangler", Hit::Cloud(C::Cloudflare)),
    ("partyserver", Hit::Cloud(C::Cloudflare)),
    // External providers.
    ("apify", Hit::Provider(E::Apify)),
    ("@apify", Hit::Provider(E::Apify)),
    ("com.apify", Hit::Provider(E::Apify)),
    ("@ai-sdk/google", Hit::Provider(E::GoogleGemini)),
    ("@google/genai", Hit::Provider(E::GoogleGemini)),
    ("@google/generative-ai", Hit::Provider(E::GoogleGemini)),
    ("@google-cloud/vertexai", Hit::Provider(E::GoogleGemini)),
    ("google.generativeai", Hit::Provider(E::GoogleGemini)),
    ("google.genai", Hit::Provider(E::GoogleGemini)),
    ("com.google.genai", Hit::Provider(E::GoogleGemini)),
    ("com.google.cloud.vertexai", Hit::Provider(E::GoogleGemini)),
    ("browserbase", Hit::Provider(E::Browserbase)),
    ("@browserbasehq/sdk", Hit::Provider(E::Browserbase)),
    ("browserless", Hit::Provider(E::Browserless)),
    ("@browserless", Hit::Provider(E::Browserless)),
    ("scrapingbee", Hit::Provider(E::Scrapingbee)),
    ("scraperapi", Hit::Provider(E::Scraperapi)),
    ("brightdata", Hit::Provider(E::Brightdata)),
    ("@brightdata", Hit::Provider(E::Brightdata)),
    ("zenrows", Hit::Provider(E::Zenrows)),
    // Browser automation tools, kept apart from external providers.
    ("playwright", Hit::Browser(B::Playwright)),
    ("@playwright", Hit::Browser(B::Playwright)),
    ("puppeteer", Hit::Browser(B::Puppeteer)),
    ("pyppeteer", Hit::Browser(B::Puppeteer)),
    ("@puppeteer", Hit::Browser(B::Puppeteer)),
    ("selenium", Hit::Browser(B::Selenium)),
    ("org.openqa.selenium", Hit::Browser(B::Selenium)),
    ("openqa.selenium", Hit::Browser(B::Selenium)),
    ("webdriverio", Hit::Browser(B::Webdriverio)),
    ("@wdio", Hit::Browser(B::Webdriverio)),
    ("cypress", Hit::Browser(B::Cypress)),
    ("nightwatch", Hit::Browser(B::Nightwatch)),
    ("@browserbasehq/stagehand", Hit::Browser(B::Stagehand)),
];

/// JavaScript module names matched whole.
const JS_MODULES: &[(&str, Hit)] = &[
    ("fs", Hit::FileIo),
    ("fs/promises", Hit::FileIo),
    ("sqlite", Hit::Db(D::Sqlite)),
    ("mysql2", Hit::Db(D::Mysql)),
    ("pg-promise", Hit::Db(D::Postgresql)),
    ("cron", Hit::Sched(S::JsScheduler)),
    ("ftp", Hit::Proto(P::Ftp)),
    ("got", Hit::Http(H::OtherJs)),
    ("superagent", Hit::Http(H::OtherJs)),
    ("ky", Hit::Http(H::OtherJs)),
    ("needle", Hit::Http(H::OtherJs)),
    ("request", Hit::Http(H::OtherJs)),
    ("request-promise", Hit::Http(H::OtherJs)),
    ("cf/config", Hit::Cloud(C::Cloudflare)),
];

/// Dart package names matched whole: the packages whose names carry no
/// boundary to a shorter row.
const DART_PACKAGES: &[(&str, Hit)] = &[
    ("sqflite", Hit::Db(D::Sqlite)),
    ("sqflite_common_ffi", Hit::Db(D::Sqlite)),
    ("sqflite_sqlcipher", Hit::Db(D::Sqlite)),
    ("sqlite3_flutter_libs", Hit::Db(D::Sqlite)),
    ("drift", Hit::Db(D::Sqlite)),
    ("floor", Hit::Db(D::Sqlite)),
    ("mongo_dart", Hit::Db(D::Mongodb)),
    ("mysql1", Hit::Db(D::Mysql)),
    ("dart_amqp", Hit::Queue(Q::Rabbitmq)),
    ("http", Hit::Http(H::DartHttp)),
    ("dio", Hit::Http(H::DartHttp)),
    ("chopper", Hit::Http(H::DartHttp)),
    ("mailer", Hit::Proto(P::Smtp)),
    ("enough_mail", Hit::Proto(P::Smtp)),
    ("ftpconnect", Hit::Proto(P::Ftp)),
    ("dartssh2", Hit::Proto(P::Sftp)),
    ("firebase_core", Hit::Cloud(C::Gcp)),
    ("firebase_auth", Hit::Cloud(C::Gcp)),
    ("firebase_database", Hit::Cloud(C::Gcp)),
    ("firebase_storage", Hit::Cloud(C::Gcp)),
    ("firebase_messaging", Hit::Cloud(C::Gcp)),
    ("firebase_analytics", Hit::Cloud(C::Gcp)),
    ("firebase_crashlytics", Hit::Cloud(C::Gcp)),
    ("firebase_remote_config", Hit::Cloud(C::Gcp)),
    ("cloud_firestore", Hit::Cloud(C::Gcp)),
    ("cloud_functions", Hit::Cloud(C::Gcp)),
    ("amplify_flutter", Hit::Cloud(C::Aws)),
    ("amplify_auth_cognito", Hit::Cloud(C::Aws)),
    ("google_generative_ai", Hit::Provider(E::GoogleGemini)),
];

/// Rust crate names matched whole, with `-` read as `_`, plus the standard
/// and async file system modules. Several crates (`redis`, `mongodb`,
/// `postgres`, `mysql_async`, `rdkafka`, `aws_*`, `azure_*`) are rows of
/// [`PREFIXES`] already.
const RUST_CRATES: &[(&str, Hit)] = &[
    ("reqwest", Hit::Http(H::RustHttp)),
    ("reqwest_middleware", Hit::Http(H::RustHttp)),
    ("hyper", Hit::Http(H::RustHttp)),
    ("hyper_util", Hit::Http(H::RustHttp)),
    ("ureq", Hit::Http(H::RustHttp)),
    ("surf", Hit::Http(H::RustHttp)),
    ("isahc", Hit::Http(H::RustHttp)),
    ("attohttpc", Hit::Http(H::RustHttp)),
    ("sqlx", Hit::Db(D::Other)),
    ("diesel", Hit::Db(D::Other)),
    ("diesel_async", Hit::Db(D::Other)),
    ("sea_orm", Hit::Db(D::Other)),
    ("rbatis", Hit::Db(D::Other)),
    ("rusqlite", Hit::Db(D::Sqlite)),
    ("libsqlite3_sys", Hit::Db(D::Sqlite)),
    ("tokio_postgres", Hit::Db(D::Postgresql)),
    ("deadpool_postgres", Hit::Db(D::Postgresql)),
    ("bb8_postgres", Hit::Db(D::Postgresql)),
    ("deadpool_redis", Hit::Db(D::Redis)),
    ("bb8_redis", Hit::Db(D::Redis)),
    ("tiberius", Hit::Db(D::SqlServer)),
    ("scylla", Hit::Db(D::Cassandra)),
    ("aws_sdk_dynamodb", Hit::Db(D::Dynamodb)),
    ("lapin", Hit::Queue(Q::Rabbitmq)),
    ("amiquip", Hit::Queue(Q::Rabbitmq)),
    ("kafka", Hit::Queue(Q::Kafka)),
    ("lettre", Hit::Proto(P::Smtp)),
    ("ldap3", Hit::Proto(P::Ldap)),
    ("suppaftp", Hit::Proto(P::Ftp)),
    ("russh_sftp", Hit::Proto(P::Sftp)),
    ("ssh2", Hit::Proto(P::Sftp)),
    ("std::fs", Hit::FileIo),
    ("tokio::fs", Hit::FileIo),
    ("async_std::fs", Hit::FileIo),
    ("google_generative_ai", Hit::Provider(E::GoogleGemini)),
];

/// Python module names, matched whole or as the start of a dotted name
/// (`urllib.request.urlopen` is `urllib.request`), lowercase. Python imports
/// name modules, not distributions, so these are import names: `psycopg2`,
/// not `psycopg2-binary`.
const PYTHON_MODULES: &[(&str, Hit)] = &[
    ("psycopg", Hit::Db(D::Postgresql)),
    ("psycopg2", Hit::Db(D::Postgresql)),
    ("psycopg_pool", Hit::Db(D::Postgresql)),
    ("asyncpg", Hit::Db(D::Postgresql)),
    ("aiopg", Hit::Db(D::Postgresql)),
    ("pg8000", Hit::Db(D::Postgresql)),
    ("pymysql", Hit::Db(D::Mysql)),
    ("mysqldb", Hit::Db(D::Mysql)),
    ("aiomysql", Hit::Db(D::Mysql)),
    ("pymssql", Hit::Db(D::SqlServer)),
    ("pyodbc", Hit::Db(D::Odbc)),
    ("cx_oracle", Hit::Db(D::Oracle)),
    ("aiosqlite", Hit::Db(D::Sqlite)),
    ("pymongo", Hit::Db(D::Mongodb)),
    ("motor", Hit::Db(D::Mongodb)),
    ("mongoengine", Hit::Db(D::Mongodb)),
    ("beanie", Hit::Db(D::Mongodb)),
    ("aioredis", Hit::Db(D::Redis)),
    ("cassandra", Hit::Db(D::Cassandra)),
    ("pika", Hit::Queue(Q::Rabbitmq)),
    ("aio_pika", Hit::Queue(Q::Rabbitmq)),
    ("kafka", Hit::Queue(Q::Kafka)),
    ("aiokafka", Hit::Queue(Q::Kafka)),
    ("confluent_kafka", Hit::Queue(Q::Kafka)),
    ("azure.servicebus", Hit::Queue(Q::AzureServiceBus)),
    ("requests", Hit::Http(H::PythonHttp)),
    ("httpx", Hit::Http(H::PythonHttp)),
    ("aiohttp", Hit::Http(H::PythonHttp)),
    ("urllib3", Hit::Http(H::PythonHttp)),
    ("urllib.request", Hit::Http(H::PythonHttp)),
    ("http.client", Hit::Http(H::PythonHttp)),
    ("pycurl", Hit::Http(H::PythonHttp)),
    ("zeep", Hit::Web(W::SoapApi)),
    ("suds", Hit::Web(W::SoapApi)),
    ("smtplib", Hit::Proto(P::Smtp)),
    ("aiosmtplib", Hit::Proto(P::Smtp)),
    ("ftplib", Hit::Proto(P::Ftp)),
    ("paramiko", Hit::Proto(P::Sftp)),
    ("pysftp", Hit::Proto(P::Sftp)),
    ("asyncssh", Hit::Proto(P::Sftp)),
    ("ldap3", Hit::Proto(P::Ldap)),
    ("ldap", Hit::Proto(P::Ldap)),
    ("boto3", Hit::Boto),
    ("aioboto3", Hit::Boto),
    ("botocore", Hit::Cloud(C::Aws)),
    ("aiobotocore", Hit::Cloud(C::Aws)),
    ("firebase_admin", Hit::Cloud(C::Gcp)),
    ("shutil", Hit::FileIo),
    ("pathlib", Hit::FileIo),
];

/// Swift module names, matched whole and lowercase: what `import` names.
/// Firebase's modules (`FirebaseFirestore`, `FirebaseAuth`) are matched by
/// their prefix instead.
const SWIFT_MODULES: &[(&str, Hit)] = &[
    ("alamofire", Hit::Http(H::SwiftHttp)),
    ("moya", Hit::Http(H::SwiftHttp)),
    ("sqlite", Hit::Db(D::Sqlite)),
    ("sqlite3", Hit::Db(D::Sqlite)),
    ("grdb", Hit::Db(D::Sqlite)),
    ("fmdb", Hit::Db(D::Sqlite)),
    ("fluentsqlitedriver", Hit::Db(D::Sqlite)),
    ("coredata", Hit::Db(D::Other)),
    ("swiftdata", Hit::Db(D::Other)),
    ("realm", Hit::Db(D::Other)),
    ("realmswift", Hit::Db(D::Other)),
    ("postgresnio", Hit::Db(D::Postgresql)),
    ("postgreskit", Hit::Db(D::Postgresql)),
    ("fluentpostgresdriver", Hit::Db(D::Postgresql)),
    ("mysqlkit", Hit::Db(D::Mysql)),
    ("fluentmysqldriver", Hit::Db(D::Mysql)),
    ("mongokitten", Hit::Db(D::Mongodb)),
    ("mongoswift", Hit::Db(D::Mongodb)),
    ("redis", Hit::Db(D::Redis)),
    ("swiftkafka", Hit::Queue(Q::Kafka)),
    ("awssdkswift", Hit::Cloud(C::Aws)),
    ("awscore", Hit::Cloud(C::Aws)),
    ("awss3", Hit::Cloud(C::Aws)),
    ("awsdynamodb", Hit::Cloud(C::Aws)),
    ("firebasedatabase", Hit::Db(D::Other)),
    ("firebasefirestore", Hit::Db(D::Other)),
    ("googlegenerativeai", Hit::Provider(E::GoogleGemini)),
];

/// A name that a shorter row would match for the wrong reason, and the hits to
/// drop from it.
const NOT: &[(&str, &[Hit])] = &[
    ("@ai-sdk/openai-compatible", &[Hit::OpenaiSdk]),
    ("firebase/php-jwt", &[Hit::Provider(E::Firebase)]),
    ("firebase.jwt", &[Hit::Provider(E::Firebase)]),
];

fn continues(name: &str, row: &str) -> bool {
    name == row
        || name
            .strip_prefix(row)
            .and_then(|rest| rest.chars().next())
            .is_some_and(boundary)
}

fn boundary(c: char) -> bool {
    matches!(c, '.' | '/' | '-' | ':' | '_')
}

/// The hits for a module, package, namespace or composer or npm package name.
/// `\` and a leading `node:` are normalized first.
pub(super) fn name_hits(lang: Lang, name: &str) -> Vec<Hit> {
    let lower = name.trim().replace('\\', ".").to_ascii_lowercase();
    let lower = lower.strip_prefix("node:").unwrap_or(&lower);
    let lower = lower.trim_matches('.');
    let mut hits = Vec::new();
    for (row, hit) in PREFIXES {
        if continues(lower, row) && !hits.contains(hit) {
            hits.push(*hit);
        }
    }
    vendor_hits(lang, lower, &mut hits);
    if lang == Lang::Js {
        for (row, hit) in JS_MODULES {
            if lower == *row && !hits.contains(hit) {
                hits.push(*hit);
            }
        }
    }
    if lang == Lang::Swift {
        let module = lower.split('.').next().unwrap_or("");
        for (row, hit) in SWIFT_MODULES {
            if module == *row && !hits.contains(hit) {
                hits.push(*hit);
            }
        }
        if module.starts_with("firebase") && !hits.contains(&Hit::Cloud(C::Gcp)) {
            hits.push(Hit::Cloud(C::Gcp));
        }
    }
    if lang == Lang::Rust {
        let crate_name = lower.replace('-', "_");
        for (row, hit) in RUST_CRATES {
            if crate_name == *row && !hits.contains(hit) {
                hits.push(*hit);
            }
        }
    }
    if lang == Lang::Python {
        for (row, hit) in PYTHON_MODULES {
            let matched = lower == *row
                || lower
                    .strip_prefix(row)
                    .is_some_and(|rest| rest.starts_with('.'));
            if matched && !hits.contains(hit) {
                hits.push(*hit);
            }
        }
    }
    if lang == Lang::Dart {
        // A `package:` uri names `pkg/path.dart`; the package is the whole row.
        let package = lower.split('/').next().unwrap_or(lower);
        for (row, hit) in DART_PACKAGES {
            if package == *row && !hits.contains(hit) {
                hits.push(*hit);
            }
        }
    }
    hits
}

/// The rows of `vendors`. A Rust crate name is read with `-` as `_`.
fn vendor_hits(lang: Lang, lower: &str, hits: &mut Vec<Hit>) {
    let crate_name = (lang == Lang::Rust).then(|| lower.replace('-', "_"));
    let name = crate_name.as_deref().unwrap_or(lower);
    for (row, hit) in vendors::PACKAGES {
        if continues(name, row) && !hits.contains(hit) {
            hits.push(*hit);
        }
    }
    let head = match lang {
        Lang::Python | Lang::Swift => name.split('.').next(),
        Lang::Dart => name.split('/').next(),
        _ => Some(name),
    };
    for (row_lang, row, hit) in vendors::EXACT {
        if *row_lang == lang && (head == Some(row) || name == *row) && !hits.contains(hit) {
            hits.push(*hit);
        }
    }
    for (row, dropped) in NOT {
        if continues(name, row) {
            hits.retain(|hit| !dropped.contains(hit));
        }
    }
    if hits.contains(&Hit::S3Client) {
        hits.retain(|hit| *hit != Hit::Cloud(C::Aws));
    }
}

/// The hits for a type, annotation or static call object, by exact simple
/// name, case-sensitive, in one language.
pub(super) fn type_hits(lang: Lang, name: &str) -> Option<Hit> {
    let hit = match lang {
        Lang::Java | Lang::Kotlin => match name {
            "RestTemplate" => Hit::Http(H::SpringRestTemplate),
            "WebClient" => Hit::Http(H::SpringWebClient),
            "RestClient" => Hit::Http(H::SpringRestClient),
            "HttpURLConnection" | "HttpsURLConnection" => Hit::Http(H::JavaUrlConnection),
            "JmsTemplate" => Hit::Queue(Q::Jms),
            "KafkaTemplate" => Hit::Queue(Q::Kafka),
            "RabbitTemplate" => Hit::Queue(Q::Rabbitmq),
            "InitialDirContext" | "InitialLdapContext" | "LdapTemplate" => Hit::Proto(P::Ldap),
            "JavaMailSender" | "JavaMailSenderImpl" => Hit::Proto(P::Smtp),
            "DriverManager" | "JdbcTemplate" => Hit::Db(D::OtherJdbc),
            "File" | "FileInputStream" | "FileOutputStream" | "FileReader" | "FileWriter"
            | "RandomAccessFile" | "Files" | "Paths" => Hit::FileIo,
            "Scheduled" => Hit::Sched(S::SpringScheduled),
            _ => return None,
        },
        Lang::Csharp => match name {
            "HttpClient" => Hit::Http(H::DotnetHttpClient),
            "WebClient" => Hit::Http(H::DotnetWebClient),
            "HttpWebRequest" | "WebRequest" => Hit::Http(H::DotnetHttpWebRequest),
            "RestClient" => Hit::Http(H::Restsharp),
            "SmtpClient" => Hit::Proto(P::Smtp),
            "FtpWebRequest" => Hit::Proto(P::Ftp),
            "SqlConnection" | "SqlCommand" | "SqlDataAdapter" => Hit::Db(D::SqlServer),
            "MySqlConnection" => Hit::Db(D::Mysql),
            "NpgsqlConnection" => Hit::Db(D::Postgresql),
            "OracleConnection" => Hit::Db(D::Oracle),
            "SQLiteConnection" | "SqliteConnection" => Hit::Db(D::Sqlite),
            "OleDbConnection" => Hit::Db(D::Oledb),
            "OdbcConnection" => Hit::Db(D::Odbc),
            "MongoClient" => Hit::Db(D::Mongodb),
            "ConnectionMultiplexer" => Hit::Db(D::Redis),
            "MessageQueue" => Hit::Queue(Q::Msmq),
            "ServiceBusClient" => Hit::Queue(Q::AzureServiceBus),
            "DirectoryEntry" | "DirectorySearcher" | "LdapConnection" => Hit::Proto(P::Ldap),
            "SoapHttpClientProtocol" | "ChannelFactory" | "ServiceHost" => Hit::Web(W::SoapApi),
            "File" | "Directory" | "FileInfo" | "DirectoryInfo" | "FileStream" => Hit::FileIo,
            "RecurringJob" | "BackgroundJob" => Hit::Sched(S::Hangfire),
            _ => return None,
        },
        Lang::Js => match name {
            "XMLHttpRequest" => Hit::Http(H::XmlHttpRequest),
            "axios" => Hit::Http(H::Axios),
            "ApifyClient" => Hit::Provider(E::Apify),
            "GoogleGenerativeAI" | "GoogleGenAI" => Hit::Provider(E::GoogleGemini),
            "Stagehand" => Hit::Browser(B::Stagehand),
            "DurableObject"
            | "DurableObjectNamespace"
            | "DurableObjectState"
            | "DurableObjectStorage"
            | "DurableObjectStub"
            | "DurableObjectId" => Hit::Cloud(C::Cloudflare),
            "D1Database" => Hit::Db(D::CloudflareD1),
            "R2Bucket" => Hit::Storage(T::CloudflareR2),
            "KVNamespace" => Hit::Storage(T::CloudflareKv),
            _ => return None,
        },
        Lang::Php => match name {
            "mysqli" => Hit::Db(D::Mysql),
            "SQLite3" => Hit::Db(D::Sqlite),
            "SoapClient" | "SoapServer" => Hit::Web(W::SoapApi),
            "Redis" => Hit::Db(D::Redis),
            "PHPMailer" => Hit::Proto(P::Smtp),
            _ => return None,
        },
        Lang::Dart => match name {
            "HttpClient" | "Dio" => Hit::Http(H::DartHttp),
            _ => return None,
        },
        Lang::Rust => return None,
        Lang::Python => return None,
        Lang::Swift => match name {
            "URLSession" => Hit::Http(H::SwiftHttp),
            "NSPersistentContainer" | "NSManagedObjectContext" => Hit::Db(D::Other),
            "FileManager" => Hit::FileIo,
            _ => return None,
        },
    };
    Some(hit)
}

/// The hit for a call of a global function (JS and PHP) or a constructor call
/// (Dart), by exact lowercase
/// name. A function the file declares itself is the caller's to skip.
pub(super) fn function_hits(lang: Lang, name: &str) -> Option<Hit> {
    let hit = match (lang, name) {
        (Lang::Js, "fetch") => Hit::Http(H::Fetch),
        (Lang::Php, "curl_init" | "curl_multi_init") => Hit::Http(H::Curl),
        (Lang::Php, "mail" | "mb_send_mail") => Hit::Proto(P::Smtp),
        (Lang::Php, "ftp_connect" | "ftp_ssl_connect") => Hit::Proto(P::Ftp),
        (Lang::Php, "ssh2_connect" | "ssh2_sftp") => Hit::Proto(P::Sftp),
        (Lang::Php, "ldap_connect") => Hit::Proto(P::Ldap),
        (Lang::Dart, "File" | "Directory" | "RandomAccessFile") => Hit::FileIo,
        (Lang::Kotlin, "File") => Hit::FileIo,
        (Lang::Python, "open") => Hit::FileIo,
        (Lang::Php, "mysql_connect" | "mysql_pconnect" | "mysqli_connect" | "mysqli_init") => {
            Hit::Db(D::Mysql)
        }
        (Lang::Php, "pg_connect" | "pg_pconnect") => Hit::Db(D::Postgresql),
        (Lang::Php, "sqlsrv_connect" | "mssql_connect") => Hit::Db(D::SqlServer),
        (Lang::Php, "oci_connect" | "oci_pconnect" | "oci_new_connect") => Hit::Db(D::Oracle),
        (Lang::Php, "sqlite_open") => Hit::Db(D::Sqlite),
        (Lang::Php, "odbc_connect" | "odbc_pconnect") => Hit::Db(D::Odbc),
        (
            Lang::Php,
            "fopen" | "file_get_contents" | "file_put_contents" | "file" | "readfile" | "unlink"
            | "mkdir" | "rmdir" | "scandir" | "opendir" | "glob" | "copy" | "rename"
            | "move_uploaded_file" | "fputcsv" | "fgetcsv" | "tempnam" | "touch",
        ) => Hit::FileIo,
        _ => return None,
    };
    Some(hit)
}

/// `object.method(...)` in JS: a file-system call on a conventional `fs`
/// binding.
pub(super) fn member_hit(lang: Lang, object: &str, method: &str) -> Option<Hit> {
    if lang != Lang::Js {
        return None;
    }
    let fs_object = matches!(object, "fs" | "fsp" | "fse" | "promises");
    let fs_method = matches!(
        method,
        "readFile"
            | "readFileSync"
            | "writeFile"
            | "writeFileSync"
            | "appendFile"
            | "appendFileSync"
            | "createReadStream"
            | "createWriteStream"
            | "readdir"
            | "readdirSync"
            | "unlink"
            | "unlinkSync"
            | "mkdir"
            | "mkdirSync"
            | "copyFile"
            | "copyFileSync"
            | "rename"
            | "renameSync"
    );
    (fs_object && fs_method).then_some(Hit::FileIo)
}

/// Bare driver names a PHP config array or a driver-valued key holds
/// (`'driver' => 'mysql'`, `DB_CONNECTION=pgsql`, `QUEUE_CONNECTION=sqs`).
pub(super) fn driver_hit(value: &str) -> Option<Hit> {
    let hit = match value.trim().to_ascii_lowercase().as_str() {
        "mysql" => Hit::Db(D::Mysql),
        "mariadb" => Hit::Db(D::Mariadb),
        "pgsql" | "postgres" | "postgresql" => Hit::Db(D::Postgresql),
        "sqlite" | "sqlite3" => Hit::Db(D::Sqlite),
        "sqlsrv" | "mssql" | "sqlserver" => Hit::Db(D::SqlServer),
        "oracle" | "oci" | "oci8" => Hit::Db(D::Oracle),
        "mongodb" | "mongo" => Hit::Db(D::Mongodb),
        "redis" => Hit::Db(D::Redis),
        "db2" => Hit::Db(D::Db2),
        "h2" => Hit::Db(D::H2),
        "sqs" => Hit::Queue(Q::Sqs),
        "rabbitmq" | "amqp" => Hit::Queue(Q::Rabbitmq),
        "kafka" => Hit::Queue(Q::Kafka),
        "smtp" => Hit::Proto(P::Smtp),
        _ => return None,
    };
    Some(hit)
}

/// JDBC driver classes, exact.
fn driver_class(value: &str) -> Option<D> {
    Some(match value {
        "com.mysql.cj.jdbc.Driver" | "com.mysql.jdbc.Driver" => D::Mysql,
        "org.mariadb.jdbc.Driver" => D::Mariadb,
        "org.postgresql.Driver" => D::Postgresql,
        "oracle.jdbc.OracleDriver" | "oracle.jdbc.driver.OracleDriver" => D::Oracle,
        "com.microsoft.sqlserver.jdbc.SQLServerDriver" | "net.sourceforge.jtds.jdbc.Driver" => {
            D::SqlServer
        }
        "com.ibm.db2.jcc.DB2Driver" => D::Db2,
        "org.h2.Driver" => D::H2,
        "org.sqlite.JDBC" => D::Sqlite,
        "org.hsqldb.jdbcDriver" | "org.hsqldb.jdbc.JDBCDriver" => D::Hsqldb,
        "org.apache.derby.jdbc.EmbeddedDriver" | "org.apache.derby.jdbc.ClientDriver" => D::Derby,
        _ => return None,
    })
}

/// URL schemes, exact, lowercase, without `://`.
fn url_scheme(scheme: &str) -> Option<Hit> {
    Some(match scheme {
        "mongodb" | "mongodb+srv" => Hit::Db(D::Mongodb),
        "redis" | "rediss" => Hit::Db(D::Redis),
        "postgres" | "postgresql" => Hit::Db(D::Postgresql),
        "mysql" => Hit::Db(D::Mysql),
        "mariadb" => Hit::Db(D::Mariadb),
        "sqlserver" | "mssql" => Hit::Db(D::SqlServer),
        "cassandra" => Hit::Db(D::Cassandra),
        "amqp" | "amqps" => Hit::Queue(Q::Amqp),
        "kafka" => Hit::Queue(Q::Kafka),
        "ldap" | "ldaps" => Hit::Proto(P::Ldap),
        "ftp" | "ftps" => Hit::Proto(P::Ftp),
        "sftp" => Hit::Proto(P::Sftp),
        "smtp" | "smtps" => Hit::Proto(P::Smtp),
        "libsql" => Hit::Db(D::Libsql),
        "neo4j" | "neo4j+s" | "bolt" => Hit::Db(D::Neo4j),
        "clickhouse" => Hit::Db(D::Clickhouse),
        "nats" => Hit::Queue(Q::Nats),
        _ => return None,
    })
}

/// True when a code string `scheme://rest` can point at a server: its host has
/// a dot, a port, a user or a runtime part, or is `localhost`. `ftp://x` in a
/// test of a URL parser does not.
pub(super) fn names_a_server(value: &str) -> bool {
    let Some((_, rest)) = value.split_once("://") else {
        return true;
    };
    let authority = rest.split(['/', '?']).next().unwrap_or("");
    authority.contains(['.', ':', '@', '{', '$', '%', '\\', '(']) || authority == "localhost"
}

/// `jdbc:<vendor>:` subprotocols, exact, lowercase.
fn jdbc_vendor(vendor: &str) -> D {
    match vendor {
        "mysql" => D::Mysql,
        "mariadb" => D::Mariadb,
        "postgresql" => D::Postgresql,
        "oracle" => D::Oracle,
        "sqlserver" | "jtds" | "microsoft" => D::SqlServer,
        "db2" => D::Db2,
        "h2" => D::H2,
        "sqlite" => D::Sqlite,
        "hsqldb" => D::Hsqldb,
        "derby" => D::Derby,
        _ => D::OtherJdbc,
    }
}

/// PDO DSN prefixes, exact, before the first `:`.
fn pdo_driver(prefix: &str) -> Option<D> {
    Some(match prefix {
        "mysql" => D::Mysql,
        "pgsql" => D::Postgresql,
        "sqlite" => D::Sqlite,
        "sqlsrv" | "dblib" | "mssql" => D::SqlServer,
        "oci" => D::Oracle,
        "ibm" => D::Db2,
        "odbc" => D::Odbc,
        "firebird" | "cubrid" | "informix" => D::Other,
        _ => return None,
    })
}

/// ADO.NET `providerName` values, exact.
fn provider_name(name: &str) -> Option<D> {
    Some(match name {
        "System.Data.SqlClient" | "Microsoft.Data.SqlClient" => D::SqlServer,
        "MySql.Data.MySqlClient" | "MySqlConnector" => D::Mysql,
        "Npgsql" => D::Postgresql,
        "System.Data.OracleClient"
        | "Oracle.ManagedDataAccess.Client"
        | "Oracle.DataAccess.Client" => D::Oracle,
        "System.Data.SQLite" | "Microsoft.Data.Sqlite" => D::Sqlite,
        "System.Data.OleDb" => D::Oledb,
        "System.Data.Odbc" => D::Odbc,
        "IBM.Data.DB2" => D::Db2,
        _ => return None,
    })
}

/// A `providerName` attribute: its database kind, else `Other`.
pub(super) fn provider_hit(name: &str) -> Hit {
    Hit::Db(provider_name(name.trim()).unwrap_or(D::Other))
}

/// The ADO.NET keys a connection string has to carry (two of them) to be one.
const ADO_KEYS: &[&str] = &[
    "server",
    "data source",
    "database",
    "initial catalog",
    "uid",
    "user id",
    "username",
    "user",
    "pwd",
    "password",
    "integrated security",
    "trusted_connection",
    "provider",
    "host",
    "port",
    "dsn",
    "driver",
];

/// What a string value is, when it is a connection string, a URL of a known
/// scheme or a driver class: kinds only, never any part of the text.
/// Longer values are not read.
pub(super) fn value_hits(value: &str) -> Vec<Hit> {
    let value = value.trim();
    if value.is_empty() || value.len() > 2048 {
        return Vec::new();
    }
    let lower = value.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("jdbc:") {
        let vendor = rest.split(':').next().unwrap_or("");
        // `jdbc:jtds:sqlserver:` and `jdbc:microsoft:sqlserver:` name the vendor second.
        let kind = match vendor {
            "jtds" | "microsoft" => D::SqlServer,
            other => jdbc_vendor(other),
        };
        return vec![Hit::Db(kind)];
    }
    if let Some(kind) = driver_class(value) {
        return vec![Hit::Db(kind)];
    }
    if let Some((scheme, rest)) = lower.split_once("://") {
        if !rest.is_empty() {
            if let Some(hit) = url_scheme(scheme) {
                return vec![hit];
            }
            if matches!(scheme, "http" | "https") && is_sqs_host(rest) {
                return vec![Hit::Queue(Q::Sqs)];
            }
        }
    }
    if let Some((prefix, rest)) = lower.split_once(':') {
        if let Some(kind) = pdo_driver(prefix) {
            let dsn = rest.contains('=') || rest.starts_with('/') || rest == ":memory:";
            if dsn && !value.contains(char::is_whitespace) {
                return vec![Hit::Db(kind)];
            }
        }
    }
    ado_hits(&lower)
}

fn is_sqs_host(rest: &str) -> bool {
    let host = rest.split(['/', ':']).next().unwrap_or("");
    host.starts_with("sqs.") && host.ends_with(".amazonaws.com")
}

fn ado_hits(lower: &str) -> Vec<Hit> {
    if !lower.contains('=') || !lower.contains(';') {
        return Vec::new();
    }
    let keys: Vec<&str> = lower
        .split(';')
        .filter_map(|pair| pair.split_once('='))
        .map(|(key, _)| key.trim())
        .collect();
    let known = keys.iter().filter(|key| ADO_KEYS.contains(key)).count();
    if known < 2 {
        return Vec::new();
    }
    let has = |key: &str| keys.contains(&key);
    let provider = lower
        .split(';')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| key.trim() == "provider")
        .map_or("", |(_, value)| value.trim());
    let oledb = ["microsoft.ace.oledb", "microsoft.jet.oledb", "sqloledb"]
        .iter()
        .any(|p| provider.starts_with(p));
    let kind = if oledb {
        D::Oledb
    } else if has("initial catalog")
        || has("integrated security")
        || has("trusted_connection")
        || (has("server") && has("user id"))
    {
        D::SqlServer
    } else if has("host") && (has("username") || has("database")) {
        D::Postgresql
    } else if has("server") && (has("uid") || has("pwd") || has("user")) {
        D::Mysql
    } else if has("data source") && has("user id") {
        D::Oracle
    } else if has("dsn") || has("driver") {
        D::Odbc
    } else {
        D::Other
    };
    vec![Hit::Db(kind)]
}

/// How a configuration key's value is read, besides [`value_hits`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reads {
    /// Only [`value_hits`].
    Value,
    /// A bare driver name too ([`driver_hit`]).
    Driver,
    /// A TCP broker URL identifies ActiveMQ when the key names it.
    Activemq,
}

/// Configuration keys, normalized (lowercase, no `.`, `-`, `_` or `:`).
const CONFIG_KEYS: &[(&str, ConfigKey, Reads)] = &[
    ("springdatasourceurl", ConfigKey::DatabaseUrl, Reads::Value),
    (
        "spring.datasource.jdbc-url",
        ConfigKey::DatabaseUrl,
        Reads::Value,
    ),
    ("datasourceurl", ConfigKey::DatabaseUrl, Reads::Value),
    ("jdbcurl", ConfigKey::DatabaseUrl, Reads::Value),
    (
        "hibernateconnectionurl",
        ConfigKey::DatabaseUrl,
        Reads::Value,
    ),
    (
        "javaxpersistencejdbcurl",
        ConfigKey::DatabaseUrl,
        Reads::Value,
    ),
    (
        "jakartapersistencejdbcurl",
        ConfigKey::DatabaseUrl,
        Reads::Value,
    ),
    ("databaseurl", ConfigKey::DatabaseUrl, Reads::Value),
    ("dburl", ConfigKey::DatabaseUrl, Reads::Value),
    (
        "springdatasourcedriverclassname",
        ConfigKey::DatabaseDriver,
        Reads::Value,
    ),
    ("driverclassname", ConfigKey::DatabaseDriver, Reads::Value),
    ("jdbcdriver", ConfigKey::DatabaseDriver, Reads::Value),
    (
        "hibernateconnectiondriverclass",
        ConfigKey::DatabaseDriver,
        Reads::Value,
    ),
    (
        "javaxpersistencejdbcdriver",
        ConfigKey::DatabaseDriver,
        Reads::Value,
    ),
    (
        "jakartapersistencejdbcdriver",
        ConfigKey::DatabaseDriver,
        Reads::Value,
    ),
    ("dbconnection", ConfigKey::DatabaseDriver, Reads::Driver),
    ("dbdriver", ConfigKey::DatabaseDriver, Reads::Driver),
    (
        "springdatasourceusername",
        ConfigKey::DatabaseUsername,
        Reads::Value,
    ),
    (
        "hibernateconnectionusername",
        ConfigKey::DatabaseUsername,
        Reads::Value,
    ),
    (
        "javaxpersistencejdbcuser",
        ConfigKey::DatabaseUsername,
        Reads::Value,
    ),
    ("dbusername", ConfigKey::DatabaseUsername, Reads::Value),
    ("dbuser", ConfigKey::DatabaseUsername, Reads::Value),
    (
        "springdatasourcepassword",
        ConfigKey::DatabasePassword,
        Reads::Value,
    ),
    (
        "hibernateconnectionpassword",
        ConfigKey::DatabasePassword,
        Reads::Value,
    ),
    (
        "javaxpersistencejdbcpassword",
        ConfigKey::DatabasePassword,
        Reads::Value,
    ),
    ("dbpassword", ConfigKey::DatabasePassword, Reads::Value),
    (
        "hibernatedialect",
        ConfigKey::HibernateDialect,
        Reads::Value,
    ),
    (
        "springjpadatabaseplatform",
        ConfigKey::HibernateDialect,
        Reads::Value,
    ),
    (
        "springjpahibernateddlauto",
        ConfigKey::JpaDdlAuto,
        Reads::Value,
    ),
    ("hibernatehbm2ddlauto", ConfigKey::JpaDdlAuto, Reads::Value),
    (
        "springactivemqbrokerurl",
        ConfigKey::BrokerUrl,
        Reads::Activemq,
    ),
    ("brokerurl", ConfigKey::BrokerUrl, Reads::Value),
    (
        "springkafkabootstrapservers",
        ConfigKey::KafkaBootstrapServers,
        Reads::Value,
    ),
    (
        "kafkabootstrapservers",
        ConfigKey::KafkaBootstrapServers,
        Reads::Value,
    ),
    (
        "bootstrapservers",
        ConfigKey::KafkaBootstrapServers,
        Reads::Value,
    ),
    ("springrabbitmqhost", ConfigKey::RabbitmqHost, Reads::Value),
    ("rabbitmqhost", ConfigKey::RabbitmqHost, Reads::Value),
    ("springdataredishost", ConfigKey::RedisHost, Reads::Value),
    ("springredishost", ConfigKey::RedisHost, Reads::Value),
    ("redishost", ConfigKey::RedisHost, Reads::Value),
    ("springdatamongodburi", ConfigKey::MongoUri, Reads::Value),
    ("mongouri", ConfigKey::MongoUri, Reads::Value),
    ("springmailhost", ConfigKey::MailHost, Reads::Value),
    ("mailhost", ConfigKey::MailHost, Reads::Value),
    ("smtphost", ConfigKey::MailHost, Reads::Value),
    ("mailsmtphost", ConfigKey::MailHost, Reads::Value),
    ("springmailport", ConfigKey::MailPort, Reads::Value),
    ("mailport", ConfigKey::MailPort, Reads::Value),
    ("smtpport", ConfigKey::MailPort, Reads::Value),
    ("springldapurls", ConfigKey::LdapUrl, Reads::Value),
    ("ldapurl", ConfigKey::LdapUrl, Reads::Value),
    ("serverport", ConfigKey::ServerPort, Reads::Value),
    (
        "serverservletcontextpath",
        ConfigKey::ContextPath,
        Reads::Value,
    ),
    (
        "springprofilesactive",
        ConfigKey::ActiveProfiles,
        Reads::Value,
    ),
    ("cron", ConfigKey::CronExpression, Reads::Value),
    ("cronexpression", ConfigKey::CronExpression, Reads::Value),
    (
        "orgquartzjobstoreclass",
        ConfigKey::QuartzJobStore,
        Reads::Value,
    ),
    ("awsregion", ConfigKey::AwsRegion, Reads::Value),
    ("cloudawsregionstatic", ConfigKey::AwsRegion, Reads::Value),
    ("queueconnection", ConfigKey::QueueConnection, Reads::Driver),
    ("queuedriver", ConfigKey::QueueConnection, Reads::Driver),
    ("cachedriver", ConfigKey::CacheDriver, Reads::Driver),
    ("mailmailer", ConfigKey::MailMailer, Reads::Driver),
];

/// Strips case and the separators `.`, `-`, `_`, `:`.
fn normalize_key(key: &str) -> String {
    key.chars()
        .filter(|c| !matches!(c, '.' | '-' | '_' | ':' | ' '))
        .flat_map(char::to_lowercase)
        .collect()
}

/// A configuration key from the fixed allowlist, and how to read its value.
pub(super) fn config_key(key: &str) -> Option<(ConfigKey, Reads)> {
    if key.len() > 200 {
        return None;
    }
    let normalized = normalize_key(key);
    CONFIG_KEYS
        .iter()
        .find(|(row, _, _)| normalize_key(row) == normalized)
        .map(|(_, key, reads)| (*key, *reads))
}

/// True for the keys of a `ConnectionStrings` section, where every value is a
/// connection string whatever its name.
pub(super) fn is_connection_strings_section(key: &str) -> bool {
    normalize_key(key) == "connectionstrings"
}

#[cfg(test)]
mod tests {
    use super::{config_key, name_hits, value_hits, Hit, Lang};
    use crate::report::{
        CloudKind as C, ConfigKey, DatabaseKind as D, HttpClientKind as H, ProtocolKind as P,
        QueueKind as Q,
    };

    #[test]
    fn a_prefix_needs_a_boundary() {
        assert_eq!(name_hits(Lang::Java, "org.h2.Driver"), vec![Hit::Db(D::H2)]);
        assert!(name_hits(Lang::Java, "org.h2o.Thing").is_empty());
        assert!(name_hits(Lang::Js, "pgx").is_empty());
        assert_eq!(
            name_hits(Lang::Js, "pg-promise"),
            vec![Hit::Db(D::Postgresql)]
        );
        assert!(name_hits(Lang::Js, "got-it").is_empty());
        assert_eq!(name_hits(Lang::Js, "got"), vec![Hit::Http(H::OtherJs)]);
    }

    /// The schema description of `http_clients` names the libraries that map
    /// to `other_js`. It must list exactly the rows of the table.
    #[test]
    fn the_other_js_description_lists_the_table_rows() {
        let schema = crate::schema::report_schema();
        let description = schema["$defs"]["Touchpoints"]["properties"]["http_clients"]
            ["description"]
            .as_str()
            .expect("http_clients has a description")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let (_, after) = description
            .split_once("has no key of its own:")
            .expect("the description introduces the other_js list");
        let (list, _) = after
            .split_once(". Evidence")
            .expect("the list ends the sentence");
        let mut described: Vec<&str> = list.split('`').skip(1).step_by(2).collect();
        described.sort_unstable();
        let mut table: Vec<&str> = super::JS_MODULES
            .iter()
            .filter(|(_, hit)| *hit == Hit::Http(H::OtherJs))
            .map(|(name, _)| *name)
            .collect();
        table.sort_unstable();
        assert_eq!(described, table);
    }

    #[test]
    fn one_name_can_be_a_queue_and_a_cloud_family() {
        let hits = name_hits(
            Lang::Java,
            "com.azure.messaging.servicebus.ServiceBusClient",
        );
        assert!(hits.contains(&Hit::Queue(Q::AzureServiceBus)));
        assert!(hits.contains(&Hit::Cloud(C::Azure)));
        let php = name_hits(Lang::Php, "Aws\\Sqs\\SqsClient");
        assert!(php.contains(&Hit::Queue(Q::Sqs)) && php.contains(&Hit::Cloud(C::Aws)));
    }

    #[test]
    fn connection_strings_reduce_to_a_kind() {
        for (value, kind) in [
            ("jdbc:mysql://db.corp.internal:3306/billing", D::Mysql),
            ("jdbc:postgresql://h/x?user=a&password=b", D::Postgresql),
            ("jdbc:oracle:thin:@//h:1521/svc", D::Oracle),
            ("jdbc:sqlserver://h;databaseName=x", D::SqlServer),
            ("jdbc:jtds:sqlserver://h/x", D::SqlServer),
            ("jdbc:db2://h:50000/x", D::Db2),
            ("jdbc:h2:mem:testdb", D::H2),
            ("jdbc:sqlite:/tmp/x.db", D::Sqlite),
            ("jdbc:somethingnew://h", D::OtherJdbc),
            ("mongodb://u:p@h:27017/x", D::Mongodb),
            ("mongodb+srv://u:p@h/x", D::Mongodb),
            ("redis://:p@h:6379/0", D::Redis),
            ("postgres://u:p@h/x", D::Postgresql),
            ("mysql:host=h;dbname=x", D::Mysql),
            ("pgsql:host=h;port=5432;dbname=x", D::Postgresql),
            ("sqlite:/var/data/app.db", D::Sqlite),
            ("sqlsrv:Server=h;Database=x", D::SqlServer),
            (
                "Server=h;Database=x;User Id=a;Password=b;Trusted_Connection=False;",
                D::SqlServer,
            ),
            (
                "Data Source=h;Initial Catalog=x;Integrated Security=True",
                D::SqlServer,
            ),
            ("Host=h;Database=x;Username=a;Password=b", D::Postgresql),
            ("Server=h;Database=x;Uid=a;Pwd=b;", D::Mysql),
            ("Server=h;Database=x;User Id=u;Password=p;", D::SqlServer),
            ("Data Source=h/svc;User Id=a;Password=b", D::Oracle),
            ("com.mysql.cj.jdbc.Driver", D::Mysql),
        ] {
            assert_eq!(value_hits(value), vec![Hit::Db(kind)], "{value}");
        }
    }

    #[test]
    fn prose_and_plain_urls_are_not_connection_strings() {
        for value in [
            "mysql is a database",
            "sqlite: not a dsn at all",
            "https://example.com/x",
            "key=value;other=thing",
            "Server=only",
            "pgsql:",
            "",
        ] {
            assert!(value_hits(value).is_empty(), "{value}");
        }
    }

    #[test]
    fn url_schemes_pick_queues_and_protocols() {
        assert_eq!(value_hits("amqp://u:p@h/vh"), vec![Hit::Queue(Q::Amqp)]);
        assert_eq!(value_hits("ldaps://h:636"), vec![Hit::Proto(P::Ldap)]);
        assert_eq!(value_hits("sftp://u@h/x"), vec![Hit::Proto(P::Sftp)]);
        assert_eq!(
            value_hits("https://sqs.eu-west-1.amazonaws.com/123/q"),
            vec![Hit::Queue(Q::Sqs)]
        );
    }

    #[test]
    fn config_keys_ignore_case_and_separators() {
        let a = config_key("spring.datasource.url");
        assert_eq!(a, config_key("SPRING_DATASOURCE_URL"));
        assert_eq!(a, config_key("Spring:DataSource:Url"));
        assert_eq!(a.map(|(k, _)| k), Some(ConfigKey::DatabaseUrl));
        assert!(config_key("my.internal.billing.key").is_none());
        assert!(config_key("spring.datasource.urlx").is_none());
    }
}
