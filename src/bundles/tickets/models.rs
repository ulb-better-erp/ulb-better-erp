use laravel::model::model;
use laravel::time::Timestamp;

/// The desk of a space (#49): the name requesters see and whether it takes
/// new requests. One per space; a space without a row has a closed desk.
#[model(table = "ticket_desks")]
pub struct TicketDesk {
    pub id: u64,
    pub space_id: u64,
    pub name: String,
    pub open: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A ticket in a space (TKT-01). The requester is an account (portal) or,
/// for the mail intake, only a mail address.
#[model(table = "tickets")]
pub struct Ticket {
    pub id: u64,
    pub space_id: u64,
    pub requester_id: Option<u64>,
    pub requester_email: Option<String>,
    pub subject: String,
    pub channel: String,
    pub status: String,
    /// Deadline computed by the SLA (#50).
    pub sla_due_at: Option<Timestamp>,
    /// Deadline set by hand by the team; wins over the SLA's (#50).
    pub manual_due_at: Option<Timestamp>,
    /// The category of the central catalog (bundle sla-workflows, #47): its
    /// SLA gives `sla_due_at`, its flow the ticket's workflow.
    pub category_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// One entry of a ticket: the request, an answer of the requester or of
/// the service team, or an internal note of the team (#50).
#[model(table = "ticket_entries")]
pub struct TicketEntry {
    pub id: u64,
    pub ticket_id: u64,
    pub side: String,
    pub author_id: Option<u64>,
    pub body: String,
    /// An internal note: never shown or sent to the requester (#50).
    pub internal: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A text block of a space's team (#50): a prepared answer with
/// placeholders.
#[model(table = "ticket_text_blocks")]
pub struct TicketTextBlock {
    pub id: u64,
    pub space_id: u64,
    pub title: String,
    pub body: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
