//! Token-shaped values are assembled from pieces so that this file holds none
//! in one piece, and no scanner of the repository takes it for a leak.

use super::detect::{entropy_bits, key_words, scan, Style, MAX_LINE};
use crate::report::SecretKind;

fn kinds(text: &str, style: Style) -> Vec<(SecretKind, u64)> {
    scan(text, style).kinds.into_iter().collect()
}

fn one(text: &str, style: Style, kind: SecretKind) {
    assert_eq!(kinds(text, style), vec![(kind, 1)], "{text}");
}

fn none(text: &str, style: Style) {
    assert_eq!(kinds(text, style), vec![], "{text}");
}

const CODE: Style = Style::Code;
const CONFIG: Style = Style::Config;

#[test]
fn aws_access_key_ids_count_but_the_documentation_key_does_not() {
    let key = ["AKI", "AQ7ZLEAKCANARY2XY"].concat();
    assert_eq!(key.len(), 20);
    one(&format!("id = \"{key}\""), CODE, SecretKind::AwsAccessKey);
    none(&["AKI", "AIOSFODNN7EXAMPLE"].concat(), CODE);
    // Part of a longer word.
    none(&format!("x{key}"), CODE);
    none(&format!("{key}Z"), CODE);
}

#[test]
fn private_key_blocks_need_a_body() {
    let body = "MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQC7";
    for header in [
        "PRIVATE KEY",
        "RSA PRIVATE KEY",
        "OPENSSH PRIVATE KEY",
        "PGP PRIVATE KEY BLOCK",
    ] {
        let text = format!("-----BEGIN {header}-----\n{body}\n-----END {header}-----\n");
        one(&text, CODE, SecretKind::PrivateKeyPem);
    }
    // An escaped one-line form, as in a JSON or Java string.
    one(
        &format!("k = \"-----BEGIN PRIVATE KEY-----\\n{body}\\n-----END PRIVATE KEY-----\""),
        CODE,
        SecretKind::PrivateKeyPem,
    );
    none(
        "-----BEGIN PRIVATE KEY-----\n...\n-----END PRIVATE KEY-----\n",
        CODE,
    );
    none(
        "-----BEGIN PUBLIC KEY-----\nMIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEA\n",
        CODE,
    );
    none(
        "-----BEGIN CERTIFICATE-----\nMIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEA\n",
        CODE,
    );
}

#[test]
fn jwts_count_and_are_not_decoded() {
    let jwt = [
        "eyJ",
        "hbGciOiJIUzI1NiJ9.eyJ",
        "zdWIiOiIxMjM0NTY3ODkwIn0.dBjftJeZ4CVPmB92K27uhb",
    ]
    .concat();
    one(
        &format!("Authorization: Bearer {jwt}"),
        CODE,
        SecretKind::Jwt,
    );
    none("eyJabc.def.ghi", CODE);
}

#[test]
fn provider_tokens_count_by_kind() {
    let github = ["gh", "p_", "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789"].concat();
    one(&format!("t = '{github}'"), CODE, SecretKind::GithubToken);
    let pat = [
        "github",
        "_pat_",
        "11ABCDEFG0abcdefghij_klmnopqrstuvwxyzABCDEF",
    ]
    .concat();
    one(&format!("t = '{pat}'"), CODE, SecretKind::GithubToken);
    let slack = ["xo", "xb-", "1234567890-abcdefABCDEF123456"].concat();
    one(&format!("SLACK={slack}"), CODE, SecretKind::SlackToken);
    let hook = [
        "https://hooks.",
        "slack.com/services/T0AB12CD3/B0EF45GH6/aBcDeFgHiJkLmNoPqRsTuV",
    ]
    .concat();
    one(&format!("url: {hook}"), CODE, SecretKind::SlackToken);
    for prefix in ["sk_", "rk_"] {
        let live = [prefix, "live_4eC39HqLyjWDarjtT1zdp7dc"].concat();
        one(&format!("key = \"{live}\""), CODE, SecretKind::StripeKey);
    }
    let test_key = ["sk_", "test_", "4eC39HqLyjWDarjtT1zdp7dc"].concat();
    one(&format!("k={test_key}"), CODE, SecretKind::StripeKey);
    none(&["pk_", "live_", "4eC39HqLyjWDarjtT1zdp7dc"].concat(), CODE);
    let google = ["AI", "zaSyA-1234567890abcdefghijklmnopqrstu"].concat();
    assert_eq!(google.len(), 39);
    one(&format!("key: {google}"), CODE, SecretKind::GoogleApiKey);
}

#[test]
fn a_token_that_is_one_repeated_character_is_a_placeholder() {
    none(&["sk_", "live_", "xxxxxxxxxxxxxxxxxxxxxxxx"].concat(), CODE);
    none(
        &["gh", "p_", "000000000000000000000000000000000000"].concat(),
        CODE,
    );
}

#[test]
fn password_assignments_need_a_literal() {
    one(
        "String password = \"hunter2xyz\";",
        CODE,
        SecretKind::PasswordAssignment,
    );
    one(
        "DB_PASSWORD = 'pa55w0rd!'",
        CODE,
        SecretKind::PasswordAssignment,
    );
    one(
        "\"password\": \"s3cr3tValue\"",
        CODE,
        SecretKind::PasswordAssignment,
    );
    one(
        "'passwd' => 'abc12345',",
        CODE,
        SecretKind::PasswordAssignment,
    );
    one(
        "conn.setPassword(\"abc12345\");",
        CODE,
        SecretKind::PasswordAssignment,
    );
    one(
        "<password>abc12345</password>",
        CODE,
        SecretKind::PasswordAssignment,
    );
    one(
        "db.password=abc12345",
        CONFIG,
        SecretKind::PasswordAssignment,
    );
    one(
        "POSTGRES_PASSWORD: abc12345",
        CONFIG,
        SecretKind::PasswordAssignment,
    );
    one(
        "export DB_PASSWORD=abc12345",
        CONFIG,
        SecretKind::PasswordAssignment,
    );
}

#[test]
fn password_lookalikes_do_not_count() {
    for line in [
        "password = os.environ['DB_PASSWORD']",
        "password: ${DB_PASSWORD}",
        "password = \"${secret}\"",
        "password = \"{{ vault_password }}\"",
        "<input type=\"password\" name=\"password\" value=\"\">",
        "password: \"Password\"",
        "\"password\": \"Password is required\"",
        "password: string",
        "passwordHash = \"abc12345\"",
        "password_confirmation = \"abc12345\"",
        "password == \"abc12345\"",
        "isValidPassword(\"abc12345\")",
        "password.equals(\"abc12345\")",
        "password = \"\"",
        "password = \"xxxxxxxx\"",
        "password = '********'",
        "password: your-password-here",
        "password = null",
    ] {
        none(line, CODE);
        none(line, CONFIG);
    }
    // A bare value is a literal in a config file and an expression in code.
    none("password = abc12345", CODE);
    none(
        "String password = request.getParameter(\"password\");",
        CODE,
    );
    none("var password = config.password;", CODE);
}

#[test]
fn connection_string_passwords_count_once() {
    one(
        "Server=db;Database=app;User Id=sa;Password=Tr0ub4dor;",
        CODE,
        SecretKind::ConnectionStringPassword,
    );
    one(
        "\"Host=db;Username=app;Pwd=Tr0ub4dor\"",
        CODE,
        SecretKind::ConnectionStringPassword,
    );
    one(
        "jdbc:mysql://db/app?user=root&password=Tr0ub4dor",
        CODE,
        SecretKind::ConnectionStringPassword,
    );
    one(
        "url: postgres://app:Tr0ub4dor@db:5432/app",
        CONFIG,
        SecretKind::ConnectionStringPassword,
    );
    one(
        "mongodb+srv://app:Tr0ub4dor@cluster/db",
        CODE,
        SecretKind::ConnectionStringPassword,
    );
    one(
        "<add connectionString=\"Server=db;Database=app;Password=Tr0ub4dor;\" />",
        CONFIG,
        SecretKind::ConnectionStringPassword,
    );
    none("Server=db;Database=app;Integrated Security=true;", CODE);
    none("Server=db;Database=app;Password=${DB_PASSWORD};", CODE);
    none("postgres://app:${PASSWORD}@db/app", CODE);
    none("postgres://app:password@db/app", CODE);
    none("postgres://app@db/app", CODE);
    none("https://user:abc12345@example.com", CODE);
}

#[test]
fn high_entropy_values_count_in_config_under_a_secret_key_only() {
    let random = "q8Zk2VnR7xLw0TgYb3HsJc9PdFa4UeMi";
    one(
        &format!("API_SECRET={random}"),
        CONFIG,
        SecretKind::HighEntropyValue,
    );
    one(
        &format!("\"signingKey\": \"{random}\""),
        CONFIG,
        SecretKind::HighEntropyValue,
    );
    one(
        &format!("auth_token: {random}"),
        CONFIG,
        SecretKind::HighEntropyValue,
    );
    // Not a config file, a key that names nothing, a hash, a uuid, words.
    none(&format!("API_SECRET={random}"), CODE);
    none(&format!("checksum={random}"), CONFIG);
    none(&format!("primary_key={random}"), CONFIG);
    none("secret_key=123e4567-e89b-12d3-a456-426614174000", CONFIG);
    none("token=this.is.a.long.dotted.setting.name1", CONFIG);
    none("secret=http://example.com/a1b2c3d4e5f6g7h8i9j0", CONFIG);
    none("auth_url=/a1b2c3d4e5f6g7h8i9j0k1l2m3", CONFIG);
    none("# api_key=q8Zk2VnR7xLw0TgYb3HsJc9PdFa4UeMi", CONFIG);
    none("key=short1", CONFIG);
}

#[test]
fn a_value_is_counted_by_the_first_rule_that_claims_it() {
    // The Stripe rule claims it; the entropy rule does not count it again.
    let stripe = ["sk_", "live_", "4eC39HqLyjWDarjtT1zdp7dc"].concat();
    one(
        &format!("STRIPE_SECRET_KEY={stripe}"),
        CONFIG,
        SecretKind::StripeKey,
    );
    // The connection rule claims the password; the assignment rule skips it.
    one(
        "Server=db;Database=app;Password=Tr0ub4dor",
        CONFIG,
        SecretKind::ConnectionStringPassword,
    );
    // A token or a connection URL under a password key is the token or the URL.
    let github = ["gh", "p_", "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789"].concat();
    let url = "postgres://app:Tr0ub4dor@db/app";
    for style in [CODE, CONFIG] {
        one(
            &format!("password = '{github}'"),
            style,
            SecretKind::GithubToken,
        );
        one(
            &format!("\"db_password\": \"{url}\""),
            style,
            SecretKind::ConnectionStringPassword,
        );
    }
    // A password assignment claims its value; the entropy rule skips it.
    one(
        "secret_password: q8Zk2VnR7xLw0TgYb3HsJc9PdFa4UeMi",
        CONFIG,
        SecretKind::PasswordAssignment,
    );
}

#[test]
fn the_inside_of_a_closed_key_block_is_not_a_high_entropy_value() {
    let body = "MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQC7";
    let random = "q8Zk2VnR7xLw0TgYb3HsJc9PdFa4UeMi";
    // Armor headers inside the block are part of the key, not config values.
    let block = format!(
        "-----BEGIN PGP PRIVATE KEY BLOCK-----\nComment: signing key\nKey: {random}\n\n{body}\n-----END PGP PRIVATE KEY BLOCK-----\n"
    );
    one(&block, CONFIG, SecretKind::PrivateKeyPem);
    let block = format!(
        "-----BEGIN PRIVATE KEY-----\nsigning_key={random}\n{body}\n-----END PRIVATE KEY-----\n"
    );
    one(&block, CONFIG, SecretKind::PrivateKeyPem);
    // Without an END line, or past the next BEGIN marker, the entropy rule
    // reads the lines as usual.
    let expected = vec![
        (SecretKind::PrivateKeyPem, 1),
        (SecretKind::HighEntropyValue, 1),
    ];
    let filler = format!("{body}\n").repeat(12);
    let unclosed = format!("-----BEGIN PRIVATE KEY-----\n{filler}api_secret={random}\n");
    assert_eq!(kinds(&unclosed, CONFIG), expected);
    let unclosed = format!(
        "-----BEGIN PRIVATE KEY-----\n{body}\n-----BEGIN PUBLIC KEY-----\napi_secret={random}\n-----END PUBLIC KEY-----\n"
    );
    assert_eq!(kinds(&unclosed, CONFIG), expected);
}

#[test]
fn many_closed_key_blocks_each_hide_only_their_own_lines() {
    let body = "MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQC7";
    let random = "q8Zk2VnR7xLw0TgYb3HsJc9PdFa4UeMi";
    // Each repeat holds a key-value line inside a block, then a second block,
    // then a key-value line outside both.
    let block = format!(
        "-----BEGIN PRIVATE KEY-----\nsigning_key={random}\n{body}\n-----END PRIVATE KEY-----\n\
         -----BEGIN EC PRIVATE KEY-----\n{body}\n-----END EC PRIVATE KEY-----\n\
         api_secret={random}\n"
    );
    let blocks = 2000;
    assert_eq!(
        kinds(&block.repeat(blocks), CONFIG),
        vec![
            (SecretKind::PrivateKeyPem, 2 * blocks as u64),
            (SecretKind::HighEntropyValue, blocks as u64),
        ]
    );
}

#[test]
fn a_private_key_block_never_hides_another_secret() {
    let body = "MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQC7";
    let random = "q8Zk2VnR7xLw0TgYb3HsJc9PdFa4UeMi";
    let expected = vec![
        (SecretKind::PrivateKeyPem, 1),
        (SecretKind::PasswordAssignment, 1),
        (SecretKind::HighEntropyValue, 1),
    ];
    let unclosed = format!(
        "-----BEGIN PRIVATE KEY-----\n{body}\n{body}\nDB_PASSWORD=Hunt3rTw0Qz\napi_token={random}\n"
    );
    assert_eq!(kinds(&unclosed, CONFIG), expected);
    let open_end = format!(
        "-----BEGIN PRIVATE KEY-----\n{body}\n-----END PRIVATE KEY\npassword=Hunt3rTw0Qz\napi_token={random}\n"
    );
    assert_eq!(kinds(&open_end, CONFIG), expected);
    // An END marker later in a comment does not close the block.
    let stray_end = format!(
        "-----BEGIN RSA PRIVATE KEY-----\n{body}\nDB_PASSWORD=Hunt3rTw0Qz\nAPI_TOKEN={random}\n# footer: -----END RSA PRIVATE KEY-----\n"
    );
    assert_eq!(kinds(&stray_end, CONFIG), expected);
    // A bare token that looks like base64 after a block with no END line.
    let aws = "AKIAQ7WERT2YUIOP3ASD";
    let google = "AIzaSyQ7wErT9yUiOp3AsDfGh5JkLz8XcVbNm2Q";
    for (token, kind) in [
        (aws, SecretKind::AwsAccessKey),
        (google, SecretKind::GoogleApiKey),
    ] {
        assert_eq!(
            scan(
                &format!("-----BEGIN PRIVATE KEY-----\n{body}\n{token}\n"),
                CONFIG
            )
            .kinds,
            [(kind, 1), (SecretKind::PrivateKeyPem, 1)]
                .into_iter()
                .collect::<std::collections::BTreeMap<_, _>>(),
        );
    }
    let pem_and_password = vec![
        (SecretKind::PrivateKeyPem, 1),
        (SecretKind::PasswordAssignment, 1),
    ];
    // A password between the BEGIN and END lines.
    assert_eq!(
        kinds(
            &format!("-----BEGIN PRIVATE KEY-----\n{body}\npassword=Hunt3rTw0Qz\n-----END PRIVATE KEY-----\n"),
            CONFIG
        ),
        pem_and_password,
    );
    // A password between BEGIN and END markers on one line.
    assert_eq!(
        kinds(
            &format!("a = \"-----BEGIN PRIVATE KEY-----\"; password = \"Hunt3rTw0Qz\"; b = \"-----END PRIVATE KEY-----\"\n{body}\n"),
            CODE
        ),
        pem_and_password,
    );
    // The rest of the BEGIN line.
    assert_eq!(
        kinds(
            &format!("x = \"-----BEGIN PRIVATE KEY-----\"  ; password = \"Hunt3rTw0Qz\"\n{body}\n"),
            CODE
        ),
        vec![
            (SecretKind::PrivateKeyPem, 1),
            (SecretKind::PasswordAssignment, 1)
        ],
    );
}

#[test]
fn distinct_secrets_on_one_line_count_separately() {
    let github = ["gh", "p_", "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789"].concat();
    let body = "MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQC7";
    let random = "q8Zk2VnR7xLw0TgYb3HsJc9PdFa4UeMi";
    assert_eq!(
        kinds(
            &format!("password = \"abc12345\"; token = \"{github}\""),
            CODE
        ),
        vec![
            (SecretKind::GithubToken, 1),
            (SecretKind::PasswordAssignment, 1)
        ],
    );
    assert_eq!(
        kinds("password = \"abc12345\", passwd = \"def67890\"", CODE),
        vec![(SecretKind::PasswordAssignment, 2)],
    );
    assert_eq!(
        kinds(
            &format!("Server=db;Database=app;Password=Tr0ub4dor; token={github}"),
            CODE
        ),
        vec![
            (SecretKind::GithubToken, 1),
            (SecretKind::ConnectionStringPassword, 1)
        ],
    );
    // A token after the end of a one-line key block is not part of the block.
    assert_eq!(
        kinds(
            &format!(
                "k = \"-----BEGIN PRIVATE KEY-----\\n{body}\\n-----END PRIVATE KEY-----\", t = \"{github}\""
            ),
            CODE
        ),
        vec![
            (SecretKind::PrivateKeyPem, 1),
            (SecretKind::GithubToken, 1)
        ],
    );
    // A secret on the line after a block counts.
    assert_eq!(
        kinds(
            &format!(
                "-----BEGIN PRIVATE KEY-----\n{body}\n-----END PRIVATE KEY-----\napi_secret={random}\n"
            ),
            CONFIG
        ),
        vec![
            (SecretKind::PrivateKeyPem, 1),
            (SecretKind::HighEntropyValue, 1)
        ],
    );
}

#[test]
fn long_lines_are_searched_for_tokens_only() {
    let key = ["AKI", "AQ7ZLEAKCANARY2XY"].concat();
    let filler = "a".repeat(MAX_LINE);
    let line = format!("var x = \"{filler}\"; password = \"abc12345\"; var k = \"{key}\";");
    assert_eq!(kinds(&line, CODE), vec![(SecretKind::AwsAccessKey, 1)]);
}

#[test]
fn entropy_is_bits_per_character() {
    assert_eq!(entropy_bits("aaaa"), 0.0);
    assert!((entropy_bits("abcd") - 2.0).abs() < 1e-9);
    assert!(entropy_bits("q8Zk2VnR7xLw0TgYb3HsJc9PdFa4UeMi") > 4.5);
}

#[test]
fn key_words_split_on_case_and_separators() {
    assert_eq!(key_words("apiKey"), ["api", "key"]);
    assert_eq!(key_words("API_SECRET"), ["api", "secret"]);
    assert_eq!(key_words("x-auth-token"), ["x", "auth", "token"]);
}

#[test]
fn a_non_ascii_line_never_panics() {
    for line in [
        "パスワード = \"日本語のパスワード\"",
        "password = \"日本語のパス\"",
        "é password é = \"é\"",
        "key = \"ÀÀÀÀÀÀÀÀÀÀÀÀÀÀÀÀÀÀÀÀÀÀ\"",
    ] {
        let _ = scan(line, CODE);
        let _ = scan(line, CONFIG);
    }
}

#[test]
fn gitleaks_rules_are_imported_compiled_and_annotated() {
    let (total, compiled) = super::gitleaks::rule_count();
    assert!(total >= 200, "gitleaks rule count {total}");
    assert!(
        compiled >= total - 10,
        "compiled {compiled} of {total} gitleaks rules"
    );
    let text = "adafruit_api_key = \"0123456789abcdef0123456789abcdef\"\n";
    let hits = scan(text, CONFIG);
    assert!(
        hits.rules.contains_key("adafruit-api-key"),
        "rules: {:?}",
        hits.rules.keys().collect::<Vec<_>>()
    );
    assert_eq!(hits.kinds.get(&SecretKind::Gitleaks), Some(&1));
}

#[test]
fn placeholder_flag_is_true_for_placeholder_words_and_templates() {
    for value in [
        "changeme",
        "xxx",
        "xxxxxxxx",
        "password",
        "<token>",
        "${DB_PASSWORD}",
        "{{ secret }}",
        "your_api_key",
    ] {
        assert!(super::detect::is_placeholder(value), "{value}");
    }
    for value in ["Hunt3rTw0Qz", "s3cr3t-Value-9xR", "AKIAQ7ZLEAKCANARY"] {
        assert!(!super::detect::is_placeholder(value), "{value}");
    }
    // A finding recorded with the flag counts in placeholders.
    let mut hits = scan("adafruit_api_key = \"changeme\"\n", CONFIG);
    hits.find(SecretKind::Gitleaks, "test_rule", "changeme", true);
    assert_eq!(hits.placeholders, 1);
}

#[test]
fn path_classes_cover_test_fixture_example_config_and_source() {
    use crate::report::PathClass;
    let class = |path: &str| {
        let mut dirs: Vec<String> = path.to_lowercase().split('/').map(str::to_string).collect();
        let name = dirs.pop().unwrap();
        super::path_class(&dirs, &name)
    };
    assert_eq!(class("tests/orders.py"), PathClass::Test);
    assert_eq!(class("src/order.spec.js"), PathClass::Test);
    assert_eq!(class("fixtures/credentials.json"), PathClass::Fixture);
    assert_eq!(class("testdata/keys.txt"), PathClass::Fixture);
    assert_eq!(class("examples/demo.py"), PathClass::Example);
    assert_eq!(class("config/appsettings.json"), PathClass::Config);
    assert_eq!(class(".env"), PathClass::Config);
    assert_eq!(class("src/settings.properties"), PathClass::Config);
    assert_eq!(class("src/orders.py"), PathClass::Source);
}

#[test]
fn webhook_urls_count_with_a_real_token_only() {
    let token = ["q7Zr_2Lk", "Vw9-Xb4N", "tYp0Mh6J"].concat().repeat(3)[..68].to_string();
    for host in ["discord.com", "discordapp.com", "ptb.discord.com"] {
        for version in ["", "v10/"] {
            let url = [
                "https://",
                host,
                "/api/",
                version,
                "webhooks/1234567890123456789/",
                &token,
            ]
            .concat();
            one(&format!("hook = \"{url}\""), CODE, SecretKind::WebhookUrl);
            // Under a key that the config rules read, still one finding.
            one(
                &format!("  \"webhook_token\": \"{url}\","),
                CONFIG,
                SecretKind::WebhookUrl,
            );
        }
    }
    let base = ["https://discord", ".com/api/webhooks/"].concat();
    // Documentation: too short, a template, one repeated character.
    none(&format!("{base}123/abc"), CONFIG);
    none(&format!("{base}1234567890123456789/${{TOKEN}}"), CONFIG);
    none(
        &format!("{base}1234567890123456789/{}", "x".repeat(68)),
        CONFIG,
    );
    // Another path of the same API, and another host.
    none(
        &format!("https://discord.com/api/channels/1234567890123456789/{token}"),
        CODE,
    );
    none(
        &format!("https://example.test/api/webhooks/1234567890123456789/{token}"),
        CODE,
    );

    let workflow = [
        "https://prod-12.westus.logic.",
        "azure.com:443/workflows/0123456789abcdef0123456789abcdef/triggers/manual/paths/invoke",
        "?api-version=2016-06-01&sp=%2Ftriggers%2Fmanual%2Frun&sv=1.0&sig=",
    ]
    .concat();
    one(
        &format!("url: {workflow}{}", &token[..43]),
        CONFIG,
        SecretKind::WebhookUrl,
    );
    none(&format!("url: {workflow}<signature>"), CONFIG);
}

#[test]
fn a_documentation_slack_webhook_does_not_count() {
    let url = ["https://hooks.", "slack.com/services/T00000000/B00000000/"].concat();
    none(&format!("{url}{}", "X".repeat(24)), CONFIG);
}

#[test]
fn equal_values_share_a_fingerprint_and_different_ones_do_not() {
    let print = |text: &str| scan(text, CODE).details[0].fingerprint;
    let first = print("password = \"Hunt3rTw0Qz\"");
    assert_eq!(first, print("db.password: 'Hunt3rTw0Qz'"));
    assert_ne!(first, print("password = \"Hunt3rTw0Qy\""));
}
