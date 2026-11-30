use std::path::Path;

use ort::environment::Environment;
use ort::session::{Session, SessionInputValue, SessionOutputs};
use ort::value::Tensor;
use serde::Deserialize;
use tokenizers::Tokenizer;

use super::labels::{Intent, Labels, LabelsError, Tag};
use super::text::{Line, TokenizerError, runs};
use super::{ArgumentText, Chance, CommandReading, Config, Probability};
use crate::chat::CommandText;

pub(super) const MAX_COMMAND_TOKENS: usize = 128;

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("ONNX Runtime could not be loaded from {0}")]
    OnnxRuntime(String, #[source] Box<dyn std::error::Error + Send + Sync>),
    #[error("the model could not be loaded")]
    Model(#[from] ort::Error),
    #[error("the tokenizer could not be loaded")]
    Tokenizer(#[source] Box<dyn std::error::Error + Send + Sync>),
    #[error("config.json could not be read")]
    Config(#[source] Box<dyn std::error::Error + Send + Sync>),
    #[error(transparent)]
    Labels(#[from] LabelsError),
}

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error(transparent)]
    Tokenizer(#[from] TokenizerError),
    #[error("the model failed to read")]
    Model(#[from] ort::Error),
    #[error("the model gave no {0}")]
    Missing(&'static str),
}

#[derive(Deserialize)]
struct ConfigFile {
    trunk: Trunk,
}

#[derive(Clone, Copy, Debug, Deserialize)]
struct Trunk {
    hidden_size: usize,
    num_attention_heads: usize,
    num_key_value_heads: usize,
    num_hidden_layers: usize,
}

#[derive(Debug)]
pub struct Model {
    _environment: Environment,
    trunk: Session,
    tags: Session,
    tokenizer: Tokenizer,
    labels: Labels,
    shape: Trunk,
}

impl Model {
    pub fn load(config: &Config) -> Result<Self, LoadError> {
        let library = config.onnx_runtime.display().to_string();
        let environment = ort::init_from(&config.onnx_runtime)
            .map_err(|error| LoadError::OnnxRuntime(library.clone(), error.into()))?
            .with_name("arboters")
            .build()
            .map_err(|error| LoadError::OnnxRuntime(library, error.into()))?;
        let labels = Labels::read(&config.model.join("labels.json"))?;
        let shape = read_shape(&config.model.join("config.json"))?;
        let tokenizer = Tokenizer::from_file(config.model.join("tokenizer.json"))
            .map_err(LoadError::Tokenizer)?;
        let trunk = session(&environment, config, "onnx/model.onnx")?;
        let tags = session(&environment, config, "onnx/tags.onnx")?;
        Ok(Self {
            _environment: environment,
            trunk,
            tags,
            tokenizer,
            labels,
            shape,
        })
    }

    pub fn read_command(
        &mut self,
        text: &CommandText,
        confidence: Probability,
    ) -> Result<CommandReading, ReadError> {
        let line = Line::new(&self.tokenizer, &self.labels.prefix, text.as_str())?;
        let tokens = line.ids().len();
        if tokens > MAX_COMMAND_TOKENS {
            return Ok(CommandReading {
                commands: Vec::new(),
                event: None,
                arguments: Vec::new(),
                confidence,
            });
        }
        let states = self.states(line.ids())?;
        let ahead: Vec<i64> = (0..tokens)
            .map(|token| signed((token + self.labels.lookahead).min(tokens.saturating_sub(1))))
            .collect();
        let read = self.tags.run(ort::inputs![
            "states" => Tensor::from_array(([tokens, self.shape.hidden_size], states))?,
            "ahead" => Tensor::from_array(([tokens], ahead))?,
        ])?;
        let intents = last_row(&read, "intents", self.labels.intents.len())?;
        let commands = ranked(&self.labels.intents, &intents);
        let intent = commands
            .first()
            .map_or(Intent::NoCommand, |chance| chance.intent);
        let events = self.labels.events_of(intent);
        let event = if events.is_empty() {
            None
        } else {
            let scores = last_row(&read, "command_events", self.labels.events.len())?;
            best(&scores)
                .and_then(|index| self.labels.events.get(index))
                .and_then(|slot| slot.0)
                .filter(|event| events.contains(event))
        };
        let tags: Vec<Option<Tag>> = rows(&read, "argument_tags")?
            .map(|row| {
                best(row)
                    .and_then(|index| self.labels.argument_tags.get(index))
                    .and_then(|slot| slot.0)
            })
            .collect();
        let arguments = runs(&tags)
            .into_iter()
            .filter_map(|(first, last, argument)| {
                line.span(first, last, self.labels.trailing.as_bytes())
                    .map(|text| ArgumentText { argument, text })
            })
            .collect();
        Ok(CommandReading {
            commands,
            event,
            arguments,
            confidence,
        })
    }

    fn states(&mut self, ids: &[u32]) -> Result<Vec<f32>, ReadError> {
        let tokens = ids.len();
        let Trunk {
            hidden_size,
            num_attention_heads,
            num_key_value_heads,
            num_hidden_layers,
        } = self.shape;
        let cache = [1, num_key_value_heads, 0, hidden_size / num_attention_heads];
        let mut inputs: Vec<(String, SessionInputValue<'_>)> = vec![
            (
                "input_ids".to_owned(),
                Tensor::from_array((
                    [1, tokens],
                    ids.iter().map(|&id| i64::from(id)).collect::<Vec<_>>(),
                ))?
                .into(),
            ),
            (
                "attention_mask".to_owned(),
                Tensor::from_array(([1, tokens], vec![1_i64; tokens]))?.into(),
            ),
            (
                "position_ids".to_owned(),
                Tensor::from_array(([1, tokens], (0..tokens).map(signed).collect::<Vec<_>>()))?
                    .into(),
            ),
        ];
        for layer in 0..num_hidden_layers {
            for part in ["key", "value"] {
                inputs.push((
                    format!("past_key_values.{layer}.{part}"),
                    Tensor::from_array((cache, Vec::<f32>::new()))?.into(),
                ));
            }
        }
        let outputs = self.trunk.run(inputs)?;
        let (_, states) = outputs
            .get("states")
            .ok_or(ReadError::Missing("states"))?
            .try_extract_tensor::<f32>()?;
        Ok(states.to_vec())
    }
}

fn session(environment: &Environment, config: &Config, graph: &str) -> Result<Session, LoadError> {
    let mut builder = Session::builder(environment)?;
    if let Some(threads) = config.threads {
        builder = builder
            .with_intra_threads(threads.get())
            .map_err(ort::Error::from)?;
    }
    Ok(builder.commit_from_file(config.model.join(graph))?)
}

fn read_shape(path: &Path) -> Result<Trunk, LoadError> {
    let json = std::fs::read_to_string(path).map_err(|error| LoadError::Config(error.into()))?;
    let config: ConfigFile =
        serde_json::from_str(&json).map_err(|error| LoadError::Config(error.into()))?;
    Ok(config.trunk)
}

fn rows<'a>(
    outputs: &'a SessionOutputs<'_>,
    name: &'static str,
) -> Result<std::slice::ChunksExact<'a, f32>, ReadError> {
    let (shape, values) = outputs
        .get(name)
        .ok_or(ReadError::Missing(name))?
        .try_extract_tensor::<f32>()?;
    let width = shape
        .get(1)
        .and_then(|&width| usize::try_from(width).ok())
        .filter(|&width| width > 0)
        .ok_or(ReadError::Missing(name))?;
    Ok(values.chunks_exact(width))
}

fn last_row(
    outputs: &SessionOutputs<'_>,
    name: &'static str,
    width: usize,
) -> Result<Vec<f32>, ReadError> {
    rows(outputs, name)?
        .next_back()
        .filter(|row| row.len() == width)
        .map(<[f32]>::to_vec)
        .ok_or(ReadError::Missing(name))
}

fn ranked(intents: &[Intent], scores: &[f32]) -> Vec<Chance> {
    let top = scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let exponents: Vec<f32> = scores.iter().map(|score| (score - top).exp()).collect();
    let total: f32 = exponents.iter().sum();
    let mut commands: Vec<Chance> = intents
        .iter()
        .zip(exponents)
        .map(|(&intent, exponent)| Chance {
            intent,
            probability: exponent / total,
        })
        .collect();
    commands.sort_by(|a, b| b.probability.total_cmp(&a.probability));
    commands
}

fn best(scores: &[f32]) -> Option<usize> {
    scores
        .iter()
        .enumerate()
        .reduce(|best, next| if next.1 > best.1 { next } else { best })
        .map(|(index, _)| index)
}

fn signed(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}
