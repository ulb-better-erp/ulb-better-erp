//! LLM providers (#415, BI-11, BI-15; `okf/architecture/bi-platform.md`):
//! the admin configures several providers, each an OpenAI-compatible
//! endpoint (owner, 2026-12-16 15:59 UTC). This module holds what needs no
//! network: the provider rules, the budget rule, and the wire format of a
//! chat completion with tool calls (`POST {base}/chat/completions`). The
//! HTTP call lives in the glue; tests replay recorded answers through the
//! framework's HTTP fake, so no test calls a live model.
//!
//! The types stay framework-free so the `ai-agent` bundle can reuse them
//! [V]; they move to the core when a second bundle needs them.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;

/// Longest provider name; `llm-<name>` must stay a valid connection kind
/// (at most 32 characters).
pub const MAX_NAME: usize = 24;

/// Most models of one provider.
pub const MAX_MODELS: usize = 20;

/// Longest model name.
pub const MAX_MODEL: usize = 100;

/// The connection kind of provider `name` (#369): each provider is an
/// outbound connection with its own clearance, V1 at the start.
#[must_use]
pub fn kind(name: &str) -> String {
    format!("llm-{name}")
}

/// The provider whose connection kind is `kind`, if it is one of a
/// provider.
#[must_use]
pub fn name_of(kind: &str) -> Option<&str> {
    kind.strip_prefix("llm-")
}

/// What the admin enters for a provider. The API key is a file on the
/// server (a secret), never a value.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProviderInput {
    pub name: String,
    pub base_url: String,
    pub models: Vec<String>,
    pub default_model: String,
    pub key_file: String,
    pub daily_tokens_per_person: u64,
    pub monthly_tokens: u64,
    #[serde(default)]
    pub is_default: bool,
}

/// A provider the rules accept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Provider {
    pub name: String,
    pub base_url: String,
    pub models: Vec<String>,
    pub default_model: String,
    #[serde(skip)]
    pub key_file: String,
    pub daily_tokens_per_person: u64,
    pub monthly_tokens: u64,
    pub is_default: bool,
}

/// Why a provider is refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ProviderError {
    #[error("name: 2 to {MAX_NAME} characters of a-z, 0-9 and -, starting with a letter")]
    Name,
    #[error(
        "base_url: an https:// address (http:// only for localhost or a private IP address) without user, query or fragment, such as https://llm.example.org/v1"
    )]
    BaseUrl,
    #[error("models: 1 to {MAX_MODELS} model names of 1 to {MAX_MODEL} characters, each once")]
    Models,
    #[error("default_model: one of the models")]
    DefaultModel,
    #[error(
        "key_file: a file llm-<a-z, 0-9, -> directly in the directory of the LLM keys (ULB_BI_LLM_KEY_DIR, by default /run/secrets) that holds the API key, such as /run/secrets/llm-intern"
    )]
    KeyFile,
    #[error("key_file: the file holds the key of another provider; each provider has a key file of its own")]
    KeyOfAnother,
    #[error("daily_tokens_per_person and monthly_tokens: at least 1")]
    Budget,
}

fn is_name(name: &str) -> bool {
    (2..=MAX_NAME).contains(&name.len())
        && name.starts_with(|first: char| first.is_ascii_lowercase())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn is_model(model: &str) -> bool {
    !model.is_empty()
        && model.chars().count() <= MAX_MODEL
        && !model.chars().any(|c| c.is_control() || c.is_whitespace())
}

/// The longest file name of a key file.
pub const MAX_KEY_NAME: usize = 64;

/// Whether `path` is a key file directly in `dir`, named `llm-` and then
/// a-z, 0-9 or `-`: no other file of the server can be named as a key,
/// so a provider never sends a secret that is not its own (B12).
#[must_use]
pub fn is_key_file_in(path: &str, dir: &str) -> bool {
    let dir = dir.trim_end_matches('/');
    let Some(name) = path.strip_prefix(dir).and_then(|rest| rest.strip_prefix('/')) else {
        return false;
    };
    dir.starts_with('/')
        && name.len() <= MAX_KEY_NAME
        && name.strip_prefix("llm-").is_some_and(|rest| {
            !rest.is_empty()
                && rest
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        })
}

/// Checks what the admin entered.
///
/// # Errors
///
/// The first rule the input breaks.
pub fn check(input: &ProviderInput) -> Result<Provider, ProviderError> {
    if !is_name(&input.name) {
        return Err(ProviderError::Name);
    }
    let base_url = input.base_url.trim_end_matches('/').to_owned();
    if !ulb_core::zone::is_internal_url(&base_url) {
        return Err(ProviderError::BaseUrl);
    }
    let mut unique = input.models.clone();
    unique.sort();
    unique.dedup();
    if input.models.is_empty()
        || input.models.len() > MAX_MODELS
        || unique.len() != input.models.len()
        || !input.models.iter().all(|model| is_model(model))
    {
        return Err(ProviderError::Models);
    }
    if !input.models.contains(&input.default_model) {
        return Err(ProviderError::DefaultModel);
    }
    if !input.key_file.starts_with('/') || input.key_file.contains("..") || input.key_file.chars().any(char::is_control)
    {
        return Err(ProviderError::KeyFile);
    }
    if input.daily_tokens_per_person == 0 || input.monthly_tokens == 0 {
        return Err(ProviderError::Budget);
    }
    Ok(Provider {
        name: input.name.clone(),
        base_url,
        models: input.models.clone(),
        default_model: input.default_model.clone(),
        key_file: input.key_file.clone(),
        daily_tokens_per_person: input.daily_tokens_per_person,
        monthly_tokens: input.monthly_tokens,
        is_default: input.is_default,
    })
}

/// Why a call is refused before it is sent.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BudgetError {
    #[error("your token budget for today at this provider is used up ({used} of {limit}); try again tomorrow")]
    Person { used: u64, limit: u64 },
    #[error("the provider's token budget for this month is used up ({used} of {limit}); ask the administrator")]
    Provider { used: u64, limit: u64 },
}

/// Whether a person who used `person_today` tokens today and a provider
/// that used `provider_month` tokens this month may send another call.
///
/// # Errors
///
/// The budget that is used up.
pub fn allows(provider: &Provider, person_today: u64, provider_month: u64) -> Result<(), BudgetError> {
    if person_today >= provider.daily_tokens_per_person {
        return Err(BudgetError::Person {
            used: person_today,
            limit: provider.daily_tokens_per_person,
        });
    }
    if provider_month >= provider.monthly_tokens {
        return Err(BudgetError::Provider {
            used: provider_month,
            limit: provider.monthly_tokens,
        });
    }
    Ok(())
}

/// Who says a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

/// A tool call the model asks for; `arguments` is the JSON text it wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

/// One message of a conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub tool_calls: Vec<ToolCall>,
    /// For a tool's answer: the call it answers.
    #[serde(default)]
    pub tool_call_id: Option<String>,
}

impl Message {
    /// A message of `role` with text.
    #[must_use]
    pub fn text(role: Role, content: impl Into<String>) -> Self {
        Self {
            role,
            content: Some(content.into()),
            tool_calls: Vec::new(),
            tool_call_id: None,
        }
    }

    /// A tool's answer to call `id`.
    #[must_use]
    pub fn tool(id: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            role: Role::Tool,
            content: Some(content.into()),
            tool_calls: Vec::new(),
            tool_call_id: Some(id.into()),
        }
    }
}

/// A tool the model may call: name, description and the JSON Schema of
/// its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

/// A chat completion request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<Message>,
    pub tools: Vec<Tool>,
    pub max_tokens: u32,
}

/// Tokens a call used.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Usage {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
}

impl Usage {
    /// Both together, what budgets count.
    #[must_use]
    pub const fn total(self) -> u64 {
        self.prompt_tokens.saturating_add(self.completion_tokens)
    }
}

/// The model's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatAnswer {
    pub message: Message,
    pub usage: Usage,
    /// `stop`, `tool_calls`, `length`, ...
    pub finish_reason: String,
}

/// Why an answer cannot be read.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("the provider's answer is not an OpenAI-compatible chat completion: {0}")]
pub struct AnswerError(pub &'static str);

fn message_json(message: &Message) -> Value {
    let mut value = json!({ "role": message.role, "content": message.content });
    if !message.tool_calls.is_empty() {
        value["tool_calls"] = message
            .tool_calls
            .iter()
            .map(|call| json!({ "id": call.id, "type": "function", "function": { "name": call.name, "arguments": call.arguments } }))
            .collect();
    }
    if let Some(id) = &message.tool_call_id {
        value["tool_call_id"] = json!(id);
    }
    value
}

/// Replaces `secret` in the text and tool calls of `message`; an empty
/// secret changes nothing.
pub fn redact(message: &mut Message, secret: &str) {
    if secret.is_empty() {
        return;
    }
    if let Some(content) = &mut message.content {
        *content = content.replace(secret, "[redacted]");
    }
    for call in &mut message.tool_calls {
        call.arguments = call.arguments.replace(secret, "[redacted]");
    }
}

/// The body of `POST {base}/chat/completions`.
#[must_use]
pub fn request_body(request: &ChatRequest) -> Value {
    let mut body = json!({
        "model": request.model,
        "messages": request.messages.iter().map(message_json).collect::<Vec<_>>(),
        "max_tokens": request.max_tokens,
        "stream": false,
    });
    if !request.tools.is_empty() {
        body["tools"] = request
            .tools
            .iter()
            .map(|tool| json!({ "type": "function", "function": { "name": tool.name, "description": tool.description, "parameters": tool.parameters } }))
            .collect();
    }
    body
}

/// Reads a chat completion.
///
/// # Errors
///
/// When it lacks a choice or a message.
pub fn parse_answer(body: &Value) -> Result<ChatAnswer, AnswerError> {
    let choice = body["choices"].get(0).ok_or(AnswerError("no choice"))?;
    let message = choice
        .get("message")
        .filter(|value| value.is_object())
        .ok_or(AnswerError("no message"))?;
    let tool_calls = message["tool_calls"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|call| {
            Ok(ToolCall {
                id: call["id"]
                    .as_str()
                    .ok_or(AnswerError("a tool call without id"))?
                    .to_owned(),
                name: call["function"]["name"]
                    .as_str()
                    .ok_or(AnswerError("a tool call without name"))?
                    .to_owned(),
                arguments: call["function"]["arguments"].as_str().unwrap_or("{}").to_owned(),
            })
        })
        .collect::<Result<Vec<_>, AnswerError>>()?;
    Ok(ChatAnswer {
        message: Message {
            role: Role::Assistant,
            content: message["content"].as_str().map(str::to_owned),
            tool_calls,
            tool_call_id: None,
        },
        usage: Usage {
            prompt_tokens: body["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
            completion_tokens: body["usage"]["completion_tokens"].as_u64().unwrap_or(0),
        },
        finish_reason: choice["finish_reason"].as_str().unwrap_or("stop").to_owned(),
    })
}

/// Most characters of a chat question.
pub const MAX_QUESTION: usize = 2_000;

/// Most earlier texts a chat question brings along.
pub const MAX_HISTORY: usize = 20;

/// Most characters of one earlier text.
pub const MAX_HISTORY_TEXT: usize = 20_000;

/// Most characters of all earlier texts together.
pub const MAX_HISTORY_TOTAL: usize = 40_000;

/// Checks what a person asks the chat (B16: the request size bounds what a
/// call can cost): a question of 1 to [`MAX_QUESTION`] characters, at most
/// [`MAX_HISTORY`] earlier texts of role `user` or `assistant`, each up to
/// [`MAX_HISTORY_TEXT`] and together up to [`MAX_HISTORY_TOTAL`] characters.
/// Answers the earlier texts as messages.
///
/// # Errors
///
/// The first limit broken, naming the field.
pub fn check_question(question: &str, history: &[(String, String)]) -> Result<Vec<Message>, String> {
    let length = question.chars().count();
    if length == 0 || length > MAX_QUESTION {
        return Err(format!("question: 1 to {MAX_QUESTION} characters"));
    }
    if history.len() > MAX_HISTORY {
        return Err(format!("history: at most {MAX_HISTORY} entries"));
    }
    let mut total = 0;
    let mut messages = Vec::with_capacity(history.len());
    for (at, (role, content)) in history.iter().enumerate() {
        let role = match role.as_str() {
            "user" => Role::User,
            "assistant" => Role::Assistant,
            _ => return Err(format!("history.{at}.role: user or assistant")),
        };
        let length = content.chars().count();
        if length > MAX_HISTORY_TEXT {
            return Err(format!("history.{at}.content: at most {MAX_HISTORY_TEXT} characters"));
        }
        total += length;
        if total > MAX_HISTORY_TOTAL {
            return Err(format!("history: at most {MAX_HISTORY_TOTAL} characters together"));
        }
        messages.push(Message::text(role, content.clone()));
    }
    Ok(messages)
}

/// Tokens to reserve before sending `request`: an upper estimate of its
/// prompt, one token per three bytes of the request body, plus the
/// `max_tokens` the answer may use.
#[must_use]
pub fn reservation(request: &ChatRequest) -> u64 {
    let bytes = u64::try_from(request_body(request).to_string().len()).unwrap_or(u64::MAX);
    bytes.div_ceil(3).saturating_add(u64::from(request.max_tokens))
}

/// Tokens an answer costs: what the provider reports, or the whole
/// `reserved` when it reports none, so a provider without usage numbers
/// still fills its budget.
#[must_use]
pub const fn charge(usage: Usage, reserved: u64) -> u64 {
    match usage.total() {
        0 => reserved,
        used => used,
    }
}

#[cfg(test)]
#[path = "llm_tests.rs"]
mod tests;
