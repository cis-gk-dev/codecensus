//! The Python part of the `ecosystems` section, in the shape the other
//! languages have: `indicators` and `counts`. Every key is a closed enum; the
//! numbers are counts.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

use super::ecosystems::Tally;

/// Python facts. Every map key comes from a fixed vocabulary.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct PythonFacts {
    /// First-party `.py`, `.pyw` and `.pyi` files read.
    pub source_files: u64,
    /// Frameworks and libraries found. Key is the indicator; value is the
    /// files that show it and the evidence count.
    pub indicators: BTreeMap<PythonIndicator, Tally>,
    /// Counts of declarations and legacy constructs.
    pub counts: BTreeMap<PythonCount, u64>,
}

/// A Python framework or library. It is recognized from the top-level module
/// of an `import` or `from ... import` statement, and from the distribution
/// names in `pyproject.toml`, `requirements*.txt`, `setup.cfg` and `Pipfile`,
/// by exact name, never by prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PythonIndicator {
    /// `django`.
    Django,
    /// `rest_framework` (`djangorestframework`).
    DjangoRestFramework,
    /// `flask`.
    Flask,
    /// `fastapi`.
    Fastapi,
    /// `starlette`.
    Starlette,
    /// `tornado`.
    Tornado,
    /// `aiohttp`.
    Aiohttp,
    /// `pyramid`.
    Pyramid,
    /// `pandas`.
    Pandas,
    /// `numpy`.
    Numpy,
    /// `scipy`.
    Scipy,
    /// `sklearn` (`scikit-learn`).
    ScikitLearn,
    /// `tensorflow`, `keras`.
    Tensorflow,
    /// `torch` (`pytorch`).
    Pytorch,
    /// `matplotlib`.
    Matplotlib,
    /// `celery`.
    Celery,
    /// `airflow` (`apache-airflow`).
    Airflow,
    /// `sqlalchemy`.
    Sqlalchemy,
    /// `pydantic`.
    Pydantic,
    /// `requests`.
    Requests,
    /// `boto3`, `botocore`.
    Boto3,
    /// `scrapy`.
    Scrapy,
    /// `click`.
    Click,
    /// `gevent`.
    Gevent,
    /// `six` or `future`: Python 2 and 3 compatibility layers.
    Python2Compat,
}

/// A countable Python construct.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PythonCount {
    /// Class definitions.
    Types,
    /// `async def` functions and methods.
    AsyncFunctions,
    /// `await` expressions.
    Awaits,
    /// Decorator applications.
    Decorators,
    /// `from m import *` statements.
    WildcardImports,
    /// `from __future__ import ...` statements.
    FutureImports,
    /// Python 2 `print` and `exec` statements.
    Python2Statements,
    /// Calls to the built-in `eval` and `exec`.
    DynamicEvals,
    /// `# type: ignore` comments.
    TypeIgnoreComments,
}
