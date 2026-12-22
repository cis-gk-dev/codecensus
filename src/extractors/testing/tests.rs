use std::collections::BTreeMap;

use super::{fold, Read, TestingExtractor};
use crate::extract::{Extractor, FileInput};
use crate::report::{Assertion, E2eFramework, MockLibrary, SourceLanguage, TestFramework, Tests};

/// Runs the extractor over one file and folds it into a section.
fn run(files: &[(&str, &str)]) -> Tests {
    let partials: Vec<Read> = files
        .iter()
        .map(|(path, text)| {
            let file = FileInput::for_test(path, text);
            assert!(TestingExtractor.wants(&file), "{path}");
            TestingExtractor.extract(&file).unwrap()
        })
        .collect();
    let mut tests = Tests::default();
    fold(partials, &mut tests);
    tests
}

fn one(path: &str, text: &str) -> Tests {
    run(&[(path, text)])
}

fn count<K: Ord>(map: &BTreeMap<K, u64>, key: K) -> u64 {
    map.get(&key).copied().unwrap_or(0)
}

#[test]
fn test_files_are_found_by_convention_per_language() {
    let tests = [
        "src/test/java/a/B.java",
        "src/main/java/a/BTest.java",
        "src/main/java/a/BTests.java",
        "App.Tests/OrderTests.cs",
        "tests/Orders.cs",
        "src/Order.test.ts",
        "src/Order.spec.js",
        "src/Order.cy.tsx",
        "src/__tests__/order.js",
        "tests/OrderTest.php",
        "app/Orders/OrderTest.php",
        "tests/helper.php",
        "tests/support/world.ts",
        "src/__mocks__/api.ts",
        "src/test-utils.tsx",
        "e2e/login.ts",
    ];
    let production = [
        "src/main/java/a/Test/B.java",
        "src/main/java/a/Tester.java",
        "src/main/java/test/B.java",
        "src/Orders.cs",
        "src/Latest.cs",
        "src/order.ts",
        "src/test.js",
        "src/testing.js",
        "src/spec.ts",
        "app/tests/page.tsx",
        "src/pages/test/index.ts",
        "src/Order.php",
        "app/Contest.php",
    ];
    for path in tests {
        let tests = one(path, "x\n");
        assert_eq!(tests.test_files, 1, "{path}");
    }
    for path in production {
        let tests = one(path, "x\n");
        assert_eq!(tests.test_files, 0, "{path}");
        assert_eq!(
            tests
                .languages
                .values()
                .map(|l| l.production_files)
                .sum::<u64>(),
            1,
            "{path}"
        );
    }
}

#[test]
fn junit5_methods_assertions_and_mocks() {
    let tests = one(
        "src/test/java/OrderTest.java",
        "import org.junit.jupiter.api.Test;\nimport org.junit.jupiter.params.ParameterizedTest;\n\
         import static org.junit.jupiter.api.Assertions.*;\nimport org.mockito.Mockito;\n\
         import org.openqa.selenium.WebDriver;\n\
         class OrderTest {\n  @Test void a() { assertEquals(1, 1); assertTrue(true); }\n  \
         @ParameterizedTest @Test void b() { Assertions.assertThrows(X.class, () -> {}); assertThat(1); }\n  \
         void helper() { assertNotNull(1); }\n  @org.junit.jupiter.api.Test void c() { fail(); }\n  \
         // @Test void commented() {}\n  String s = \"@Test assertEquals(1, 1)\";\n}\n",
    );
    assert_eq!(tests.test_functions, 3);
    assert_eq!(count(&tests.functions, TestFramework::Junit5), 3);
    assert_eq!(tests.frameworks[&TestFramework::Junit5].evidence, 3);
    assert_eq!(count(&tests.assertions, Assertion::Equal), 1);
    assert_eq!(count(&tests.assertions, Assertion::True), 1);
    assert_eq!(count(&tests.assertions, Assertion::Throws), 1);
    assert_eq!(count(&tests.assertions, Assertion::Fluent), 1);
    assert_eq!(count(&tests.assertions, Assertion::NotNull), 1);
    assert_eq!(count(&tests.assertions, Assertion::Fail), 1);
    assert_eq!(tests.assertions_total, 6);
    assert_eq!(tests.mocking[&MockLibrary::Mockito].files, 1);
    assert_eq!(tests.e2e[&E2eFramework::Selenium].files, 1);
}

#[test]
fn junit4_and_testng_are_told_apart_by_imports() {
    let junit4 = one(
        "src/test/java/ATest.java",
        "import org.junit.Test;\nimport org.junit.Assert;\nimport org.easymock.EasyMock;\n\
         class ATest { @Test public void a() { Assert.assertEquals(1, 1); } }\n",
    );
    assert_eq!(count(&junit4.functions, TestFramework::Junit4), 1);
    assert_eq!(junit4.mocking[&MockLibrary::Easymock].files, 1);
    let testng = one(
        "src/test/java/BTest.java",
        "import org.testng.annotations.Test;\nimport org.powermock.api.mockito.PowerMockito;\n\
         class BTest { @Test public void a() {} @Test public void b() {} }\n",
    );
    assert_eq!(count(&testng.functions, TestFramework::Testng), 2);
    assert_eq!(testng.mocking[&MockLibrary::Powermock].files, 1);
    let bare = one(
        "src/test/java/CTest.java",
        "class CTest { @Test void a() {} }\n",
    );
    assert_eq!(count(&bare.functions, TestFramework::Other), 1);
    assert!(!bare.frameworks.contains_key(&TestFramework::Other));
}

#[test]
fn xunit_nunit_and_mstest() {
    let xunit = one(
        "OrderTests.cs",
        "using Xunit;\nusing Moq;\nnamespace T { public class OrderTests {\n  [Fact] public void A() { Assert.Equal(1, 1); Assert.Throws<X>(() => {}); }\n  \
         [Theory][InlineData(1)] public void B(int x) { Assert.True(true); Assert.Contains(x, y); }\n  \
         [Fact(Skip = \"x\")] public void C() { r.Should().Be(1); }\n  public void D() { Assert.NotNull(1); } } }\n",
    );
    assert_eq!(count(&xunit.functions, TestFramework::Xunit), 3);
    assert_eq!(count(&xunit.assertions, Assertion::Throws), 1);
    assert_eq!(count(&xunit.assertions, Assertion::Contains), 1);
    assert_eq!(count(&xunit.assertions, Assertion::Fluent), 1);
    assert_eq!(xunit.assertions_total, 6);
    assert_eq!(xunit.mocking[&MockLibrary::Moq].files, 1);
    let nunit = one(
        "OrderTests.cs",
        "using NUnit.Framework;\nusing NSubstitute;\n[TestFixture] class T {\n  [Test] public void A() { Assert.AreEqual(1, 1); Assert.That(1, Is.EqualTo(1)); }\n  \
         [TestCase(1)][TestCase(2)] public void B(int x) { Assert.IsNull(x); }\n  [Theory] public void C() { StringAssert.Contains(a, b); } }\n",
    );
    assert_eq!(count(&nunit.functions, TestFramework::Nunit), 3);
    assert_eq!(count(&nunit.assertions, Assertion::Equal), 1);
    assert_eq!(count(&nunit.assertions, Assertion::Fluent), 1);
    assert_eq!(nunit.mocking[&MockLibrary::Nsubstitute].files, 1);
    let mstest = one(
        "OrderTests.cs",
        "using Microsoft.VisualStudio.TestTools.UnitTesting;\nusing FakeItEasy;\nusing OpenQA.Selenium;\n\
         [TestClass] class T { [TestMethod] public void A() { Assert.AreNotEqual(1, 2); Assert.Fail(); }\n  \
         [DataTestMethod][DataRow(1)] public void B(int x) { Assert.IsTrue(true); } }\n",
    );
    assert_eq!(count(&mstest.functions, TestFramework::Mstest), 2);
    assert_eq!(count(&mstest.assertions, Assertion::NotEqual), 1);
    assert_eq!(count(&mstest.assertions, Assertion::Fail), 1);
    assert_eq!(mstest.mocking[&MockLibrary::Fakeiteasy].files, 1);
    assert_eq!(mstest.e2e[&E2eFramework::Selenium].files, 1);
}

#[test]
fn jest_vitest_and_mocha_tests() {
    let jest = one(
        "src/Counter.test.tsx",
        "import { render } from '@testing-library/react';\nimport '@testing-library/jest-dom';\n\
         jest.mock('./api');\nconst f = jest.fn();\n\
         describe('Counter', () => {\n  it('renders', () => { expect(1).toBe(1); });\n  \
         test('adds', async () => { expect(f()).toBeTruthy(); });\n  it.only('only', () => {});\n  \
         test.skip('skipped', () => {});\n  it.each([1, 2])('each %s', (n) => { expect(n).toBeDefined(); });\n  \
         it('has no body');\n  const s = 'it(\"x\", () => {})'; /* test('c', () => {}) */\n  \
         /re/.test('a');\n});\n",
    );
    assert_eq!(count(&jest.functions, TestFramework::Jest), 5);
    assert_eq!(count(&jest.assertions, Assertion::Fluent), 3);
    assert_eq!(jest.mocking[&MockLibrary::JestMock].evidence, 2);
    let vitest = one(
        "src/a.spec.ts",
        "import { describe, it, expect, vi } from 'vitest';\nvi.mock('x');\n\
         it('a', () => { expect(1).toBe(1); });\n",
    );
    assert_eq!(count(&vitest.functions, TestFramework::Vitest), 1);
    assert_eq!(vitest.mocking[&MockLibrary::VitestMock].evidence, 1);
    let mocha = one(
        "test/a.test.js",
        "const assert = require('assert');\nconst sinon = require('sinon');\nconst { describe } = require('mocha');\n\
         describe('a', function () { it('b', function () {\n  assert.strictEqual(1, 1); assert.ok(true); assert.throws(() => {}); assert.match('a', /a/); assert(1);\n}); });\n",
    );
    assert_eq!(count(&mocha.functions, TestFramework::Mocha), 1);
    assert_eq!(count(&mocha.assertions, Assertion::Equal), 1);
    assert_eq!(count(&mocha.assertions, Assertion::True), 2);
    assert_eq!(count(&mocha.assertions, Assertion::Other), 1);
    assert_eq!(mocha.mocking[&MockLibrary::Sinon].files, 1);
    let bare = one("a.test.js", "it('x', () => {});\n");
    assert_eq!(count(&bare.functions, TestFramework::Other), 1);
}

#[test]
fn cypress_and_playwright_are_end_to_end() {
    let cypress = one(
        "cypress/e2e/home.cy.js",
        "describe('home', () => { it('loads', () => { cy.visit('/'); cy.get('a').click(); }); });\n",
    );
    assert_eq!(cypress.e2e[&E2eFramework::Cypress].evidence, 2);
    let playwright = one(
        "e2e/home.spec.ts",
        "import { test, expect } from '@playwright/test';\ntest('home', async ({ page }) => { await expect(page).toHaveTitle('x'); });\n",
    );
    assert_eq!(playwright.e2e[&E2eFramework::Playwright].files, 1);
    assert_eq!(count(&playwright.functions, TestFramework::Other), 1);
    let selenium = one(
        "e2e/a.test.js",
        "const { Builder } = require('selenium-webdriver');\n",
    );
    assert_eq!(selenium.e2e[&E2eFramework::Selenium].files, 1);
}

#[test]
fn package_json_and_config_files_name_frameworks() {
    let tests = run(&[
        (
            "package.json",
            "{\"devDependencies\":{\"jest\":\"29\",\"cypress\":\"13\",\"sinon\":\"1\",\"left-pad\":\"1\"},\
             \"dependencies\":{\"@playwright/test\":\"1\",\"vitest\":\"1\",\"mocha\":\"1\",\"selenium-webdriver\":\"4\"}}",
        ),
        ("cypress.config.ts", "export default {};\n"),
        ("playwright.config.js", "module.exports = {};\n"),
    ]);
    for framework in [
        TestFramework::Jest,
        TestFramework::Vitest,
        TestFramework::Mocha,
    ] {
        assert_eq!(tests.frameworks[&framework].files, 1, "{framework:?}");
    }
    assert_eq!(tests.e2e[&E2eFramework::Cypress].files, 2);
    assert_eq!(tests.e2e[&E2eFramework::Playwright].files, 2);
    assert_eq!(tests.e2e[&E2eFramework::Selenium].files, 1);
    assert_eq!(tests.mocking[&MockLibrary::Sinon].files, 1);
    assert_eq!(tests.test_files, 0);
}

#[test]
fn phpunit_methods_by_class_attribute_and_doc_tag() {
    let tests = one(
        "tests/OrderTest.php",
        "<?php\nuse PHPUnit\\Framework\\TestCase;\nuse Prophecy\\Argument;\nuse Mockery;\nuse Facebook\\WebDriver\\WebDriverBy;\n\
         class OrderTest extends TestCase {\n  public function testA() { $this->assertEquals(1, 1); self::assertTrue(true); $this->assertCount(1, []); }\n  \
         public function test_b() { $this->expectException(X::class); $m = $this->createMock(Y::class); $p = $this->prophesize(Z::class); }\n  \
         /** @test */\n  public function c() { $this->assertSame(1, 1); Mockery::mock('x'); }\n  \
         #[Test]\n  public function d() { $this->assertThat(1, $c); $this->fail('x'); }\n  \
         /** @testdox not a tag */\n  public function e() { $this->assertNull(1); }\n  \
         public function testimonial() {}\n  public function helper() { $this->assertFalse(false); }\n}\n\
         class Plain { public function testA() {} }\n",
    );
    assert_eq!(count(&tests.functions, TestFramework::Phpunit), 5);
    assert_eq!(tests.frameworks[&TestFramework::Phpunit].evidence, 2);
    assert_eq!(count(&tests.assertions, Assertion::Equal), 1);
    assert_eq!(count(&tests.assertions, Assertion::True), 1);
    assert_eq!(count(&tests.assertions, Assertion::Other), 1);
    assert_eq!(count(&tests.assertions, Assertion::Throws), 1);
    assert_eq!(count(&tests.assertions, Assertion::Same), 1);
    assert_eq!(count(&tests.assertions, Assertion::Fluent), 1);
    assert_eq!(count(&tests.assertions, Assertion::Fail), 1);
    assert_eq!(count(&tests.assertions, Assertion::False), 1);
    assert_eq!(count(&tests.assertions, Assertion::Null), 1);
    assert_eq!(tests.mocking[&MockLibrary::PhpunitMock].evidence, 1);
    assert_eq!(tests.mocking[&MockLibrary::Prophecy].evidence, 2);
    assert_eq!(tests.mocking[&MockLibrary::Mockery].evidence, 2);
    assert_eq!(tests.e2e[&E2eFramework::Selenium].files, 1);
}

#[test]
fn production_code_is_never_read_for_tests() {
    let tests = one(
        "src/main/java/Service.java",
        "import org.junit.Test;\nclass Service { @Test void a() { assertEquals(1, 1); } }\n",
    );
    assert_eq!(tests.test_files, 0);
    assert_eq!(tests.test_functions, 0);
    assert_eq!(tests.assertions_total, 0);
    assert!(tests.frameworks.is_empty());
}

#[test]
fn lines_with_code_give_the_ratio() {
    let tests = run(&[
        (
            "src/main/java/A.java",
            "// header\nclass A {\n\n  /* c */\n  int f() {\n    return 1; // tail\n  }\n}\n",
        ),
        ("src/test/java/ATest.java", "// t\nclass ATest {\n}\n"),
    ]);
    assert_eq!(tests.production_lines, 5);
    assert_eq!(tests.test_lines, 2);
    assert_eq!(tests.test_to_production_permille, Some(400));
    let java = tests.languages[&SourceLanguage::Java];
    assert_eq!((java.production_files, java.test_files), (1, 1));
    assert_eq!(
        run(&[("tests/AT.php", "<?php\n")]).test_to_production_permille,
        None
    );
}

#[test]
fn a_file_with_a_syntax_error_still_counts() {
    let file = FileInput::for_test("src/a.test.js", "it('a', () => {\n");
    let read = TestingExtractor.extract(&file).unwrap();
    assert!(TestingExtractor.has_syntax_errors(&read));
}

#[test]
fn dart_test_files_are_found_by_convention() {
    for path in [
        "test/widget_test.dart",
        "integration_test/app_test.dart",
        "test_driver/integration_test.dart",
        "lib/src/order_test.dart",
        "packages/a/test/deep/helper.dart",
    ] {
        assert_eq!(one(path, "void main() {}\n").test_files, 1, "{path}");
    }
    for path in [
        "lib/main.dart",
        "lib/test/helper.dart",
        "lib/src/latest.dart",
        "lib/testing.dart",
    ] {
        let tests = one(path, "void main() {}\n");
        assert_eq!(tests.test_files, 0, "{path}");
        assert_eq!(tests.languages[&SourceLanguage::Dart].production_files, 1);
    }
}

#[test]
fn flutter_test_dart_test_mockito_and_integration_test() {
    let tests = run(&[
        (
            "test/widget_test.dart",
            "import 'package:flutter_test/flutter_test.dart';\nimport 'package:mockito/mockito.dart';\nimport 'package:mocktail/mocktail.dart' show Mock;\n\
             void main() {\n  group('g', () {\n    test('adds', () { expect(1 + 1, equals(2)); expectLater(f(), completes); });\n    \
             testWidgets('renders', (tester) async { expect(find.text('a'), findsOneWidget); });\n    \
             test('todo');\n    test(name, () {});\n    fail('nope');\n  });\n}\n",
        ),
        (
            "test/logic_test.dart",
            "import 'package:test/test.dart';\nvoid main() { test('a', () { expect(1, 1); }); setUp(() {}); }\n",
        ),
        (
            "test/bare_test.dart",
            "void main() { test('a', () { expect(1, 1); }); }\n",
        ),
        (
            "integration_test/app_test.dart",
            "import 'package:integration_test/integration_test.dart';\nimport 'package:flutter_test/flutter_test.dart';\nvoid main() { IntegrationTestWidgetsFlutterBinding.ensureInitialized(); testWidgets('flow', (t) async {}); }\n",
        ),
        (
            "lib/main.dart",
            "import 'package:flutter_test/flutter_test.dart';\nvoid main() { test('x', () { expect(1, 1); }); }\n",
        ),
    ]);
    assert_eq!(tests.test_files, 4);
    assert_eq!(count(&tests.functions, TestFramework::FlutterTest), 3);
    assert_eq!(count(&tests.functions, TestFramework::DartTest), 1);
    assert_eq!(count(&tests.functions, TestFramework::Other), 1);
    assert_eq!(tests.test_functions, 5);
    assert_eq!(count(&tests.assertions, Assertion::Fluent), 5);
    assert_eq!(count(&tests.assertions, Assertion::Fail), 1);
    assert_eq!(tests.frameworks[&TestFramework::FlutterTest].files, 2);
    assert_eq!(tests.frameworks[&TestFramework::DartTest].files, 1);
    assert_eq!(tests.mocking[&MockLibrary::Mockito].files, 1);
    assert_eq!(tests.mocking[&MockLibrary::Mocktail].files, 1);
    assert_eq!(tests.e2e[&E2eFramework::FlutterIntegrationTest].files, 1);
    let dart = tests.languages[&SourceLanguage::Dart];
    assert_eq!((dart.test_files, dart.production_files), (4, 1));
}

#[test]
fn kotlin_junit_kotlin_test_kotest_mockk_and_source_sets() {
    let tests = run(&[
        (
            "src/test/kotlin/CalcTest.kt",
            "import org.junit.jupiter.api.Test\nimport io.mockk.mockk\nimport org.mockito.kotlin.mock\n\
             class CalcTest {\n  @Test fun adds() { assertEquals(2, 1 + 1); assertTrue(true) }\n  \
             @org.junit.jupiter.params.ParameterizedTest fun more() { assertNull(x) }\n  fun helper() {}\n}\n",
        ),
        (
            "src/test/kotlin/KtTest.kt",
            "import kotlin.test.Test\nimport kotlin.test.assertEquals\n\
             class KtTest { @Test fun a() { assertEquals(1, 1); assertFailsWith<E> { f() } } }\n",
        ),
        (
            "src/test/kotlin/SpecTest.kt",
            "import io.kotest.core.spec.style.FunSpec\nimport io.kotest.matchers.shouldBe\n\
             class SpecTest : FunSpec({\n  test(\"adds\") { (1 + 1) shouldBe 2 }\n  \"plain\" { x.shouldBeTrue() }\n  test(name) {}\n})\n",
        ),
        (
            "src/androidTest/java/AppTest.kt",
            "import org.junit.Test\nclass AppTest { @Test fun launches() {} }\n",
        ),
        ("src/main/kotlin/Calc.kt", "class Calc { fun add() = 1 }\n"),
        ("src/main/kotlin/test/Helper.kt", "class Helper\n"),
    ]);
    assert_eq!(tests.test_files, 4);
    assert_eq!(count(&tests.functions, TestFramework::Junit5), 2);
    assert_eq!(count(&tests.functions, TestFramework::Junit4), 1);
    assert_eq!(count(&tests.functions, TestFramework::KotlinTest), 1);
    assert_eq!(count(&tests.functions, TestFramework::Kotest), 2);
    assert_eq!(tests.test_functions, 6);
    assert_eq!(count(&tests.assertions, Assertion::Equal), 3);
    assert_eq!(count(&tests.assertions, Assertion::Throws), 1);
    assert_eq!(count(&tests.assertions, Assertion::True), 2);
    assert_eq!(count(&tests.assertions, Assertion::Null), 1);
    assert_eq!(tests.mocking[&MockLibrary::Mockk].files, 1);
    assert_eq!(tests.mocking[&MockLibrary::Mockito].files, 1);
    assert_eq!(tests.frameworks[&TestFramework::Kotest].files, 1);
    let kotlin = tests.languages[&SourceLanguage::Kotlin];
    assert_eq!((kotlin.test_files, kotlin.production_files), (4, 2));
}

#[test]
fn a_pubspec_names_the_dart_test_packages() {
    let tests = one(
        "pubspec.yaml",
        "name: app\ndependencies:\n  flutter:\n    sdk: flutter\n  mockito: ^5.0.0\ndev_dependencies:\n  flutter_test:\n    sdk: flutter\n  test: ^1.0.0\n  integration_test:\n    sdk: flutter\n  mocktail: any\n  flutter_lints: ^3.0.0\nflutter:\n  test: nope\n",
    );
    assert_eq!(tests.frameworks[&TestFramework::FlutterTest].files, 1);
    assert_eq!(tests.frameworks[&TestFramework::DartTest].files, 1);
    assert_eq!(tests.e2e[&E2eFramework::FlutterIntegrationTest].files, 1);
    assert_eq!(tests.mocking[&MockLibrary::Mockito].files, 1);
    assert_eq!(tests.mocking[&MockLibrary::Mocktail].files, 1);
    assert_eq!(tests.test_files, 0);
}

#[test]
fn rust_test_files_are_found_by_convention() {
    for path in [
        "tests/cli.rs",
        "crates/a/tests/common/mod.rs",
        "src/engine/tests.rs",
        "src/metrics/rust_tests.rs",
        "src/order_test.rs",
    ] {
        assert_eq!(one(path, "fn f() {}\n").test_files, 1, "{path}");
    }
    for path in [
        "src/lib.rs",
        "src/testing.rs",
        "src/latest.rs",
        "benches/b.rs",
    ] {
        let tests = one(path, "fn f() {}\n");
        assert_eq!(tests.test_files, 0, "{path}");
        assert_eq!(tests.languages[&SourceLanguage::Rust].production_files, 1);
    }
}

#[test]
fn python_test_files_are_found_by_convention() {
    for path in [
        "tests/helper.py",
        "test/helper.py",
        "pkg/test_orders.py",
        "pkg/orders_test.py",
        "conftest.py",
        "src/app/conftest.py",
    ] {
        assert_eq!(one(path, "x = 1\n").test_files, 1, "{path}");
    }
    for path in [
        "pkg/orders.py",
        "pkg/latest.py",
        "pkg/testing.py",
        "src/contest.py",
    ] {
        let tests = one(path, "x = 1\n");
        assert_eq!(tests.test_files, 0, "{path}");
        assert_eq!(tests.languages[&SourceLanguage::Python].production_files, 1);
    }
}

#[test]
fn rust_test_functions_and_assertions_in_a_test_file() {
    let tests = one(
        "tests/api.rs",
        "use mockall::automock;\nuse insta::assert_snapshot;\n\
         #[test]\nfn a() { assert!(x); assert_eq!(1, 1); assert_ne!(1, 2); debug_assert!(y); }\n\
         #[tokio::test(flavor = \"multi_thread\")]\nasync fn b() { assert_snapshot!(out); std::assert_eq!(1, 1); }\n\
         #[rstest]\n#[case(1)]\nfn c(#[case] n: u8) { assert_matches!(n, 1); }\n\
         #[test]\n#[should_panic]\nfn d() { panic!(); }\n\
         #[sqlx::test]\nasync fn e() {}\n\
         fn helper() { assert!(true); }\n",
    );
    assert_eq!(tests.test_files, 1);
    assert_eq!(count(&tests.functions, TestFramework::RustTest), 3);
    assert_eq!(count(&tests.functions, TestFramework::TokioTest), 1);
    assert_eq!(count(&tests.functions, TestFramework::Rstest), 1);
    assert_eq!(tests.test_functions, 5);
    assert_eq!(count(&tests.assertions, Assertion::True), 3);
    assert_eq!(count(&tests.assertions, Assertion::Equal), 2);
    assert_eq!(count(&tests.assertions, Assertion::NotEqual), 1);
    assert_eq!(count(&tests.assertions, Assertion::Other), 2);
    assert_eq!(count(&tests.assertions, Assertion::Throws), 1);
    assert_eq!(tests.mocking[&MockLibrary::Mockall].files, 1);
    assert_eq!(tests.frameworks[&TestFramework::Insta].files, 1);
    assert_eq!(tests.frameworks[&TestFramework::RustTest].files, 1);
}

#[test]
fn an_inline_cfg_test_module_moves_its_lines_and_counts_to_tests() {
    let tests = one(
        "src/lib.rs",
        "pub fn f() -> u8 {\n    assert!(true);\n    1\n}\n\
         #[cfg(test)]\nmod tests {\n    use super::*;\n    #[test]\n    fn f_is_one() {\n        assert_eq!(f(), 1);\n    }\n}\n",
    );
    assert_eq!(tests.test_files, 0);
    assert_eq!(tests.languages[&SourceLanguage::Rust].production_files, 1);
    assert_eq!(tests.production_lines, 4);
    assert_eq!(tests.test_lines, 8);
    assert_eq!(tests.test_functions, 1);
    assert_eq!(tests.assertions_total, 1);
    assert_eq!(count(&tests.assertions, Assertion::Equal), 1);
}

#[test]
fn cfg_not_test_is_production_code() {
    let tests = one(
        "src/lib.rs",
        "#[cfg(not(test))]\nmod real {\n    pub fn f() { assert!(true); }\n}\n\
         #[cfg(all(test, unix))]\nmod unix_tests {\n    #[test]\n    fn t() { assert!(true); }\n}\n",
    );
    assert_eq!(tests.test_functions, 1);
    assert_eq!(tests.assertions_total, 1);
    assert_eq!(tests.production_lines, 4);
}

#[test]
fn macros_inside_macro_arguments_are_found() {
    let tests = one(
        "tests/prop.rs",
        "proptest! {\n    #[test]\n    fn p(x in 0..9) { assert_eq!(x, x); }\n}\n",
    );
    assert_eq!(count(&tests.assertions, Assertion::Equal), 1);
}

#[test]
fn a_cargo_toml_names_the_rust_test_crates() {
    let tests = one(
        "Cargo.toml",
        "[package]\nname = \"app\"\n[dependencies]\nserde = \"1\"\n[dev-dependencies]\nmockall = \"0.13\"\nmockito = { version = \"1\" }\ninsta = { version = \"1\", features = [\"json\"] }\nrstest = \"0.2\"\ntokio-test = \"0.4\"\n[target.'cfg(unix)'.dev-dependencies]\nrstest = \"0.2\"\n",
    );
    assert_eq!(tests.mocking[&MockLibrary::Mockall].files, 1);
    assert_eq!(tests.mocking[&MockLibrary::Mockito].files, 1);
    assert_eq!(tests.frameworks[&TestFramework::Insta].files, 1);
    assert_eq!(tests.frameworks[&TestFramework::Rstest].files, 1);
    assert_eq!(tests.frameworks[&TestFramework::TokioTest].files, 1);
    assert_eq!(tests.test_files, 0);
}

#[test]
fn pytest_functions_and_unittest_methods_are_told_apart() {
    let tests = run(&[
        (
            "tests/test_orders.py",
            "import pytest\nfrom unittest import mock\n\n\
             def test_total(mocker):\n    assert total() == 3\n    assert x is None\n    assert not y\n    assert a in b\n    assert ok\n\n\
             def test_raises():\n    def test_helper():\n        pass\n    with pytest.raises(ValueError):\n        f()\n    pytest.fail('x')\n\n\
             class TestOrder:\n    def test_a(self):\n        assert 1 != 2\n\n\
             def helper():\n    assert True\n",
        ),
        (
            "tests/test_models.py",
            "import unittest\nfrom unittest.mock import patch\n\n\
             class OrderTests(unittest.TestCase):\n    def test_a(self):\n        self.assertEqual(1, 1)\n        self.assertTrue(x)\n        self.assertIsNone(y)\n        with self.assertRaises(E):\n            f()\n        self.fail('no')\n    def helper(self):\n        pass\n",
        ),
    ]);
    assert_eq!(tests.test_files, 2);
    assert_eq!(count(&tests.functions, TestFramework::Pytest), 3);
    assert_eq!(count(&tests.functions, TestFramework::Unittest), 1);
    assert_eq!(count(&tests.assertions, Assertion::Equal), 2);
    assert_eq!(count(&tests.assertions, Assertion::NotEqual), 1);
    assert_eq!(count(&tests.assertions, Assertion::Null), 2);
    assert_eq!(count(&tests.assertions, Assertion::False), 1);
    assert_eq!(count(&tests.assertions, Assertion::Contains), 1);
    assert_eq!(count(&tests.assertions, Assertion::Throws), 2);
    assert_eq!(count(&tests.assertions, Assertion::Fail), 2);
    assert_eq!(tests.frameworks[&TestFramework::Pytest].files, 1);
    assert_eq!(tests.frameworks[&TestFramework::Unittest].files, 1);
    assert_eq!(tests.mocking[&MockLibrary::UnittestMock].files, 2);
    assert_eq!(tests.mocking[&MockLibrary::PytestMock].files, 1);
}

#[test]
fn python_manifests_name_the_test_packages() {
    let requirements = one(
        "requirements-dev.txt",
        "-r base.txt\n# mock\npytest>=7\npytest-mock==3.1\nselenium\nflask\n",
    );
    assert_eq!(requirements.frameworks[&TestFramework::Pytest].files, 1);
    assert_eq!(requirements.mocking[&MockLibrary::PytestMock].files, 1);
    assert_eq!(requirements.e2e[&E2eFramework::Selenium].files, 1);
    assert!(!requirements
        .mocking
        .contains_key(&MockLibrary::UnittestMock));
    let pyproject = one(
        "pyproject.toml",
        "[project]\nname = \"a\"\ndependencies = [\"flask\"]\n[project.optional-dependencies]\ntest = [\"pytest[extra]>=7\", \"mock\"]\n[tool.poetry.group.dev.dependencies]\nplaywright = \"^1\"\n",
    );
    assert_eq!(pyproject.frameworks[&TestFramework::Pytest].files, 1);
    assert_eq!(pyproject.mocking[&MockLibrary::UnittestMock].files, 1);
    assert_eq!(pyproject.e2e[&E2eFramework::Playwright].files, 1);
    assert_eq!(pyproject.test_files, 0);
    // Requirements files in a `requirements/` directory and pip-tools `.in`
    // inputs give the same evidence as top-level `requirements*.txt`.
    for path in ["requirements/test.txt", "requirements-dev.in"] {
        let found = one(path, "pytest>=7\npytest-mock==3.1\n");
        assert_eq!(found.frameworks[&TestFramework::Pytest].files, 1, "{path}");
        assert_eq!(found.mocking[&MockLibrary::PytestMock].files, 1, "{path}");
    }
}

#[test]
fn swift_test_files_are_found_by_convention() {
    for path in [
        "Tests/AppTests/Helper.swift",
        "AppTests/Helper.swift",
        "AppUITests/Login.swift",
        "Sources/CartTests.swift",
        "Sources/CartSpec.swift",
    ] {
        assert_eq!(one(path, "let x = 1\n").test_files, 1, "{path}");
    }
    for path in ["Sources/App/Cart.swift", "Sources/Latest.swift"] {
        let tests = one(path, "let x = 1\n");
        assert_eq!(tests.test_files, 0, "{path}");
        assert_eq!(tests.languages[&SourceLanguage::Swift].production_files, 1);
    }
}

#[test]
fn xctest_swift_testing_and_quick_are_told_apart() {
    let tests = run(&[
        (
            "Tests/AppTests/CartTests.swift",
            "import XCTest\n@testable import App\n\n\
             final class CartTests: XCTestCase {\n\
             func testTotal() {\n XCTAssertEqual(1, 1)\n XCTAssertNil(x)\n XCTAssertNotNil(y)\n XCTAssertTrue(z)\n XCTAssertGreaterThan(1, 0)\n XCTAssertThrowsError(try f())\n XCTFail(\"no\")\n func testLocal() {}\n}\n\
             func testWithArgument(a: Int) {}\n\
             func helper() {}\n}\n\
             func testOutsideAType() {}\n",
        ),
        (
            "Tests/AppTests/Modern.swift",
            "import Testing\n\n@Test func adds() { #expect(1 == 1)\n #require(x) }\n\
             @Suite struct S { @Test(\"named\") func b() {} func helper() {} }\n",
        ),
        (
            "Tests/AppTests/CartSpec.swift",
            "import Quick\nimport Nimble\nclass CartSpec: QuickSpec { override func spec() {\n\
             describe(\"cart\") { it(\"adds\") { expect(1).to(equal(1)) } }\n} }\n",
        ),
        (
            "AppUITests/Login.swift",
            "import XCTest\nfinal class L: XCTestCase { func testLogin() { let app = XCUIApplication()\n app.launch() } }\n",
        ),
    ]);
    assert_eq!(tests.test_files, 4);
    assert_eq!(count(&tests.functions, TestFramework::Xctest), 2);
    assert_eq!(count(&tests.functions, TestFramework::SwiftTesting), 2);
    assert_eq!(count(&tests.functions, TestFramework::Quick), 1);
    assert_eq!(count(&tests.assertions, Assertion::Equal), 1);
    assert_eq!(count(&tests.assertions, Assertion::Null), 1);
    assert_eq!(count(&tests.assertions, Assertion::NotNull), 1);
    assert_eq!(count(&tests.assertions, Assertion::True), 1);
    assert_eq!(count(&tests.assertions, Assertion::Other), 1);
    assert_eq!(count(&tests.assertions, Assertion::Throws), 1);
    assert_eq!(count(&tests.assertions, Assertion::Fail), 1);
    assert_eq!(count(&tests.assertions, Assertion::Fluent), 3);
    assert_eq!(tests.frameworks[&TestFramework::Xctest].files, 2);
    assert_eq!(tests.frameworks[&TestFramework::SwiftTesting].files, 1);
    assert_eq!(tests.frameworks[&TestFramework::Quick].files, 1);
    assert_eq!(tests.e2e[&E2eFramework::Xcuitest].files, 1);
}

#[test]
fn skipped_focused_and_assertionless_tests_are_counted_per_framework() {
    let files = [
        (
            "src/test/java/ATest.java",
            "import org.junit.jupiter.api.Disabled;\nimport org.junit.jupiter.api.Test;\n\
             class ATest {\n  @Disabled @Test void skipped() {}\n  @Test void noAssert() {}\n\
             \x20 @Test void ok() { assertEquals(1, 1); }\n}\n",
        ),
        (
            "OrdersTests.cs",
            "using Xunit;\npublic class OrderTests {\n\
             \x20 [Fact(Skip = \"later\")] public void Skipped() {}\n\
             \x20 [Fact] public void NoAssert() {}\n\
             \x20 [Fact] public void Ok() { Assert.Equal(1, 1); }\n}\n",
        ),
        (
            "src/a.test.js",
            "test.skip('a', () => {});\nit.only('b', () => { expect(1).toBe(1); });\n\
             it('c', () => {});\nit('d', () => { expect(1).toBe(1); });\n",
        ),
        (
            "test/a_test.dart",
            "import 'package:test/test.dart';\nvoid main() {\n  test('a', () {}, skip: true);\n\
             \x20 test('b', () {});\n  test('c', () { expect(1, 1); });\n}\n",
        ),
        (
            "tests/OrderTest.php",
            "<?php\nuse PHPUnit\\Framework\\TestCase;\nclass OrderTest extends TestCase {\n\
             \x20 public function testSkipped() { $this->markTestSkipped(); }\n\
             \x20 public function testNoAssert() {}\n\
             \x20 public function testOk() { $this->assertEquals(1, 1); }\n}\n",
        ),
        (
            "tests/test_a.py",
            "import pytest\n\n@pytest.mark.skip\ndef test_a():\n    pass\n\n\
             def test_b():\n    pass\n\ndef test_c():\n    assert 1 == 1\n",
        ),
        (
            "tests/a_test.rs",
            "#[test]\n#[ignore]\nfn skipped() {}\n\n#[test]\nfn no_assert() {}\n\n\
             #[test]\nfn ok() {\n    assert_eq!(1, 1);\n}\n",
        ),
        (
            "src/test/kotlin/ATest.kt",
            "import org.junit.jupiter.api.Disabled\nimport org.junit.jupiter.api.Test\nclass ATest {\n\
             \x20 @Disabled @Test fun skipped() {}\n  @Test fun noAssert() {}\n\
             \x20 @Test fun ok() { assertEquals(1, 1) }\n}\n",
        ),
        (
            "Tests/OrderTests.swift",
            "import XCTest\nfinal class OrderTests: XCTestCase {\n\
             \x20 func testSkipped() throws { throw XCTSkip(\"no\") }\n\
             \x20 func testNoAssert() {}\n  func testOk() { XCTAssertEqual(1, 1) }\n}\n",
        ),
    ];
    let tests = run(&files);
    assert_eq!(tests.skipped_tests, 9, "one skipped per framework file");
    assert_eq!(tests.focused_tests, 1, "it.only in JS");
    assert_eq!(
        tests.tests_without_assertions, 9,
        "one assertionless per framework file"
    );
}

#[test]
fn a_test_file_without_a_test_is_told_apart() {
    let tests = run(&[
        ("tests/a.test.ts", "it('a', () => {});\n"),
        ("tests/support.ts", "export const a = 1;\n"),
        ("tests/scripts/check.py", "print(1)\n"),
        ("src/a.ts", "export const a = 1;\n"),
    ]);
    assert_eq!(tests.test_files, 3);
    assert_eq!(tests.test_files_without_tests, 2);
    let language = |key| tests.languages[&key].test_files_without_tests;
    assert_eq!(language(SourceLanguage::Typescript), 1);
    assert_eq!(language(SourceLanguage::Python), 1);
}

#[test]
fn js_skips_decided_by_a_condition_are_told_from_plain_skips() {
    let case = |source: &str| {
        let tests = one("a.test.ts", source);
        (
            tests.test_functions,
            tests.skipped_tests,
            tests.conditional_skips,
            tests.conditionally_skipped_tests,
        )
    };
    assert_eq!(case("it.skipIf(!ready)('a', () => {});\n"), (1, 0, 1, 1));
    assert_eq!(
        case("describe.runIf(ready)('s', () => { it('a', () => {}); it.skip('b', () => {}); });\n"),
        (2, 1, 1, 1)
    );
    assert_eq!(
        case("const dbIt = hasDb ? it : it.skip;\ndbIt('a', () => {});\nit('b', () => {});\n"),
        (2, 0, 1, 1)
    );
    assert_eq!(
        case(
            "const suite = has() ? describe : describe.skip;\nsuite('s', () => { it('a', f); });\n"
        ),
        (1, 0, 1, 1)
    );
    assert_eq!(
        case("if (!ready) { it.skip('a', () => {}); }\n"),
        (1, 0, 1, 1)
    );
    assert_eq!(
        case("test('a', { skip: !ready }, () => {});\ntest('b', { skip: true }, () => {});\n"),
        (2, 1, 1, 1)
    );
    // Playwright, inside a test.
    assert_eq!(
        case("test('a', () => { test.skip(browser === 'x', 'no'); });\n"),
        (1, 0, 1, 0)
    );
    // A helper that other files call.
    assert_eq!(
        case("export const dbSuite = (name, fn) => describe.skipIf(!has())(name, fn);\n"),
        (0, 0, 1, 0)
    );
    // Nothing here is a condition on a test.
    assert_eq!(
        case("describe.skip('s', () => { it('a', () => {}); });\nlist.skipIf(x);\nconst a = b ? c : d;\n"),
        (1, 1, 0, 0)
    );
}

#[test]
fn python_skipif_is_a_condition_and_skip_is_not() {
    let tests = one(
        "tests/test_a.py",
        "import pytest\n@pytest.mark.skipif(True, reason='x')\ndef test_a():\n    assert 1\n\
         @pytest.mark.skip\ndef test_b():\n    assert 1\n\
         @unittest.skipUnless(x, 'y')\nclass TestC:\n    def test_c(self):\n        assert 1\n\
         def test_d():\n    assert 1\n",
    );
    assert_eq!(tests.test_functions, 4);
    assert_eq!(tests.skipped_tests, 1);
    assert_eq!(tests.conditional_skips, 2);
    assert_eq!(tests.conditionally_skipped_tests, 2);
    let module = one(
        "tests/test_a.py",
        "pytestmark = pytest.mark.skipif(not x, reason='y')\ndef test_a():\n    assert 1\n",
    );
    assert_eq!(module.conditional_skips, 1);
    assert_eq!(module.conditionally_skipped_tests, 1);
}

#[test]
fn only_the_scripts_of_a_component_are_source_lines() {
    let tests = one(
        "src/A.vue",
        "<script setup lang=\"ts\">\nconst a = 1\nconst b = 2\n</script>\n<template>\n<p>a</p>\n</template>\n",
    );
    assert_eq!(
        tests.languages[&SourceLanguage::Typescript].production_lines,
        2
    );
}
