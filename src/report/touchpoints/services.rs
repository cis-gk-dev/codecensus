//! Kinds and counts of what the code connects to beyond databases and queues:
//! external providers and their categories, object storage, Cloudflare
//! bindings, crawling tools, device capabilities, the HTTP surface, external
//! hosts, environment variables and dependencies no table names.
//!
//! Closed enums and counts. A host name is written in `plain` privacy only.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

use crate::privacy::Ident;
use crate::report::ecosystems::Tally;

/// An external API or application-service provider. Recognized from a package
/// an import names, a package a manifest declares, a created client type, or
/// an `http`, `https`, `ws` or `wss` URL whose host is the provider's API host
/// or a subdomain of it, in a string literal or a configuration value of a
/// file; or a token variable of the provider (`GITHUB_TOKEN`), in the product or
/// in the same part of the repository, together with a host of its domain
/// (`https://github.com/...`); or its command line tool (`gh pr
/// create`) in code that starts a program, a script or a Dockerfile, but not in
/// CI. A vendor name in prose, a comment or a string
/// that is not such a URL is not evidence. Browser automation libraries are
/// tools and are counted under `browser_automation`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    Apify,
    GoogleGemini,
    Browserbase,
    Browserless,
    Scrapingbee,
    Scraperapi,
    Brightdata,
    Zenrows,
    Openai,
    /// The OpenAI API spoken to another endpoint: an `openai-compatible`
    /// package, or an OpenAI client whose every creation in the scan sets a
    /// base URL on another host.
    OpenaiCompatible,
    AzureOpenai,
    AmazonBedrock,
    Anthropic,
    Xai,
    Mistral,
    Cohere,
    Groq,
    Openrouter,
    Deepseek,
    Perplexity,
    TogetherAi,
    FireworksAi,
    HuggingFace,
    Replicate,
    Elevenlabs,
    Deepgram,
    Assemblyai,
    Amivoice,
    /// The `ai` binding of a Wrangler file.
    CloudflareWorkersAi,
    Qdrant,
    Pinecone,
    Weaviate,
    Chroma,
    Milvus,
    /// A `vectorize` binding of a Wrangler file.
    CloudflareVectorize,
    Discord,
    Slack,
    Telegram,
    Line,
    MicrosoftTeams,
    Whatsapp,
    Posthog,
    Segment,
    Mixpanel,
    Amplitude,
    GoogleAnalytics,
    Hotjar,
    Fullstory,
    Logrocket,
    MicrosoftClarity,
    Plausible,
    Sentry,
    Bugsnag,
    Rollbar,
    Crashlytics,
    Datadog,
    NewRelic,
    Stripe,
    Paypal,
    Square,
    Payjp,
    Adyen,
    Braintree,
    Paddle,
    Revenuecat,
    Sendgrid,
    Resend,
    Postmark,
    Mailgun,
    Mailchimp,
    AmazonSes,
    Twilio,
    Vonage,
    Auth0,
    Clerk,
    Okta,
    Workos,
    FirebaseAuth,
    AmazonCognito,
    CloudflareAccess,
    /// Microsoft Entra ID, once Azure AD: MSAL packages or its sign-in host.
    MicrosoftEntra,
    GoogleSignIn,
    Supabase,
    Firebase,
    Convex,
    GoogleSheets,
    GoogleDrive,
    GoogleCalendar,
    MicrosoftGraph,
    Notion,
    Airtable,
    Github,
    Gitlab,
    Linear,
    Atlassian,
    Hubspot,
    Salesforce,
    Zendesk,
    Shopify,
    Kintone,
    CalCom,
    GoogleMaps,
    Mapbox,
    Algolia,
    Oxylabs,
    Smartproxy,
    Webshare,
    Firecrawl,
}

/// What a provider is used for. Each provider has exactly one category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProviderCategory {
    /// Language models, speech and model hosting.
    Ai,
    VectorStore,
    /// Chat platforms the code is a client or bot of.
    Chat,
    /// Product analytics and session replay.
    Analytics,
    /// Error reporting and hosted monitoring.
    Monitoring,
    Payments,
    /// Transactional mail, SMS and voice.
    Messaging,
    /// Hosted sign-in and identity.
    Authentication,
    /// A hosted backend with its own data and sign-in: Supabase, Firebase,
    /// Convex.
    BackendPlatform,
    /// Business data and SaaS APIs: spreadsheets, trackers, CRM, source hosts.
    BusinessData,
    Maps,
    Search,
    /// Hosted scraping, hosted browsers and proxies for crawling.
    WebScraping,
}

impl ProviderCategory {
    /// Every category, so a report shows a zero for one with no provider.
    pub const ALL: [ProviderCategory; 13] = [
        Self::Ai,
        Self::VectorStore,
        Self::Chat,
        Self::Analytics,
        Self::Monitoring,
        Self::Payments,
        Self::Messaging,
        Self::Authentication,
        Self::BackendPlatform,
        Self::BusinessData,
        Self::Maps,
        Self::Search,
        Self::WebScraping,
    ];
}

impl ProviderKind {
    pub fn category(self) -> ProviderCategory {
        use ProviderCategory as Category;
        match self {
            Self::GoogleGemini
            | Self::Openai
            | Self::OpenaiCompatible
            | Self::AzureOpenai
            | Self::AmazonBedrock
            | Self::Anthropic
            | Self::Xai
            | Self::Mistral
            | Self::Cohere
            | Self::Groq
            | Self::Openrouter
            | Self::Deepseek
            | Self::Perplexity
            | Self::TogetherAi
            | Self::FireworksAi
            | Self::HuggingFace
            | Self::Replicate
            | Self::Elevenlabs
            | Self::Deepgram
            | Self::Assemblyai
            | Self::Amivoice
            | Self::CloudflareWorkersAi => Category::Ai,
            Self::Qdrant
            | Self::Pinecone
            | Self::Weaviate
            | Self::Chroma
            | Self::Milvus
            | Self::CloudflareVectorize => Category::VectorStore,
            Self::Discord
            | Self::Slack
            | Self::Telegram
            | Self::Line
            | Self::MicrosoftTeams
            | Self::Whatsapp => Category::Chat,
            Self::Posthog
            | Self::Segment
            | Self::Mixpanel
            | Self::Amplitude
            | Self::GoogleAnalytics
            | Self::Hotjar
            | Self::Fullstory
            | Self::Logrocket
            | Self::MicrosoftClarity
            | Self::Plausible => Category::Analytics,
            Self::Sentry
            | Self::Bugsnag
            | Self::Rollbar
            | Self::Crashlytics
            | Self::Datadog
            | Self::NewRelic => Category::Monitoring,
            Self::Stripe
            | Self::Paypal
            | Self::Square
            | Self::Payjp
            | Self::Adyen
            | Self::Braintree
            | Self::Paddle
            | Self::Revenuecat => Category::Payments,
            Self::Sendgrid
            | Self::Resend
            | Self::Postmark
            | Self::Mailgun
            | Self::Mailchimp
            | Self::AmazonSes
            | Self::Twilio
            | Self::Vonage => Category::Messaging,
            Self::Auth0
            | Self::Clerk
            | Self::Okta
            | Self::Workos
            | Self::FirebaseAuth
            | Self::AmazonCognito
            | Self::CloudflareAccess
            | Self::MicrosoftEntra
            | Self::GoogleSignIn => Category::Authentication,
            Self::Supabase | Self::Firebase | Self::Convex => Category::BackendPlatform,
            Self::GoogleSheets
            | Self::GoogleDrive
            | Self::GoogleCalendar
            | Self::MicrosoftGraph
            | Self::Notion
            | Self::Airtable
            | Self::Github
            | Self::Gitlab
            | Self::Linear
            | Self::Atlassian
            | Self::Hubspot
            | Self::Salesforce
            | Self::Zendesk
            | Self::Shopify
            | Self::Kintone
            | Self::CalCom => Category::BusinessData,
            Self::GoogleMaps | Self::Mapbox => Category::Maps,
            Self::Algolia => Category::Search,
            Self::Apify
            | Self::Browserbase
            | Self::Browserless
            | Self::Scrapingbee
            | Self::Scraperapi
            | Self::Brightdata
            | Self::Zenrows
            | Self::Oxylabs
            | Self::Smartproxy
            | Self::Webshare
            | Self::Firecrawl => Category::WebScraping,
        }
    }
}

/// An object, file or key-value store. Recognized from client packages in
/// imports and manifests, Cloudflare binding types, bucket host names in URL
/// literals, and the `r2_buckets` and `kv_namespaces` of a Wrangler file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StorageKind {
    /// Amazon S3: an S3 client with no custom endpoint.
    AmazonS3,
    /// The S3 API at another vendor: every S3 client the scan creates sets a
    /// custom endpoint, and the endpoint is not a known vendor.
    S3Compatible,
    CloudflareR2,
    CloudflareKv,
    GoogleCloudStorage,
    AzureBlob,
    Minio,
    VercelBlob,
    FirebaseStorage,
}

/// A resource a Wrangler file (`wrangler.toml`, `.json`, `.jsonc`) binds to a
/// Worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CloudflareBindingKind {
    /// `d1_databases`.
    D1Database,
    /// `kv_namespaces`.
    KvNamespace,
    /// `r2_buckets`.
    R2Bucket,
    /// `queues.producers`.
    QueueProducer,
    /// `queues.consumers`.
    QueueConsumer,
    /// `durable_objects.bindings`.
    DurableObject,
    /// Classes under `new_sqlite_classes` in `migrations`: Durable Objects with
    /// their own SQLite database.
    DurableObjectSqliteClass,
    /// `services`: calls to another Worker.
    Service,
    /// `ai`: Workers AI.
    WorkersAi,
    /// `vectorize`.
    Vectorize,
    /// `hyperdrive`: a pooled PostgreSQL or MySQL database outside Cloudflare.
    Hyperdrive,
    /// `ratelimits`, or `unsafe.bindings` of type `ratelimit`.
    RateLimit,
    /// `browser`: hosted browser rendering.
    BrowserRendering,
    /// `send_email`.
    SendEmail,
    /// `workflows`.
    Workflow,
    /// `analytics_engine_datasets`.
    AnalyticsEngine,
    /// `images`.
    Images,
}

/// A crawling framework or a crawler's proxy setup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WebScrapingKind {
    Crawlee,
    Scrapy,
    /// A browser built to avoid bot detection: Camoufox, `puppeteer-extra`
    /// stealth, `undetected-chromedriver`, `patchright`, `rebrowser`.
    AntiDetectBrowser,
    /// An HTTP client that copies a browser's TLS fingerprint: `curl_cffi`,
    /// `tls-client`, `got-scraping`, `impit`.
    BrowserImpersonationClient,
    /// A proxy set for a crawler or a browser: `createProxyConfiguration`,
    /// `new ProxyConfiguration`, or a `proxyConfiguration` option.
    ProxyConfiguration,
}

/// A device capability or permission, recognized from `Info.plist` usage keys
/// and background modes, entitlements, `AndroidManifest.xml` permissions, and
/// packages that exist to use it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DeviceCapability {
    Bluetooth,
    Camera,
    Microphone,
    Location,
    Health,
    /// Push and local notifications.
    Notifications,
    /// Placing, answering or reading phone calls.
    PhoneCalls,
    Contacts,
    Calendar,
    PhotoLibrary,
    Motion,
    Nfc,
    Biometrics,
    /// Recording or streaming the screen: `getDisplayMedia`, Electron's
    /// `desktopCapturer`, ScreenCaptureKit, the macOS screen recording
    /// permission, or Android's `MediaProjection`.
    ScreenCapture,
}

/// Session replay: what a visitor does on a page or screen, recorded for the
/// owner to watch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SessionReplay {
    /// Files outside tests that turn it on in an analytics or error reporting
    /// library: a recording option of PostHog, Sentry, Datadog or Mixpanel that
    /// is not off or 0, `sessionReplay = true` in a mobile application, or the
    /// start of LogRocket, FullStory, Clarity or rrweb. A recording that only the
    /// provider's web page turns on is not seen.
    pub files: u64,
    /// Settings in those files that show what people type in the recording:
    /// `maskAllInputs: false` and its like, `inputSanitizer: false`, or
    /// `defaultPrivacyLevel: "allow"`.
    pub input_masking_off: u64,
}

/// The framework or file convention a route was declared with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RouteFramework {
    Express,
    Fastify,
    Hono,
    Koa,
    Nestjs,
    /// Nuxt and Nitro: a file under `server/api` or `server/routes` that
    /// defines an event handler.
    Nuxt,
    Nextjs,
    Sveltekit,
    Astro,
    Flask,
    Fastapi,
    Django,
    Spring,
    JaxRs,
    AspNet,
    Laravel,
    Symfony,
    Rails,
    Axum,
    /// A path the code compares by hand (`url.pathname === '/x'`), as a Worker
    /// or a bare HTTP server does. One per distinct path in a file. Astro
    /// frontmatter counts; a comparison in markup or in the script of a page
    /// picks what to show and does not, and one in a middleware that passes
    /// requests on is under
    /// `middleware_paths`.
    PathComparison,
}

/// How the code checks who is calling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AuthKind {
    /// A sign-in framework: Passport, Auth.js, Better Auth, Lucia, Spring
    /// Security, ASP.NET Core authentication, `django.contrib.auth`,
    /// Flask-Login, Laravel Sanctum or Passport.
    Framework,
    /// A JSON Web Token library.
    JwtLibrary,
    /// A session library: `express-session`, `iron-session`, `cookie-session`.
    SessionLibrary,
    /// An OAuth or OpenID Connect client library.
    OauthLibrary,
    /// A password hashing library: bcrypt, argon2, scrypt wrappers.
    PasswordHashing,
    /// A WebAuthn library.
    PasskeyLibrary,
    /// A hosted identity provider's package or host. The provider is under
    /// `providers`.
    HostedIdentityProvider,
    /// A guard on a route: a bearer, basic or JWT middleware, an
    /// authentication file in a `middleware` directory, `[Authorize]`,
    /// `@PreAuthorize`, `@login_required`.
    RouteGuard,
    /// Server code that reads the `Authorization` header. The script of an
    /// HTML, Vue, Svelte or Astro page is not server code; Astro frontmatter
    /// is.
    AuthorizationHeader,
}

/// What the first-party code that is not test code serves over HTTP. Counts
/// only: no path, name or handler is kept.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct HttpSurface {
    /// Route handlers by framework convention. A router call with a literal
    /// path (`app.get('/x', ...)`, `Route::get('/x', ...)`, `path('x', ...)`), a
    /// decorator or annotation on a handler (`@app.get`, `@GetMapping`,
    /// `[HttpGet]`), and an exported verb or handler in a file route each count
    /// one. A call counts only in a file that imports the framework, so a
    /// router passed to a file with no such import is missed. Class-level
    /// prefixes (`@RequestMapping` on a class) and conventional ASP.NET MVC
    /// actions with no attribute are not counted. Empty when none is found.
    pub routes: BTreeMap<RouteFramework, u64>,
    /// Page files by file convention: Astro and SvelteKit pages, Nuxt `pages`
    /// and Next.js `page.*` and `pages` files. These render HTML and are not in
    /// `routes`.
    pub pages: BTreeMap<RouteFramework, u64>,
    /// Routes whose path or file path has a word `webhook` or `webhooks`. A
    /// webhook under another name is not counted.
    pub webhook_handlers: u64,
    /// Files that serve a request, name no webhook in a path and check a webhook
    /// signature themselves, by the rule of `webhook_signature_checks`: webhook
    /// receivers under another name. None of them is in `webhook_handlers`, so
    /// the two add up.
    pub webhook_handlers_by_signature: u64,
    /// Uses of a webhook signature: a known signature header name passed to a
    /// call or used as an index (`stripe-signature`, `x-hub-signature-256`,
    /// `x-line-signature`, `x-slack-signature`, `svix-signature`, ...), and
    /// calls of a vendor's verify function (`constructEvent`,
    /// `validateSignature`).
    pub webhook_signature_checks: u64,
    /// Distinct paths that each middleware file compares by hand (`middleware.*`,
    /// `hooks.server.*`, `proxy.*` at the top of the source, and files in a
    /// `middleware` directory): rules in front of the routes, such as who may
    /// enter. They are not handlers and are not in `routes`. A file with such a
    /// name that answers requests and shows no sign of passing them on (a call of
    /// `next`, `nextUrl`, an export called `middleware`, `proxy`, `handle`,
    /// `onRequest` or `config`) is a router: its paths are `path_comparison` routes.
    pub middleware_paths: u64,
    /// Evidence of authentication, by kind, from imports, manifest packages,
    /// guards and header reads. It shows that a mechanism is in use, not that
    /// every route is behind it. A hand-written check can be missed. Empty when
    /// none is found.
    pub authentication: BTreeMap<AuthKind, Tally>,
}

/// The part of a repository that a provider was seen in. The first that fits:
/// `test` is test code, fixtures and mocks; `documentation` is prose, content
/// data and anything below a `docs`, `doc` or `documentation` directory;
/// `tooling` is scripts, tools and build configuration (role `tooling` of
/// `inventory`); `product` is the rest. A manifest and a Dockerfile are
/// `product` wherever `inventory` puts them, unless a `scripts` or `tools`
/// directory holds them, because what they name ships.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceRole {
    Product,
    Test,
    Tooling,
    Documentation,
}

/// Distinct external hosts named in `http`, `https`, `ws` and `wss` URLs that
/// start a string literal or a configuration value, in first-party files that
/// are not test code.
///
/// Configuration is `.properties`, `.env` files, `appsettings*.json`,
/// `appSettings` in XML, `vars` in Wrangler files at any depth, and YAML and
/// JSON that is a compose file, sits in a configuration directory or has a
/// configuration name. JSON counts as well when code that is not a test names
/// the file in a string, such as an import. Also read: URLs in a Dockerfile, and
/// in the markup of pages and templates outside documentation what a page
/// loads or posts to (`script`, `iframe`, `form`, `img`, media and
/// `link rel="stylesheet"` and the like).
/// Not counted: `localhost`, names with no dot, loopback, private and
/// link-local addresses, reserved names (`example.com`, `.test`, `.internal`,
/// `.local`, ...), XML namespaces, schema and license sites, package
/// registries, URLs in comments, links (`href`) in markup and JSX, a string that
/// goes on in words after the URL, and a host built at run time with no literal
/// domain. A leading `www.` is dropped.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct ExternalHosts {
    /// Hosts that a table maps to a provider, cloud, store or queue kind, and
    /// other hosts of a domain whose provider is in `providers_by_role`.
    pub recognized: u64,
    /// Hosts no table maps: systems the report cannot name. Some can be plain
    /// links the code prints.
    pub unrecognized: u64,
    /// Of `unrecognized`, hosts seen in no place but JSON files. They can be
    /// data, such as the addresses of pictures, and not systems.
    pub only_in_json: u64,
    /// The product's own addresses, in neither count: a host that a canonical
    /// link, `og:url`, a sitemap, `robots.txt`, a `CNAME` file, `homepage` of a
    /// `package.json`, a route of a Wrangler file, `site` of a site generator's
    /// config, or a setting named like `SITE_URL`, `APP_URL` or `PUBLIC_URL`
    /// gives: a variable, or a property such as `siteUrl` in a file of settings
    /// and outside a list. A property anywhere else can be the address of another
    /// company, so its host is not here. A host that a table knows, and a host that many projects share
    /// (`github.com`), is never one.
    pub own: u64,
    /// The unrecognized hosts, in `plain` privacy only. Absent in `hashed` and
    /// `aggregate`, and when there is none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schemars(default)]
    pub unrecognized_names: Vec<Ident>,
}

/// Distinct environment variable names that first-party code outside tests
/// reads. Names and values are not recorded.
///
/// Read from `process.env`, `import.meta.env`, `Deno.env`, `Bun.env`, a Worker's
/// `env.NAME` (minus the bindings a Wrangler file declares), keys of a schema
/// object in a file that parses `process.env`, `os.environ` and `os.getenv`,
/// `System.getenv`, `Environment.GetEnvironmentVariable`, `getenv`, `$_ENV` and
/// Laravel `env()`, `env::var`, `String.fromEnvironment` and
/// `Platform.environment`, and `ProcessInfo.processInfo.environment`. A name
/// built at run time is not counted, and settings classes that take their
/// names from fields (pydantic) are not read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct EnvironmentVariables {
    /// Distinct names read.
    pub names: u64,
    /// Of `names`, those with a word that marks a credential: `KEY`, `TOKEN`,
    /// `SECRET`, `PASSWORD`, `PASSWD`, `PASS`, `PWD`, `PASSCODE`, `PASSPHRASE`,
    /// `PIN`, `PINCODE`, `CREDENTIAL`, `DSN`,
    /// `AUTH` at the end, or `DATABASE_URL` and similar connection strings.
    /// A public key counts too: the name cannot tell.
    pub credential_like: u64,
}

/// Direct runtime dependencies by whether a touchpoint table knows them.
///
/// Distinct names from `package.json` (`dependencies` and
/// `optionalDependencies`), `composer.json` (`require`), `pubspec.yaml`,
/// `Cargo.toml` (`dependencies`), Python manifests, `pom.xml` (not `test` or
/// `provided`), .NET project files and Gradle string coordinates (not `test`
/// configurations). Development dependencies, local packages (`workspace:`,
/// `file:`, `path`) and packages the scan declares itself are left out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct RuntimeDependencies {
    /// Dependencies that gave evidence for a kind in `touchpoints`.
    pub classified: u64,
    /// Dependencies no touchpoint table knows. Most are UI and utility
    /// libraries; a client of an unlisted service is in here too.
    pub unclassified: u64,
}
