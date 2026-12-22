//! The language-model provider behind the agent (#825, slice 4a,
//! `okf/architecture/ai-agent.md` "Answering"): a trait the answer flow
//! calls, so the flow needs no network. One provider is installed for the
//! process: slice 4b installs the OpenAI-compatible one at start, tests
//! install fakes. Without one the agent says it is not reachable.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, RwLock};

use ulb_core::agent::{Reply, ToolCall};

use super::tools::ToolSpec;

/// Who a turn of the conversation comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// A person's message, framed as data.
    User,
    /// The agent's own earlier words, or its tool calls.
    Assistant,
    /// The result of a tool call, framed as data.
    ToolOutput,
}

/// One turn sent to the provider.
#[derive(Debug, Clone, PartialEq)]
pub struct Turn {
    /// Who it comes from.
    pub role: Role,
    /// The text (framed for data roles).
    pub text: String,
    /// For an `Assistant` turn that asked for tools: the calls, so the
    /// provider can pair each result with its call.
    pub calls: Vec<ToolCall>,
}

impl Turn {
    /// A turn without tool calls.
    #[must_use]
    pub const fn new(role: Role, text: String) -> Self {
        Self {
            role,
            text,
            calls: Vec::new(),
        }
    }
}

/// One request to the provider.
#[derive(Debug, Clone)]
pub struct Request {
    /// The configured model.
    pub model: String,
    /// The admin's instructions.
    pub instructions: String,
    /// The conversation so far.
    pub turns: Vec<Turn>,
    /// The tools the asker may use.
    pub tools: Vec<ToolSpec>,
}

/// A provider's answer future.
pub type ReplyFuture<'a> = Pin<Box<dyn Future<Output = Result<Reply, String>> + Send + 'a>>;

/// A language-model provider. An error is a plain text for the log of the
/// caller; it never reaches the chat.
pub trait Provider: Send + Sync {
    /// Sends `request` and returns the next reply.
    fn complete<'a>(&'a self, request: Request) -> ReplyFuture<'a>;
}

static INSTALLED: RwLock<Option<Arc<dyn Provider>>> = RwLock::new(None);

/// Installs `provider` for the process, replacing any other.
pub fn install(provider: Arc<dyn Provider>) {
    *INSTALLED.write().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(provider);
}

/// Removes the installed provider.
pub fn uninstall() {
    *INSTALLED.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
}

/// The installed provider, if any.
#[must_use]
pub fn current() -> Option<Arc<dyn Provider>> {
    INSTALLED
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}
