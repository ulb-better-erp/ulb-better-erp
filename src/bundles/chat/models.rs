use laravel::model::model;
use laravel::time::Timestamp;

/// One message of a space's chat (#30). `thread` is the artifact ID of its
/// thread (`WI-405`), `None` in the space chat itself.
#[model(table = "chat_messages")]
pub struct ChatMessage {
    pub id: u64,
    pub space_id: u64,
    /// `None` for a message of the agent (`agent`), which has no account.
    pub author_id: Option<u64>,
    pub thread: Option<String>,
    pub body: String,
    /// Written by the AI agent (CHT-09), answering `on_behalf_of`.
    pub agent: bool,
    pub on_behalf_of: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A person mentioned in a message (#31, CHT-05): their in-app
/// notification, `read_at` set once they marked it read.
#[model(table = "chat_mentions")]
pub struct ChatMention {
    pub id: u64,
    pub message_id: u64,
    pub user_id: u64,
    pub read_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
