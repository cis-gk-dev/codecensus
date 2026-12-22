//! Report types for machine learning: model files and frameworks.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

use super::Tally;

/// Machine learning in the tree: model files kept in it, and frameworks that
/// source imports or a manifest declares.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct MachineLearningFacts {
    /// Count of model files that are neither vendored nor matched by a
    /// `.gitignore`. The sum of `files` in `formats`. Zero means none was found.
    pub model_files: u64,
    /// Size in bytes of those files on disk. A Git LFS pointer counts its own
    /// size, not that of the model.
    pub model_bytes: u64,
    /// Model files by format (`onnx`, `safetensors`, `gguf`, `ggml`,
    /// `pytorch`, `tensorflow`, `tflite`, `keras`, `core_ml`), read from the
    /// file name. Files the scan does not read (binary, oversized) count. A
    /// `.pt`, `.pth` or `.ckpt` file counts only when it is not text. A Core ML
    /// `.mlpackage` or `.mlmodelc` directory counts as one. Pickle, HDF5 and
    /// bare `.bin` files are not told from other data and do not count.
    pub formats: BTreeMap<ModelFormat, ModelFiles>,
    /// Training and inference frameworks by file: an import in source, or a
    /// dependency in a Python, Cargo, Swift, pub or npm manifest. A framework
    /// that only a JVM or .NET build file names is not here.
    pub frameworks: BTreeMap<MlFramework, Tally>,
}

/// Model files of one format.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ModelFiles {
    /// Count of files, or of directories for a Core ML package.
    pub files: u64,
    /// Their size in bytes on disk.
    pub bytes: u64,
    /// Of `files`, those that are a Git LFS pointer in place of the model.
    pub lfs_pointers: u64,
    /// Count of files a `.gitignore` matches, such as downloaded models. Files
    /// of installed packages and build output (`.venv`, `site-packages`,
    /// `node_modules`, `dist`, `build`, `target`, ...) are left out: the project
    /// does not miss them. They are not in `files` or `bytes`, and
    /// PyTorch checkpoints are left out because an ignored file is not read.
    pub gitignored: u64,
}

/// A model file format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ModelFormat {
    Onnx,
    Safetensors,
    Gguf,
    Ggml,
    Pytorch,
    Tensorflow,
    Tflite,
    Keras,
    CoreMl,
}

/// A machine learning framework or runtime, by the exact name of the module
/// imported or the package declared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MlFramework {
    Pytorch,
    Tensorflow,
    Keras,
    Jax,
    ScikitLearn,
    Xgboost,
    Lightgbm,
    Transformers,
    SentenceTransformers,
    Diffusers,
    HuggingfaceHub,
    Onnx,
    Onnxruntime,
    Openvino,
    Tflite,
    Mediapipe,
    Mlx,
    CoreMl,
    LlamaCpp,
    Whisper,
    Vllm,
    Ultralytics,
    Candle,
    Burn,
    MlKit,
    MlNet,
}
