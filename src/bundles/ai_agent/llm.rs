//! The real [`Provider`] of the agent (#854, slice 4b): the central,
//! admin-configured OpenAI-compatible providers of the BI platform
//! (`bi_platform::llm`, BI-11). The agent builds no second client; the key
//! file, the zone refusal, the provider's own budgets and the connection
//! kind `llm-<name>` all stay with that module.

use std::collections::VecDeque;

use ulb_bundle_bi_platform::llm::{ChatRequest, Message, Role as ChatRole, Tool, ToolCall as ChatCall};
use ulb_core::InformationClass;
use ulb_core::agent::Reply;

use super::provider::{Provider, ReplyFuture, Request, Role, Turn};
use crate::bundles::bi_platform::chat::reply_of;
use crate::bundles::bi_platform::llm::{complete, provider};

/// The door of the agent's calls in the AI call log (CLS-03.16).
pub const DOOR: &str = "agent";

/// Most tokens one answer of the model may use.
pub const MAX_TOKENS: u32 = 1_500;

/// Provider `name` of the BI platform, asked for person `user_id`.
pub struct Llm {
    user_id: u64,
    name: String,
}

impl Llm {
    /// The provider `name`, whose tokens count for `user_id`.
    #[must_use]
    pub const fn new(user_id: u64, name: String) -> Self {
        Self { user_id, name }
    }
}

/// The conversation of `request` as chat messages: the instructions first,
/// then the turns. A tool output answers the next unanswered call of the
/// last assistant turn that asked for tools, in the order of the calls.
#[must_use]
pub fn messages_of(instructions: &str, turns: &[Turn]) -> Vec<Message> {
    let mut messages = vec![Message::text(ChatRole::System, instructions)];
    let mut open: VecDeque<String> = VecDeque::new();
    for turn in turns {
        match turn.role {
            Role::User => messages.push(Message::text(ChatRole::User, turn.text.clone())),
            Role::Assistant if turn.calls.is_empty() => {
                messages.push(Message::text(ChatRole::Assistant, turn.text.clone()));
            }
            Role::Assistant => {
                open = turn.calls.iter().map(|call| call.id.clone()).collect();
                messages.push(Message {
                    role: ChatRole::Assistant,
                    content: None,
                    tool_calls: turn
                        .calls
                        .iter()
                        .map(|call| ChatCall {
                            id: call.id.clone(),
                            name: call.name.clone(),
                            arguments: call.arguments.to_string(),
                        })
                        .collect(),
                    tool_call_id: None,
                });
            }
            Role::ToolOutput => {
                let id = open.pop_front().unwrap_or_default();
                messages.push(Message::tool(id, turn.text.clone()));
            }
        }
    }
    messages
}

impl Provider for Llm {
    fn complete<'a>(&'a self, request: Request) -> ReplyFuture<'a> {
        Box::pin(async move {
            let configured = provider(Some(&self.name)).await.map_err(|error| error.to_string())?;
            let chat = ChatRequest {
                model: request.model,
                messages: messages_of(&request.instructions, &request.turns),
                tools: request
                    .tools
                    .iter()
                    .map(|tool| Tool {
                        name: tool.name.to_owned(),
                        description: tool.description.to_owned(),
                        parameters: tool.input_schema.clone(),
                    })
                    .collect(),
                max_tokens: MAX_TOKENS,
            };
            // The conversation and the tools' answers carry no class of
            // their own; in zone N, the only zone that sends, that is V2,
            // the highest class the zone holds (CLS-03.1).
            let answer = complete(self.user_id, &configured, &chat, DOOR, InformationClass::V2)
                .await
                .map_err(|error| error.to_string())?;
            Ok::<Reply, String>(reply_of(&answer))
        })
    }
}
