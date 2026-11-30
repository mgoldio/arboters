use std::num::NonZeroUsize;
use std::path::PathBuf;

use nutype::nutype;
use serde::Deserialize;

#[nutype(
    validate(finite, greater_or_equal = 0.0, less_or_equal = 1.0),
    default = 0.5,
    derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default, Deserialize)
)]
pub struct Probability(f32);

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub model: PathBuf,
    pub onnx_runtime: PathBuf,
    #[serde(default)]
    pub threads: Option<NonZeroUsize>,
    #[serde(default)]
    pub confidence: Probability,
}
