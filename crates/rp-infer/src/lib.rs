//! One interface for every inference backend, so the scheduler can drive generation a step at a time.
//!
//! Backends planned: candle on Metal (Rust-native, the target) and llama.cpp (the speed reference). Neither is
//! linked yet; [`ScriptedModel`] stands in for tests and for running the engine with no model at all.

use std::fmt;

/// Sizes the memory budget needs from a loaded model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelInfo {
    /// Bytes of weights resident on the GPU.
    pub weights_bytes: u64,
    /// KV-cache bytes per token of context.
    pub kv_bytes_per_token: u64,
    /// Longest context the model is run with.
    pub context_tokens: u64,
}

/// The result of one decode step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// More text.
    Text(String),
    /// Generation finished.
    Done,
}

/// Why inference failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InferError {
    /// `step` was called with no generation started.
    NotStarted,
    /// The prompt does not fit the context.
    ContextFull {
        /// Tokens the prompt needs.
        needed: u64,
        /// Tokens the context holds.
        limit: u64,
    },
    /// The backend failed.
    Backend(String),
}

impl fmt::Display for InferError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotStarted => write!(f, "no generation in progress"),
            Self::ContextFull { needed, limit } => {
                write!(f, "prompt needs {needed} tokens; context holds {limit}")
            }
            Self::Backend(msg) => write!(f, "backend error: {msg}"),
        }
    }
}

impl std::error::Error for InferError {}

/// A text model the scheduler drives one decode step at a time, so steps can be fitted between frames.
pub trait TextModel {
    /// Sizes for the memory budget.
    fn info(&self) -> ModelInfo;

    /// Prefill a prompt and get ready to decode.
    ///
    /// # Errors
    /// [`InferError::ContextFull`] when the prompt does not fit, or a backend error.
    fn start(&mut self, prompt: &str) -> Result<(), InferError>;

    /// Run one decode step.
    ///
    /// # Errors
    /// [`InferError::NotStarted`] before [`TextModel::start`], or a backend error.
    fn step(&mut self) -> Result<Step, InferError>;
}

/// Run up to `steps` decode steps, appending text to `out`. Returns true when generation finished.
///
/// # Errors
/// Whatever the model's [`TextModel::step`] returns.
pub fn run_steps(
    model: &mut dyn TextModel,
    steps: u32,
    out: &mut String,
) -> Result<bool, InferError> {
    for _ in 0..steps {
        match model.step()? {
            Step::Text(t) => out.push_str(&t),
            Step::Done => return Ok(true),
        }
    }
    Ok(false)
}

/// A stand-in model that answers every prompt with a fixed reply, one word per step.
#[derive(Clone, Debug)]
pub struct ScriptedModel {
    reply: Vec<String>,
    next: Option<usize>,
}

impl ScriptedModel {
    /// A model that always answers `reply`.
    pub fn new(reply: &str) -> Self {
        let words: Vec<&str> = reply.split_inclusive(' ').collect();
        Self {
            reply: words.into_iter().map(str::to_owned).collect(),
            next: None,
        }
    }
}

impl TextModel for ScriptedModel {
    fn info(&self) -> ModelInfo {
        ModelInfo {
            weights_bytes: 0,
            kv_bytes_per_token: 0,
            context_tokens: 4096,
        }
    }

    fn start(&mut self, prompt: &str) -> Result<(), InferError> {
        // A rough count (four characters a token) is enough for a stand-in.
        let needed = u64::try_from(prompt.len() / 4).unwrap_or(u64::MAX);
        let limit = self.info().context_tokens;
        if needed > limit {
            return Err(InferError::ContextFull { needed, limit });
        }
        self.next = Some(0);
        Ok(())
    }

    fn step(&mut self) -> Result<Step, InferError> {
        let i = self.next.ok_or(InferError::NotStarted)?;
        let Some(word) = self.reply.get(i) else {
            self.next = None;
            return Ok(Step::Done);
        };
        self.next = Some(i + 1);
        Ok(Step::Text(word.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_resume_across_slices_until_done() {
        let mut model = ScriptedModel::new("The witch is dead.");
        model.start("Who is dead?").unwrap();
        let mut out = String::new();
        assert!(!run_steps(&mut model, 2, &mut out).unwrap());
        assert_eq!(out, "The witch ");
        assert!(run_steps(&mut model, 10, &mut out).unwrap());
        assert_eq!(out, "The witch is dead.");
    }

    #[test]
    fn stepping_before_start_is_an_error() {
        let mut model = ScriptedModel::new("hi");
        assert_eq!(model.step(), Err(InferError::NotStarted));
    }

    #[test]
    fn an_oversized_prompt_is_refused() {
        let mut model = ScriptedModel::new("hi");
        let prompt = "x".repeat(4 * 5000);
        assert!(matches!(
            model.start(&prompt),
            Err(InferError::ContextFull { .. })
        ));
    }
}
