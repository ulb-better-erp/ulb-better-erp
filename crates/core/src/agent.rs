//! The one tool loop of the platform (CHT-09, `okf/architecture/bi-platform.md`):
//! the chat agent and the BI chat share it.
//!
//! A pure state machine: the async glue calls the provider, feeds each
//! [`Reply`] to [`Loop::on_reply`] and does what the returned [`Action`]
//! says. No clock, no I/O.

use std::collections::BTreeSet;

const CLOSE: &str = "</tool-output>";

/// Most tool calls one request may start; a reply whose calls would make
/// it more is refused as a whole.
pub const MAX_TOOL_STEPS: usize = 30;

/// One tool call the model asks for.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    /// The provider's id of the call, echoed in the answer to it.
    pub id: String,
    /// The tool (command) name.
    pub name: String,
    /// The arguments as the model sent them.
    pub arguments: serde_json::Value,
}

/// Tokens one provider reply used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Usage {
    /// Tokens sent to the provider.
    pub input: u64,
    /// Tokens the provider returned.
    pub output: u64,
}

impl Usage {
    /// Input plus output, saturating at `u64::MAX`.
    #[must_use]
    pub const fn total(self) -> u64 {
        self.input.saturating_add(self.output)
    }
}

/// One reply of the provider.
#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    /// The model answers with text; the request is done.
    Text {
        /// The answer.
        text: String,
        /// Tokens of this reply.
        usage: Usage,
    },
    /// The model asks for tool calls.
    Tools {
        /// The calls, in the model's order.
        calls: Vec<ToolCall>,
        /// Tokens of this reply.
        usage: Usage,
    },
}

/// Why the loop stopped before an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    /// More than [`MAX_TOOL_STEPS`] tool calls.
    StepLimit,
    /// More tokens used than the person had left.
    TokenBudget,
}

/// What the caller does next.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Post this answer; the request is done.
    Answer(String),
    /// Run `run`, answer each of `unknown` with an error to the model,
    /// then call the provider again.
    RunTools {
        /// Calls of offered tools, in the model's order.
        run: Vec<ToolCall>,
        /// Calls of tools that were not offered; never run.
        unknown: Vec<ToolCall>,
    },
    /// Stop; the loop answers nothing more.
    Stop(StopReason),
}

/// The state of one request's tool loop.
#[derive(Debug, Clone)]
pub struct Loop {
    tools: BTreeSet<String>,
    token_budget: u64,
    steps: usize,
    /// Tool rounds that ran nothing (empty, or only tools not offered).
    idle_rounds: usize,
    tokens: u64,
    stopped: Option<StopReason>,
}

impl Loop {
    /// A loop over the offered tool names with the tokens the person has
    /// left today.
    #[must_use]
    pub fn new(tools: impl IntoIterator<Item = String>, token_budget: u64) -> Self {
        Self {
            tools: tools.into_iter().collect(),
            token_budget,
            steps: 0,
            idle_rounds: 0,
            tokens: 0,
            stopped: None,
        }
    }

    /// Takes the provider's next reply and says what to do.
    pub fn on_reply(&mut self, reply: Reply) -> Action {
        if let Some(reason) = self.stopped {
            return Action::Stop(reason);
        }
        let (usage, calls) = match reply {
            Reply::Text { text, usage } => (usage, Err(text)),
            Reply::Tools { calls, usage } => (usage, Ok(calls)),
        };
        self.tokens = self.tokens.saturating_add(usage.total());
        if self.tokens > self.token_budget {
            return self.stop(StopReason::TokenBudget);
        }
        match calls {
            Err(text) => Action::Answer(text),
            Ok(calls) => self.on_calls(calls),
        }
    }

    fn stop(&mut self, reason: StopReason) -> Action {
        self.stopped = Some(reason);
        Action::Stop(reason)
    }

    fn on_calls(&mut self, calls: Vec<ToolCall>) -> Action {
        let (run, unknown): (Vec<_>, Vec<_>) = calls.into_iter().partition(|call| self.tools.contains(&call.name));
        if self.steps.saturating_add(run.len()) > MAX_TOOL_STEPS {
            return self.stop(StopReason::StepLimit);
        }
        if run.is_empty() {
            // A model that keeps asking for nothing runnable must not keep
            // the provider busy: as many idle rounds as steps are allowed.
            self.idle_rounds += 1;
            if self.idle_rounds > MAX_TOOL_STEPS {
                return self.stop(StopReason::StepLimit);
            }
        }
        self.steps += run.len();
        Action::RunTools { run, unknown }
    }

    /// Tool calls started so far.
    #[must_use]
    pub fn steps(&self) -> usize {
        self.steps
    }

    /// Tokens used so far.
    #[must_use]
    pub fn tokens(&self) -> u64 {
        self.tokens
    }
}

/// Wraps a tool's output as data for the model: a marker line
/// `<tool-output name="TOOL">`, the output, and `</tool-output>`; a closing
/// marker inside the output is neutralised so it cannot end the frame early.
#[must_use]
pub fn tool_output_frame(tool: &str, output: &str) -> String {
    let tool = tool.replace('"', "&quot;");
    format!("<tool-output name=\"{tool}\">\n{}\n{CLOSE}", neutralise(output))
}

/// Replaces the `<` of every opening or closing `tool-output` tag, in any
/// case and with white space after the `<` or the `/`, by `&lt;`.
fn neutralise(output: &str) -> String {
    let mut safe = String::with_capacity(output.len());
    for (at, c) in output.char_indices() {
        if c == '<' && starts_tag(&output[at + 1..]) {
            safe.push_str("&lt;");
        } else {
            safe.push(c);
        }
    }
    safe
}

fn starts_tag(after_lt: &str) -> bool {
    let rest = after_lt.trim_start();
    let rest = rest.strip_prefix('/').unwrap_or(rest).trim_start();
    rest.get(.."tool-output".len())
        .is_some_and(|head| head.eq_ignore_ascii_case("tool-output"))
}

#[cfg(test)]
#[path = "agent_tests.rs"]
mod tests;
