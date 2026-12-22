//! The JS/React and PHP parts of the `ecosystems` section, in the shape the
//! Java and C# parts have: `indicators`, a map of named uses (`hooks`,
//! `removed_apis`), a map of families (`modules`, `superglobals`) and `counts`.
//! Every key is a closed enum; the numbers are counts.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

use super::ecosystems::Tally;

/// JavaScript and TypeScript facts. Every map key but `react_majors` comes from
/// a fixed vocabulary.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct JsFacts {
    /// First-party JavaScript and TypeScript source files read (`js_files` plus
    /// `ts_files`).
    pub source_files: u64,
    /// Libraries, frameworks and build tools found. Key is the indicator;
    /// value is the files that show it and the evidence count.
    pub indicators: BTreeMap<JsIndicator, Tally>,
    /// Calls of `useX(...)` or `React.useX(...)` with an uppercase `X`, by
    /// name from a fixed list. Other such names count under `custom`. A hook
    /// called through another object (`RR.useSelector()`) is not counted.
    pub hooks: BTreeMap<JsHook, u64>,
    /// Files by module system. A file that has both counts in both.
    pub modules: BTreeMap<JsModule, u64>,
    /// Files by extension family and counts of components and `any` types.
    pub counts: BTreeMap<JsCount, u64>,
    /// The major version a `package.json` declares for `react`, and how many
    /// `package.json` files declare it. The key is a number of at most three
    /// digits read from the version range; nothing else of the range is kept.
    pub react_majors: BTreeMap<u16, u64>,
}

/// PHP facts. Every map key comes from a fixed vocabulary.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct PhpFacts {
    /// First-party PHP source files read.
    pub source_files: u64,
    /// Frameworks and CMSs found. Key is the indicator; value is the files that
    /// show it and the evidence count.
    pub indicators: BTreeMap<PhpIndicator, Tally>,
    /// Calls of a removed or deprecated function, by family.
    pub removed_apis: BTreeMap<PhpRemovedApi, u64>,
    /// Uses of a superglobal, reads and writes.
    pub superglobals: BTreeMap<PhpSuperglobal, u64>,
    /// Counts of declarations, `eval`, dynamic includes and other constructs.
    pub counts: BTreeMap<PhpCount, u64>,
}

/// A JS library, framework or build tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JsIndicator {
    /// An import or `require` of `react`, `react-dom` or a subpath of them
    /// (`react/jsx-runtime`). `react-native` and `reactstrap` do not count.
    React,
    /// An import or `require` of `redux` or `react-redux`.
    Redux,
    /// `@reduxjs/toolkit`.
    ReduxToolkit,
    /// `mobx`, `mobx-react`, `mobx-react-lite`.
    Mobx,
    /// An `import` statement or `require(...)` call of `zustand` or a subpath
    /// of it. A dynamic `import('zustand')` is not counted.
    Zustand,
    /// An `import` statement or `require(...)` call of `recoil` or a subpath
    /// of it. A dynamic `import('recoil')` is not counted.
    Recoil,
    /// An `import` statement or `require(...)` call of `jotai` or a subpath of
    /// it. A dynamic `import('jotai')` is not counted.
    Jotai,
    /// `react-query`, `@tanstack/react-query`.
    ReactQuery,
    /// `@apollo/client`, `apollo-client`, `react-apollo`, `@apollo/react-hooks`.
    Apollo,
    /// An import or `require` of `jquery`, a call of `$(...)`, `jQuery(...)`,
    /// `$.x(...)` or `jQuery.x(...)`, or a `<script src>` of a file named
    /// `jquery`, `jquery.*` or `jquery-*`. A `$` the file declares, or imports
    /// from another module, is not jQuery; one that is only a parameter counts
    /// when the file also names `jQuery`.
    Jquery,
    /// An import or `require` of `angular`, or a call of `angular.module(...)`.
    Angularjs,
    /// An import or `require` of `backbone`.
    Backbone,
    /// An import or `require` of `vue`.
    Vue,
    /// `react-scripts` in a `package.json`.
    Cra,
    /// `webpack` in a `package.json`, or a `webpack.config.*` file.
    Webpack,
    /// `vite` in a `package.json`, or a `vite.config.*` file.
    Vite,
    /// `next` in a `package.json`, or a `next.config.*` file.
    Next,
    /// `parcel` or `parcel-bundler` in a `package.json`, or a `.parcelrc`.
    Parcel,
    /// `rollup` in a `package.json`, or a `rollup.config.*` file.
    Rollup,
    /// `gulp` in a `package.json`, or a `gulpfile.*`.
    Gulp,
    /// `grunt` in a `package.json`, or a `Gruntfile.*`.
    Grunt,
}

/// The hooks counted by name: a call of `useX(...)` or `React.useX(...)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JsHook {
    /// `useState`.
    UseState,
    /// `useEffect`.
    UseEffect,
    /// `useContext`.
    UseContext,
    /// `useReducer`.
    UseReducer,
    /// `useMemo`.
    UseMemo,
    /// `useCallback`.
    UseCallback,
    /// `useRef`.
    UseRef,
    /// Any other `use` followed by an uppercase letter (`useLayoutEffect`
    /// included). The name is never emitted.
    Custom,
}

/// A JavaScript module system, told apart by the statements a file contains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JsModule {
    /// A file with an `import` or `export` statement.
    Esm,
    /// A file with `require("...")`, `module.exports` or `exports.x =`.
    Commonjs,
}

/// A count of JavaScript and TypeScript files, components or `any` types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JsCount {
    /// `.js`, `.jsx`, `.mjs` and `.cjs` files.
    JsFiles,
    /// `.ts`, `.tsx`, `.mts` and `.cts` files (`.d.ts` included).
    TsFiles,
    /// Vue, Svelte, Astro and HTML files with script that is read. They are not
    /// in `source_files`.
    ComponentFiles,
    /// Classes that extend `React.Component`, `React.PureComponent`, or
    /// `Component` or `PureComponent` imported from `react`.
    ClassComponents,
    /// Functions and arrow functions with a capitalized name that return JSX
    /// (also inside `React.memo` and `React.forwardRef`).
    FunctionComponents,
    /// Every `any` type: `: any`, `as any`, `<any>`, `any[]`, `Array<any>`.
    AnyTypes,
}

/// A PHP framework or CMS. A tree that shows none has no entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PhpIndicator {
    /// A file named `artisan`, or a `use` of `Illuminate\...`.
    Laravel,
    /// A `bin/console` file, or a `use` of `Symfony\...`.
    Symfony,
    /// A `use` of `CodeIgniter\...`, or a class that extends `CI_Controller`,
    /// `CI_Model` or `CI_Loader`.
    Codeigniter,
    /// A `use` of `Cake\...`, or an `App::uses(...)` call.
    Cakephp,
    /// A `use` of `Zend\...` or `Laminas\...`, or a class that extends a
    /// `Zend_*` class.
    Laminas,
    /// A `use` of `yii\...`, or a `Yii::...` call.
    Yii,
    /// A `wp-config.php` file, or a call of `add_action`, `add_filter`,
    /// `do_action`, `apply_filters`, `add_shortcode`, `register_activation_hook`,
    /// `register_deactivation_hook`, `wp_enqueue_script` or `wp_enqueue_style`.
    Wordpress,
}

/// Removed or deprecated functions, in families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PhpRemovedApi {
    /// The `mysql_*` extension, from a fixed list (`mysqli_*` is not on it).
    Mysql,
    /// `ereg`, `eregi`, `ereg_replace`, `eregi_replace`.
    Ereg,
    /// `split` and `spliti`.
    Split,
    /// `each()`.
    Each,
    /// `create_function()`.
    CreateFunction,
    /// The `mcrypt_*` extension and `mdecrypt_generic`, from a fixed list.
    Mcrypt,
    /// `get_magic_quotes_gpc`, `get_magic_quotes_runtime`,
    /// `set_magic_quotes_runtime`, `magic_quotes_runtime`.
    MagicQuotes,
}

/// A PHP superglobal variable. Each name counts the uses of that variable,
/// reads and writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PhpSuperglobal {
    /// `$_GET`.
    Get,
    /// `$_POST`.
    Post,
    /// `$_REQUEST`.
    Request,
    /// `$_COOKIE`.
    Cookie,
    /// `$_SESSION`.
    Session,
    /// `$_SERVER`.
    Server,
    /// `$_FILES`.
    Files,
    /// `$_ENV`.
    Env,
    /// `$GLOBALS`.
    Globals,
}

/// A count of PHP declarations and constructs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PhpCount {
    /// Named `function` declarations outside any class (a function declared
    /// inside another function counts). Closures do not.
    ProceduralFunctions,
    /// Method declarations of classes, interfaces, traits and enums.
    Methods,
    /// Classes, interfaces, traits and enums.
    Types,
    /// `eval` constructs.
    Eval,
    /// `include`, `include_once`, `require` and `require_once` whose argument
    /// is not a string literal without interpolation (the graph's rule for an
    /// `unresolved` computed path).
    DynamicIncludes,
    /// `<?` open tags (not `<?php` or `<?=`).
    ShortOpenTags,
    /// `global $x;` statements.
    GlobalStatements,
}
