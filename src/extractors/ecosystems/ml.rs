//! Machine learning: model files by name, and frameworks by the exact module
//! or package name each language reader hands over.
//!
//! A model file is usually binary or too large to read, so [`read_model`]
//! works from the name and the size, and from the text only to tell a Git LFS
//! pointer. Formats whose extension also names other data (`.pkl`, `.h5`,
//! `.npz`, `.bin`, `.pb`) count only under a file name that is a model's.

use crate::extract::FileInput;
use crate::report::{MlFramework, ModelFiles, ModelFormat, Origin};

/// One file that is, or is part of, a model.
pub(super) struct Model {
    pub format: ModelFormat,
    pub files: ModelFiles,
}

fn is_lfs_pointer(file: &FileInput) -> bool {
    file.text()
        .is_some_and(|text| text.starts_with("version https://git-lfs.github.com/spec/"))
}

/// The Core ML package directory the file is in, and whether the file is the
/// one every such package has at its top, which stands for the package.
fn core_ml_package(file: &FileInput) -> Option<bool> {
    let dirs = file.dir_names();
    let at = dirs
        .iter()
        .position(|d| d.ends_with(".mlpackage") || d.ends_with(".mlmodelc"))?;
    let marker = if dirs[at].ends_with(".mlpackage") {
        "manifest.json"
    } else {
        "coremldata.bin"
    };
    Some(at + 1 == dirs.len() && file.name_lowercase() == marker)
}

fn format_of(file: &FileInput) -> Option<ModelFormat> {
    use ModelFormat as F;
    let name = file.name_lowercase();
    let (stem, extension) = name.rsplit_once('.')?;
    Some(match extension {
        "onnx" => F::Onnx,
        "safetensors" => F::Safetensors,
        "gguf" => F::Gguf,
        "ggml" => F::Ggml,
        "tflite" => F::Tflite,
        "keras" => F::Keras,
        "mlmodel" => F::CoreMl,
        // Python also names path lists `.pth`, and an ignored file is unread.
        "pt" | "pth" | "ckpt"
            if is_lfs_pointer(file) || (file.text().is_none() && !file.is_gitignored()) =>
        {
            F::Pytorch
        }
        "bin" if stem.starts_with("pytorch_model") => F::Pytorch,
        "bin" if stem.starts_with("ggml-") => F::Ggml,
        "pb" if matches!(stem, "saved_model" | "frozen_inference_graph") => F::Tensorflow,
        _ => return None,
    })
}

/// Directories that a package manager or a build fills.
const FILLED_DIRS: &[&str] = &[
    ".venv",
    "venv",
    "site-packages",
    "node_modules",
    "__pycache__",
    ".tox",
    ".cache",
    ".build",
    ".next",
    ".gradle",
    "DerivedData",
    "Pods",
    "build",
    "dist",
    "out",
    "target",
];

/// An ignored copy that an install or a build puts back.
fn is_restored(file: &FileInput) -> bool {
    file.is_gitignored() && FILLED_DIRS.iter().any(|dir| file.in_dir(dir))
}

pub(super) fn read_model(file: &FileInput) -> Option<Model> {
    if file.origin() == Origin::Vendored || is_restored(file) {
        return None;
    }
    let (format, counts) = match core_ml_package(file) {
        Some(stands_for_package) => (ModelFormat::CoreMl, stands_for_package),
        None => (format_of(file)?, true),
    };
    let kept = !file.is_gitignored();
    Some(Model {
        format,
        files: ModelFiles {
            files: u64::from(counts && kept),
            bytes: if kept { file.size_bytes() } else { 0 },
            lfs_pointers: u64::from(counts && is_lfs_pointer(file)),
            gitignored: u64::from(counts && !kept),
        },
    })
}

/// A Python top-level module or distribution name.
pub(super) fn python(name: &str) -> Option<MlFramework> {
    use MlFramework as F;
    Some(match name.replace('-', "_").as_str() {
        "torch" | "torchvision" | "torchaudio" | "pytorch_lightning" => F::Pytorch,
        "tensorflow" => F::Tensorflow,
        "keras" => F::Keras,
        "jax" | "flax" => F::Jax,
        "sklearn" | "scikit_learn" => F::ScikitLearn,
        "xgboost" => F::Xgboost,
        "lightgbm" => F::Lightgbm,
        "transformers" => F::Transformers,
        "sentence_transformers" => F::SentenceTransformers,
        "diffusers" => F::Diffusers,
        "huggingface_hub" => F::HuggingfaceHub,
        "onnx" => F::Onnx,
        "onnxruntime" | "onnxruntime_gpu" => F::Onnxruntime,
        "openvino" => F::Openvino,
        "tflite_runtime" => F::Tflite,
        "mediapipe" => F::Mediapipe,
        "mlx" | "mlx_lm" | "mlx_vlm" | "mlx_whisper" | "mlx_audio" => F::Mlx,
        "coremltools" => F::CoreMl,
        "llama_cpp" | "llama_cpp_python" => F::LlamaCpp,
        "whisper" | "openai_whisper" | "faster_whisper" => F::Whisper,
        "vllm" => F::Vllm,
        "ultralytics" => F::Ultralytics,
        _ => return None,
    })
}

/// An npm package.
pub(super) fn npm(package: &str) -> Option<MlFramework> {
    use MlFramework as F;
    Some(match package {
        "onnxruntime-node" | "onnxruntime-web" | "onnxruntime-react-native" => F::Onnxruntime,
        "@huggingface/transformers" | "@xenova/transformers" => F::Transformers,
        "@tensorflow/tfjs" | "@tensorflow/tfjs-node" | "@tensorflow/tfjs-core" => F::Tensorflow,
        "node-llama-cpp" => F::LlamaCpp,
        "@mediapipe/tasks-vision" | "@mediapipe/tasks-genai" | "@mediapipe/tasks-text" => {
            F::Mediapipe
        }
        _ => return None,
    })
}

/// A crate, as declared or as written in a path.
pub(super) fn cargo(name: &str) -> Option<MlFramework> {
    use MlFramework as F;
    Some(match name.replace('-', "_").as_str() {
        "ort" => F::Onnxruntime,
        "candle_core" | "candle_nn" | "candle_transformers" => F::Candle,
        "burn" => F::Burn,
        "tch" => F::Pytorch,
        "llama_cpp_2" => F::LlamaCpp,
        "whisper_rs" => F::Whisper,
        "mlx_rs" => F::Mlx,
        _ => return None,
    })
}

/// A Swift module.
pub(super) fn swift(module: &str) -> Option<MlFramework> {
    use MlFramework as F;
    Some(match module {
        "CoreML" | "CreateML" => F::CoreMl,
        "MLX" | "MLXNN" | "MLXLLM" | "MLXLMCommon" | "MLXVLM" => F::Mlx,
        "WhisperKit" => F::Whisper,
        "TensorFlowLite" => F::Tflite,
        "MediaPipeTasksVision" | "MediaPipeTasksGenAI" => F::Mediapipe,
        _ => return None,
    })
}

/// A Dart package.
pub(super) fn dart(package: &str) -> Option<MlFramework> {
    Some(match package {
        "tflite_flutter" => MlFramework::Tflite,
        "onnxruntime" => MlFramework::Onnxruntime,
        name if name.starts_with("google_mlkit_") => MlFramework::MlKit,
        _ => return None,
    })
}

/// An imported Java or Kotlin name.
pub(super) fn jvm(name: &str) -> Option<MlFramework> {
    use MlFramework as F;
    let families = [
        ("ai.onnxruntime.", F::Onnxruntime),
        ("org.tensorflow.lite.", F::Tflite),
        ("org.tensorflow.", F::Tensorflow),
        ("org.pytorch.", F::Pytorch),
        ("com.google.mlkit.", F::MlKit),
        ("com.google.mediapipe.", F::Mediapipe),
    ];
    families
        .into_iter()
        .find(|(prefix, _)| name.starts_with(prefix))
        .map(|(_, framework)| framework)
}

/// A C# namespace.
pub(super) fn dotnet(namespace: &str) -> Option<MlFramework> {
    use MlFramework as F;
    let within = |family: &str| {
        namespace
            .strip_prefix(family)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    };
    if within("Microsoft.ML.OnnxRuntime") {
        Some(F::Onnxruntime)
    } else if within("Microsoft.ML") {
        Some(F::MlNet)
    } else if within("TorchSharp") {
        Some(F::Pytorch)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{dotnet, jvm, npm, python, read_model};
    use crate::extract::FileInput;
    use crate::report::{MlFramework, ModelFormat};

    fn model(path: &str, text: &str) -> Option<(ModelFormat, u64)> {
        read_model(&FileInput::for_test(path, text)).map(|m| (m.format, m.files.files))
    }

    #[test]
    fn model_files_are_told_by_name() {
        assert_eq!(model("a/x.onnx", ""), Some((ModelFormat::Onnx, 1)));
        assert_eq!(model("ggml-base.bin", ""), Some((ModelFormat::Ggml, 1)));
        for path in ["a.bin", "a.pb", "notes.pt", "onnx.py", "keras.json"] {
            assert_eq!(model(path, "text\n"), None, "{path}");
        }
    }

    #[test]
    fn an_lfs_pointer_is_a_model() {
        let pointer = "version https://git-lfs.github.com/spec/v1\noid sha256:0\nsize 9\n";
        let file = FileInput::for_test("a.pt", pointer);
        let model = read_model(&file).expect("a pointer to a checkpoint");
        assert_eq!(model.format, ModelFormat::Pytorch);
        assert_eq!(model.files.lfs_pointers, 1);
    }

    #[test]
    fn a_core_ml_package_counts_once() {
        let count = |path| model(path, "{}").expect("in a package").1;
        assert_eq!(count("M.mlpackage/Manifest.json"), 1);
        assert_eq!(count("M.mlpackage/Data/com.apple.CoreML/model.mlmodel"), 0);
        assert_eq!(count("M.mlpackage/Data/Manifest.json"), 0);
    }

    #[test]
    fn frameworks_match_whole_names() {
        assert_eq!(python("mlx-lm"), Some(MlFramework::Mlx));
        assert_eq!(python("torchlight"), None);
        assert_eq!(npm("transformers"), None);
        assert_eq!(
            jvm("org.tensorflow.lite.Interpreter"),
            Some(MlFramework::Tflite)
        );
        assert_eq!(jvm("org.tensorflowish.A"), None);
        assert_eq!(dotnet("Microsoft.ML.Data"), Some(MlFramework::MlNet));
        assert_eq!(dotnet("Microsoft.MLX"), None);
    }
}
