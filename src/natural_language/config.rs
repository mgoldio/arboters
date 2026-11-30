use std::num::NonZeroUsize;
use std::path::PathBuf;

use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub model: PathBuf,
    pub onnx_runtime: PathBuf,
    #[serde(default)]
    pub threads: Option<NonZeroUsize>,
}
