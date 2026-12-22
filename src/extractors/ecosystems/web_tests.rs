use super::{js, php};
use crate::report::{
    JsCount as JC, JsHook as JH, JsIndicator as JI, JsModule as JM, PhpCount as PC,
    PhpIndicator as PI, PhpRemovedApi as PR, PhpSuperglobal as PS,
};

#[test]
fn react_classes_function_components_and_hooks_are_counted_by_content() {
    let f = js::read_for_test(
        "src/App.jsx",
        "import React, { Component as Base, useState } from 'react';\n\
         import { PureComponent } from 'other-lib';\n\
         class A extends React.Component { render() { return <div/>; } }\n\
         class B extends Base {}\n\
         class C extends PureComponent {}\n\
         class D extends Component {}\n\
         function Header() { return <h1/>; }\n\
         const Footer = () => (<footer/>);\n\
         const Memo = React.memo(function Memo() { return <i/>; });\n\
         const Maybe = ({ a }) => a ? <b/> : null;\n\
         function helper() { return <i/>; }\n\
         function Plain() { return 1; }\n\
         const NotJsx = () => { const f = () => <u/>; return 2; };\n\
         function W() {\n  const [a, setA] = useState(0);\n  React.useEffect(() => {}, []);\n  \
         useReducer(r, 1); useCallback(f, []); useMemo(f, []); useRef(); useContext(X);\n  \
         useAcmePayroll(); useLayoutEffect(f); user(); use(); useless(); this.useThing();\n  \
         // useState() in a comment\n  const s = 'useState()';\n  return <w/>;\n}\n",
    );
    assert_eq!(f.base.counts[&JC::ClassComponents], 2);
    // Header, Footer, Memo, Maybe, W.
    assert_eq!(f.base.counts[&JC::FunctionComponents], 5);
    let h = &f.base.annotations;
    assert_eq!(h[&JH::UseState], 1);
    assert_eq!(h[&JH::UseEffect], 1);
    for hook in [
        JH::UseReducer,
        JH::UseCallback,
        JH::UseMemo,
        JH::UseRef,
        JH::UseContext,
    ] {
        assert_eq!(h[&hook], 1, "{hook:?}");
    }
    assert_eq!(h[&JH::Custom], 2);
    assert_eq!(f.base.counts[&JC::JsFiles], 1);
    assert!(!f.base.counts.contains_key(&JC::TsFiles));
}

#[test]
fn modules_are_decided_by_package_not_by_prefix() {
    let f = js::read_for_test(
        "a.js",
        "import r from 'react-dom/client';\nimport n from 'react-native';\n\
         import s from 'reactstrap';\nimport q from '@tanstack/react-query/build';\n\
         import t from '@tanstack/other';\nimport x from 'redux-saga';\nimport y from 'redux';\n\
         import z from './react';\nconst j = require('jquery');\nconst m = require('mobx-react');\n\
         const dyn = require(name);\n// import 'vue'\nconst v = \"require('vue')\";\n",
    );
    let i = &f.base.indicators;
    assert_eq!(i[&JI::React], 1);
    assert_eq!(i[&JI::ReactQuery], 1);
    assert_eq!(i[&JI::Redux], 1);
    assert_eq!(i[&JI::Jquery], 1);
    assert_eq!(i[&JI::Mobx], 1);
    assert_eq!(i.len(), 5);
    assert_eq!(f.base.namespaces[&JM::Esm], 1);
    assert_eq!(f.base.namespaces[&JM::Commonjs], 1);
}

#[test]
fn commonjs_is_require_or_exports_and_esm_is_import_or_export() {
    let cjs = js::read_for_test("a.js", "module.exports = { a: 1 };\n");
    assert_eq!(cjs.base.namespaces[&JM::Commonjs], 1);
    assert!(!cjs.base.namespaces.contains_key(&JM::Esm));
    let cjs2 = js::read_for_test("a.js", "exports.run = function () {};\n");
    assert_eq!(cjs2.base.namespaces[&JM::Commonjs], 1);
    let esm = js::read_for_test("a.mjs", "export const a = 1;\n");
    assert_eq!(esm.base.namespaces[&JM::Esm], 1);
    let none = js::read_for_test(
        "a.js",
        "const a = 1; // module.exports = 1\nconst s = 'exports.x = 1';\n",
    );
    assert!(none.base.namespaces.is_empty());
}

#[test]
fn jquery_is_dollar_and_jquery_calls_not_names_in_comments_or_strings() {
    let f = js::read_for_test(
        "a.js",
        "$(function () { $('#a').hide(); });\njQuery.ajax({});\n$.get('/x');\n\
         // $('#b')\nvar s = \"$('#c')\";\nvar $el = 1; $el.show();\n",
    );
    assert_eq!(f.base.indicators[&JI::Jquery], 4);
    let html = js::read_for_test(
        "index.html",
        "<script src=\"js/jquery-3.6.0.min.js\"></script>\n<script src='jquery.js?x=1'></script>\n\
         <script src=\"/vendor/jquery-ui.js\"></script>\n<script src=\"jquerymobile.js\"></script>\n\
         <script src=\"app.js\"></script>\n<!-- <script src=\"jquery.js\"></script> -->\n\
         <script>var jquery = 1;</script>\n",
    );
    assert_eq!(html.base.indicators[&JI::Jquery], 3);
    assert!(!html.base.source);
}

#[test]
fn typescript_counts_any_types_and_ts_files() {
    let f = js::read_for_test(
        "src/a.ts",
        "let a: any = 1;\nlet b = x as any;\nlet c = <any>y;\nlet d: any[] = [];\n\
         let e: Array<any> = [];\nlet f: string = 'any'; // any\ntype G = unknown;\n",
    );
    assert_eq!(f.base.counts[&JC::AnyTypes], 5);
    assert_eq!(f.base.counts[&JC::TsFiles], 1);
    let tsx = js::read_for_test("src/a.tsx", "const A = (p: any) => <div/>;\n");
    assert_eq!(tsx.base.counts[&JC::AnyTypes], 1);
    assert_eq!(tsx.base.counts[&JC::FunctionComponents], 1);
}

#[test]
fn package_json_gives_build_tools_and_the_react_major() {
    let f = js::read_for_test(
        "package.json",
        r#"{"dependencies":{"react":"^18.2.0","react-scripts":"5.0.1","next-auth":"1"},
            "devDependencies":{"webpack":"5","vite":"^5","webpack-cli":"5","gulp-sass":"1"}}"#,
    );
    let i = &f.base.indicators;
    for tool in [JI::Cra, JI::Webpack, JI::Vite] {
        assert_eq!(i[&tool], 1, "{tool:?}");
    }
    assert_eq!(i.len(), 3);
    assert!(!f.base.source);
    for (range, major) in [
        ("^18.2.0", Some(18)),
        ("~17", Some(17)),
        (">=16.8 <19", Some(16)),
        ("v15.x", Some(15)),
        ("latest", None),
        ("*", None),
        ("workspace:*", None),
        ("npm:preact@10", None),
        ("1234", None),
        ("github:a/b", None),
    ] {
        let text = format!("{{\"dependencies\":{{\"react\":\"{range}\"}}}}");
        let f = js::read_for_test("package.json", &text);
        assert_eq!(f.react_major, major, "{range}");
    }
    let peer = js::read_for_test("package.json", r#"{"peerDependencies":{"react":">=17"}}"#);
    assert_eq!(peer.react_major, Some(17));
    assert!(js::read_for_test("package.json", "not json").is_empty());
}

#[test]
fn build_tool_config_files_are_decided_by_stem() {
    for (name, tool) in [
        ("vite.config.ts", Some(JI::Vite)),
        ("webpack.config.js", Some(JI::Webpack)),
        ("webpack.config.prod.js", Some(JI::Webpack)),
        ("next.config.mjs", Some(JI::Next)),
        ("rollup.config.js", Some(JI::Rollup)),
        ("gulpfile.js", Some(JI::Gulp)),
        ("Gruntfile.js", Some(JI::Grunt)),
        ("webpack.common.js", None),
        ("vite.configuration.js", None),
        ("gulpfiles.js", None),
    ] {
        let f = js::read_for_test(name, "");
        assert_eq!(f.base.indicators.keys().next().copied(), tool, "{name}");
    }
    let parcel = js::read_for_test(".parcelrc", "{}");
    assert!(parcel.base.indicators.contains_key(&JI::Parcel));
}

#[test]
fn angular_and_backbone_markers() {
    let f = js::read_for_test(
        "a.js",
        "import angular from 'angular';\nangular.module('app', []);\nimport Backbone from 'backbone';\nimport V from 'vue';\n",
    );
    assert_eq!(f.base.indicators[&JI::Angularjs], 2);
    assert_eq!(f.base.indicators[&JI::Backbone], 1);
    assert_eq!(f.base.indicators[&JI::Vue], 1);
}

#[test]
fn php_frameworks_come_from_uses_bases_files_and_calls() {
    let cases: &[(&str, &str, PI)] = &[
        ("a.php", "<?php use Illuminate\\Support\\Str;", PI::Laravel),
        ("artisan", "#!/usr/bin/env php\n<?php", PI::Laravel),
        (
            "a.php",
            "<?php use Symfony\\Component\\Console\\Command;",
            PI::Symfony,
        ),
        ("bin/console", "<?php", PI::Symfony),
        (
            "a.php",
            "<?php use CodeIgniter\\Controller;",
            PI::Codeigniter,
        ),
        (
            "a.php",
            "<?php class A extends CI_Controller {}",
            PI::Codeigniter,
        ),
        ("a.php", "<?php use Cake\\ORM\\Table;", PI::Cakephp),
        (
            "a.php",
            "<?php App::uses('AppModel', 'Model');",
            PI::Cakephp,
        ),
        ("a.php", "<?php use Zend\\Db\\Sql;", PI::Laminas),
        ("a.php", "<?php use Laminas\\Mvc\\X;", PI::Laminas),
        (
            "a.php",
            "<?php class A extends Zend_Controller_Action {}",
            PI::Laminas,
        ),
        ("a.php", "<?php use yii\\web\\Controller;", PI::Yii),
        ("a.php", "<?php Yii::app()->run();", PI::Yii),
        ("wp-config.php", "<?php", PI::Wordpress),
        (
            "a.php",
            "<?php add_action('init', 'f'); add_filter('x', 'y');",
            PI::Wordpress,
        ),
    ];
    for (path, text, expected) in cases {
        let f = php::read_for_test(path, text);
        assert!(f.indicators.contains_key(expected), "{path}: {text}");
        assert_eq!(f.indicators.len(), 1, "{path}: {text}");
    }
    let none = php::read_for_test(
        "a.php",
        "<?php namespace App\\Illuminate; use Acme\\Symfony\\X; use Illuminated\\Y;\n\
         // use Illuminate\\A;\n$s = 'use Symfony\\B;'; class A extends Controller {}",
    );
    assert!(none.indicators.is_empty());
    assert!(php::read_for_test("docs/console", "x")
        .indicators
        .is_empty());
}

#[test]
fn php_group_and_multiple_uses_count_each_clause() {
    let f = php::read_for_test(
        "a.php",
        "<?php use Illuminate\\{A, B}; use Foo\\X, Symfony\\Y; use function Cake\\f;",
    );
    assert_eq!(f.indicators[&PI::Laravel], 1);
    assert_eq!(f.indicators[&PI::Symfony], 1);
    assert_eq!(f.indicators[&PI::Cakephp], 1);
}

#[test]
fn php_removed_apis_use_exact_tables_and_skip_own_declarations() {
    let f = php::read_for_test(
        "a.php",
        "<?php mysql_connect(); \\mysql_query(); mysql_fetch_assoc($r); mysqli_query(); mysql_made_up();\n\
         ereg('a', $b); eregi_replace(1, 2, 3); split(',', $s); spliti(',', $s); each($a);\n\
         create_function('', ''); mcrypt_encrypt(); mdecrypt_generic(); mcryptfoo(); get_magic_quotes_gpc();\n\
         $o->split(); Foo\\split(); $o->each(); echo 'mysql_query()'; // ereg()\n\
         function_exists('mysql_close'); Other::each();",
    );
    let r = &f.annotations;
    assert_eq!(r[&PR::Mysql], 3);
    assert_eq!(r[&PR::Ereg], 2);
    assert_eq!(r[&PR::Split], 2);
    assert_eq!(r[&PR::Each], 1);
    assert_eq!(r[&PR::CreateFunction], 1);
    assert_eq!(r[&PR::Mcrypt], 2);
    assert_eq!(r[&PR::MagicQuotes], 1);
    let own = php::read_for_test("a.php", "<?php function split($a) {} split(1); each(1);");
    assert!(!own.annotations.contains_key(&PR::Split));
    assert_eq!(own.annotations[&PR::Each], 1);
}

#[test]
fn php_superglobals_counts_and_tags() {
    let f = php::read_for_test(
        "a.php",
        "<?php\n$a = $_GET['a'] . $_POST['b'] . $_REQUEST['c'] . $_COOKIE['d'] . $_SESSION['e'] . $_SERVER['f'] . $_FILES['g'] . $_ENV['h'] . $GLOBALS['i'];\n\
         $b = $_GET['x']; $c = \"v $_GET[y]\"; $_get = 1; $_GETTER = 2; $x = '$_POST'; // $_POST\n\
         function f() { global $a, $b; global $c; eval('1;'); include $file; require_once 'a.php'; \
         include __DIR__ . '/b.php'; require(\"x/$y.php\"); include_once dirname(__FILE__) . $z; }\n\
         class K { function m() {} function n() {} } interface I { function q(); } trait T {} enum E {}\n\
         function g() {} $cl = function () {}; $ar = fn() => 1;\n?>\n<? echo 1; ?>\n<?= 2 ?>\n",
    );
    let s = &f.namespaces;
    assert_eq!(s[&PS::Get], 3);
    for sg in [
        PS::Post,
        PS::Request,
        PS::Cookie,
        PS::Session,
        PS::Server,
        PS::Files,
        PS::Env,
        PS::Globals,
    ] {
        assert_eq!(s[&sg], 1, "{sg:?}");
    }
    let c = &f.counts;
    assert_eq!(c[&PC::GlobalStatements], 2);
    assert_eq!(c[&PC::Eval], 1);
    assert_eq!(c[&PC::DynamicIncludes], 3);
    assert_eq!(c[&PC::ProceduralFunctions], 2);
    assert_eq!(c[&PC::Methods], 3);
    assert_eq!(c[&PC::Types], 4);
    assert_eq!(c[&PC::ShortOpenTags], 1);
    assert!(f.source);
}

#[test]
fn a_dollar_the_file_binds_itself_is_not_jquery() {
    let jquery = |source: &str| {
        js::read_for_test("a.js", source)
            .base
            .indicators
            .get(&JI::Jquery)
            .copied()
    };
    for source in [
        "const $ = (s, root = document) => root.querySelector(s);\n$('#a').hidden = true;\n",
        "function $(id) { return document.getElementById(id); }\n$('a');\n",
        "import { $ } from 'bun';\nawait $('ls');\n",
        "import { load as $ } from 'cheerio';\n$('a');\n",
        "const $ = cheerio.load(html);\n$('a').text();\n",
        "function read($) { return $('a').text(); }\n",
    ] {
        assert_eq!(jquery(source), None, "{source}");
    }
    for (source, n) in [
        ("$('#a').hide();\n", 1),
        ("import $ from 'jquery';\n$('#a').hide();\n", 2),
        ("(function ($) { $('#a').hide(); })(jQuery);\n", 1),
        ("const $ = window.jQuery;\n$('#a');\n", 1),
    ] {
        assert_eq!(jquery(source), Some(n), "{source}");
    }
}

#[test]
fn a_component_shows_what_its_scripts_import() {
    let f = js::read_for_test(
        "src/A.vue",
        "<script setup lang=\"ts\">\nimport { ref } from 'vue'\nconst a: any = ref(1)\n</script>\n",
    );
    assert_eq!(f.base.indicators[&JI::Vue], 1);
    assert_eq!(f.base.counts[&JC::AnyTypes], 1);
    assert_eq!(f.base.counts[&JC::ComponentFiles], 1);
    assert!(!f.base.source);
}
