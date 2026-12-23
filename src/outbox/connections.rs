//! Connections to external systems and the class each is cleared for
//! (DAC-01, #369, `okf/architecture/data-access.md`).
//!
//! Every outbox handler declares its [`Connection`](super::Connection).
//! An external one names a connection kind (`gitlab`, `mail`, ...) and the
//! class of the data it sends. Before a delivery, [`held`] compares that
//! class with the class the connection is cleared for
//! (`ulb_core::zone::data_access::may_transfer`): an entry above it is not
//! sent and waits, with the reason as its error, until the clearance fits
//! or the operator gives up on it.
//!
//! * A kind without a row has its start clearance ([`start`]): V2 for the
//!   two kinds the platform sent to before this rule (GitLab, mail), so
//!   their deliveries go on; V1 for every other kind, so a new connection
//!   kind sends nothing above open data until someone clears it.
//! * The same rule holds for data coming in: every queued job declares a
//!   [`ScheduledFlow`] and an external one asks [`admit`] before it reads;
//!   every webhook declares its connection (`http::webhooks::Webhook`). A
//!   read above the clearance does not happen. The test
//!   `every_job_declares_its_flow_and_external_ones_ask_first` scans the
//!   sources for `#[job(name = ...)]`.
//! * Lowering a clearance needs `data_access.connections.clear` at the
//!   root. Raising it needs the key and a second person: the first call
//!   records the request, a call by another holder of the key for the same
//!   class applies it (`check_clearance_change`).

pub mod ai_calls;
pub mod ai_clients;
mod ai_page;
pub mod answers;
pub mod carried;
pub mod links;
mod page;

use laravel::db;
use laravel::model::model;
use laravel::time::Timestamp;
use serde::Deserialize;
use serde_json::{Value, json};
use ulb_core::registry::CORE;
use ulb_core::zone::data_access::{self as rules, CONNECTIONS_CLEAR, DataAccessError};
use ulb_core::{Classified, InformationClass};

use super::{Connection, OutboxHandler};
use crate::models::User;
use crate::org::load_tree;
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};
use crate::registry::{Call, Command, CommandFuture, Method, ShowsNoPersons};
use crate::zones::ZONE;

/// The clearance of one connection kind.
#[model(table = "data_connections")]
pub struct DataConnection {
    pub id: u64,
    pub kind: String,
    pub cleared_up_to: String,
    pub requested_up_to: Option<String>,
    pub requested_by: Option<u64>,
    /// What the row was decided for ([`KindSource::target`]); a row for
    /// another target counts as no row.
    pub target: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Which external system may get which class is configuration of the
/// intranet platform [D].
impl Classified for DataConnection {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Whether `kind` is a valid connection kind: 2 to 32 characters of `a-z`,
/// `0-9` and `-`, starting with a letter.
#[must_use]
pub fn kind_is_valid(kind: &str) -> bool {
    (2..=32).contains(&kind.len())
        && kind.starts_with(|first: char| first.is_ascii_lowercase())
        && kind
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// Every external connection kind declared anywhere, sorted, once each:
/// outbox handlers, scheduled flows, webhooks and the MCP door. A kind
/// declared by one inventory only (such as `grafana`, a scheduled flow) is
/// listed and clearable like the others.
#[must_use]
pub fn kinds() -> Vec<&'static str> {
    let external = |connection: Connection| match connection {
        Connection::External { kind, .. } => Some(kind),
        Connection::Internal => None,
    };
    let mut kinds: Vec<&'static str> = inventory::iter::<OutboxHandler>
        .into_iter()
        .filter_map(|handler| external(handler.connection))
        .chain(
            inventory::iter::<ScheduledFlow>
                .into_iter()
                .filter_map(|flow| external(flow.connection)),
        )
        .chain(
            inventory::iter::<crate::http::webhooks::Webhook>
                .into_iter()
                .filter_map(|hook| external(hook.connection)),
        )
        .chain(external(MCP_CLIENT))
        .collect();
    kinds.sort_unstable();
    kinds.dedup();
    kinds
}

/// The future of a [`KindSource`].
pub type KindsFuture = std::pin::Pin<Box<dyn Future<Output = laravel::Result<Vec<String>>> + Send>>;

/// The future of a [`KindSource::target`].
pub type TargetFuture = std::pin::Pin<Box<dyn Future<Output = laravel::Result<Option<String>>> + Send>>;

/// Connection kinds that come from configuration, not from a handler: one
/// per LLM provider of the BI platform (#415). The bundle that owns them
/// registers one with `inventory::submit!`; they are listed and cleared
/// like the handlers' kinds and start at V1 like every new kind.
pub struct KindSource {
    /// The bundle that owns the kinds.
    pub bundle: &'static str,
    /// The kinds configured now.
    pub kinds: fn() -> KindsFuture,
    /// What a clearance of the kind stands for (#912): a text that is
    /// another one whenever an account changed where the kind sends or
    /// which credential it sends, so a clearance and a waiting request
    /// hold only for what the two persons saw. `None` for a kind of
    /// another source, and for a kind no account can point elsewhere.
    pub target: fn(String) -> TargetFuture,
}

inventory::collect!(KindSource);

/// Every connection kind: the handlers' ([`kinds`]) and the configured
/// ones ([`KindSource`]), sorted, once each; an invalid name is left out.
///
/// # Errors
///
/// Database errors of a source.
pub async fn every_kind() -> laravel::Result<Vec<String>> {
    let mut every: Vec<String> = kinds().into_iter().map(str::to_owned).collect();
    for source in inventory::iter::<KindSource> {
        every.extend((source.kinds)().await?.into_iter().filter(|kind| kind_is_valid(kind)));
    }
    every.sort_unstable();
    every.dedup();
    Ok(every)
}

fn class(text: &str) -> InformationClass {
    // A stored value is always one of V1..V3; anything else counts as V1,
    // the closed side.
    text.parse().unwrap_or(InformationClass::V1)
}

/// What a clearance of `kind` stands for now: the first target a
/// [`KindSource`] names for it.
///
/// # Errors
///
/// Database errors of a source.
pub async fn target(kind: &str) -> laravel::Result<Option<String>> {
    for source in inventory::iter::<KindSource> {
        if let Some(target) = (source.target)(kind.to_owned()).await? {
            return Ok(Some(target));
        }
    }
    Ok(None)
}

/// The row of `kind` if it was decided for `target`, what the kind stands
/// for now: a clearance or a request for an endpoint or a credential that
/// was changed since is none.
async fn row(kind: &str, target: Option<&str>) -> laravel::Result<Option<DataConnection>> {
    Ok(db::query!("SELECT * FROM data_connections WHERE kind = {kind}")
        .select_one_as::<DataConnection>()
        .await?
        .filter(|row| row.target.as_deref() == target))
}

/// Kinds the platform sent to before the rule existed (#369; the AI door
/// answered intranet data too), cleared for
/// V2 until someone changes them [V]. No kind may join this list: a new
/// kind starts at V1 (`a_new_connection_kind_is_closed_until_cleared`).
pub const START: [(&str, InformationClass); 3] = [
    ("gitlab", InformationClass::V2),
    ("mail", InformationClass::V2),
    (MCP_KIND, InformationClass::V2),
];

/// The clearance of `kind` while it has no row: [`START`], else V1.
#[must_use]
pub fn start(kind: &str) -> InformationClass {
    START
        .iter()
        .find(|(known, _)| *known == kind)
        .map_or(InformationClass::V1, |(_, class)| *class)
}

/// The class `kind` is cleared for: its row, or its [`start`] clearance.
///
/// # Errors
///
/// Database errors.
pub async fn cleared(kind: &str) -> laravel::Result<InformationClass> {
    cleared_for(kind, target(kind).await?.as_deref()).await
}

/// The class `kind` is cleared for when it stands for `target`: for a
/// sender that holds the endpoint and credential it is about to use, so
/// that a change made since it read them counts for nothing.
///
/// # Errors
///
/// Database errors.
pub async fn cleared_for(kind: &str, target: Option<&str>) -> laravel::Result<InformationClass> {
    Ok(row(kind, target)
        .await?
        .map_or_else(|| start(kind), |row| class(&row.cleared_up_to)))
}

/// The reason an entry for `connection` is held, or `None` when it may be
/// sent. A database error holds it too: no clearance known, nothing sent.
pub async fn held(connection: Connection) -> Option<String> {
    let Connection::External { kind, carries } = connection else {
        return None;
    };
    match cleared(kind).await {
        Ok(cleared) if rules::may_transfer(ZONE, carries, cleared) => None,
        Ok(cleared) => Some(format!(
            "held: the connection `{kind}` is cleared up to {cleared}, the data is {carries} (data_access.connections.clear)"
        )),
        Err(error) => Some(format!("held: clearance of `{kind}` unknown: {error}")),
    }
}

/// The kind of the GitLab connection.
pub const GITLAB_KIND: &str = "gitlab";

/// GitLab, for intranet data (work items, wiki pages, catalog files).
pub const GITLAB: Connection = Connection::External {
    kind: GITLAB_KIND,
    carries: InformationClass::V2,
};

/// The mail server, for intranet data (tickets, appointments).
pub const MAIL: Connection = Connection::External {
    kind: "mail",
    carries: InformationClass::V2,
};

/// The kind of the MCP door.
pub const MCP_KIND: &str = "mcp-client";

/// AI clients over the MCP door (`POST /mcp`), for what an answer carries
/// (V2 unless the command names the service, `answers::ServiceAnswer`).
pub const MCP_CLIENT: Connection = Connection::External {
    kind: MCP_KIND,
    carries: InformationClass::V2,
};

/// The data flow of one queued job (#369): [`Connection::Internal`], or
/// the external system it reads from or sends to and the class of that
/// data. Declared with `inventory::submit!` next to the job.
#[derive(Debug)]
pub struct ScheduledFlow {
    /// The job's name, as in `#[job(name = ...)]`.
    pub job: &'static str,
    /// Where its data comes from or goes to.
    pub connection: Connection,
}

inventory::collect!(ScheduledFlow);

/// The declared flow of `job`, if any.
#[must_use]
pub fn flow(job: &str) -> Option<&'static ScheduledFlow> {
    inventory::iter::<ScheduledFlow>
        .into_iter()
        .find(|flow| flow.job == job)
}

/// Whether `job` may exchange its data now. A job without a declaration
/// never may; an external one only while its connection is cleared for
/// the data. A refusal is logged; the job then does nothing this run.
pub async fn admit(job: &str) -> bool {
    let reason = match flow(job) {
        None => Some(format!("held: the job `{job}` declares no ScheduledFlow")),
        Some(flow) => held(flow.connection).await,
    };
    match reason {
        None => true,
        Some(reason) => {
            tracing::warn!(job, %reason, "data flow held");
            false
        }
    }
}

/// `403` unless `user` holds [`CONNECTIONS_CLEAR`] on the root unit. An AI
/// client never acts with that key: clearing is a person's four-eyes
/// decision, not a model's.
async fn require_clear(user: &User) -> laravel::Result<()> {
    if answers::from_client() {
        return Err(laravel::abort_with(403, "an AI client does not clear AI connections"));
    }
    let tree = load_tree().await?;
    let root = tree
        .root()
        .ok_or_else(|| laravel::abort_with(403, "no organisation yet"))?;
    crate::roles::actor(user.id)
        .await?
        .require(&tree, CONNECTIONS_CLEAR, root)
        .map_err(|error| crate::roles::refused(&error))
}

async fn list(user: &User) -> laravel::Result<Value> {
    let mut connections = Vec::new();
    for kind in every_kind().await? {
        let kind = kind.as_str();
        let stored = row(kind, target(kind).await?.as_deref()).await?;
        let cleared_up_to = stored
            .as_ref()
            .map_or_else(|| start(kind), |row| class(&row.cleared_up_to));
        let requested_up_to = stored
            .as_ref()
            .and_then(|row| row.requested_up_to.as_deref())
            .map(class);
        let requested_by_you = stored.as_ref().is_some_and(|row| row.requested_by == Some(user.id));
        // Who asked for a raise is not named (RCH-02); the caller learns
        // only whether it was them.
        connections.push(json!({
            "kind": kind,
            "cleared_up_to": cleared_up_to.label(),
            "requested_up_to": requested_up_to.map(InformationClass::label),
            "requested_by_you": requested_by_you,
        }));
    }
    Ok(json!({ "connections": connections }))
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "data_access.connections.index",
        method: Method::Get,
        path: "/api/data-connections",
        status: 200,
        description: "Lists the external connection kinds the platform sends to (gitlab, mail, ...) with the \
            class each is cleared for and a pending raise. Needs data_access.connections.clear at the root, else 403.",
        input_schema: || json!({ "type": "object", "additionalProperties": false }),
        run: index,
    }
}

inventory::submit! {
    ShowsNoPersons {
        command: "data_access.connections.index",
        reason: "connection kinds and classes; who asked for a raise is never named, only whether it was the caller",
    }
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "data_access.connections.clear",
        method: Method::Put,
        path: "/api/data-connections/{kind}",
        status: 200,
        description: "Sets the class a connection kind is cleared for (V1, V2, V3 in zone V3). Lowering applies at \
            once. Raising needs a second person: the first call records the request (status `requested`), the same \
            call by another holder of data_access.connections.clear applies it (status `cleared`). 403 without the \
            key at the root, 404 for an unknown kind, 422 for a class the zone does not admit.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "kind": { "type": "string", "description": "Connection kind, e.g. `gitlab`" },
                "class": { "type": "string", "enum": ["V1", "V2", "V3"], "description": "The class to clear it for" },
            },
            "required": ["kind", "class"],
            "additionalProperties": false,
        }),
        run: clear,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Clearing {
    kind: String,
    class: String,
}

fn index(call: Call) -> CommandFuture {
    Box::pin(async move {
        require_clear(&call.user).await?;
        list(&call.user).await
    })
}

fn clear(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: Clearing = call.input()?;
        require_clear(&call.user).await?;
        let Some(kind) = every_kind().await?.into_iter().find(|kind| *kind == input.kind) else {
            return Err(laravel::abort_with(
                404,
                format!("unknown connection kind `{}`", input.kind),
            ));
        };
        let kind = kind.as_str();
        let to: InformationClass = input
            .class
            .parse()
            .map_err(|error: ulb_core::UnknownClass| laravel::abort_with(422, error.to_string()))?;
        let target = target(kind).await?;
        let stored = row(kind, target.as_deref()).await?;
        let from = stored
            .as_ref()
            .map_or_else(|| start(kind), |row| class(&row.cleared_up_to));
        let second_person = stored.as_ref().is_some_and(|row| {
            row.requested_up_to.as_deref() == Some(to.label()) && row.requested_by.is_some_and(|by| by != call.user.id)
        });
        let user = call.user.id.cast_signed();
        let now = laravel::now().timestamp();
        let label = to.label();
        match rules::check_clearance_change(ZONE, from, to, second_person) {
            Ok(()) => {
                db::query!(
                    "INSERT INTO data_connections (kind, cleared_up_to, requested_up_to, requested_by, target, created_at, updated_at)
                     VALUES ({kind}, {label}, NULL, NULL, {target}, {now}, {now})
                     ON CONFLICT (kind) DO UPDATE SET cleared_up_to = EXCLUDED.cleared_up_to,
                         requested_up_to = NULL, requested_by = NULL, target = EXCLUDED.target,
                         updated_at = EXCLUDED.updated_at"
                )
                .update()
                .await?;
                links::refresh_kind(kind).await?;
                Ok(json!({ "kind": kind, "status": "cleared", "cleared_up_to": label }))
            }
            Err(DataAccessError::SecondPersonNeeded) => {
                let from = from.label();
                db::query!(
                    "INSERT INTO data_connections (kind, cleared_up_to, requested_up_to, requested_by, target, created_at, updated_at)
                     VALUES ({kind}, {from}, {label}, {user}, {target}, {now}, {now})
                     ON CONFLICT (kind) DO UPDATE SET cleared_up_to = CASE
                             WHEN data_connections.target IS DISTINCT FROM EXCLUDED.target THEN EXCLUDED.cleared_up_to
                             ELSE data_connections.cleared_up_to END,
                         requested_up_to = EXCLUDED.requested_up_to, requested_by = EXCLUDED.requested_by,
                         target = EXCLUDED.target, updated_at = EXCLUDED.updated_at"
                )
                .update()
                .await?;
                Ok(json!({ "kind": kind, "status": "requested", "cleared_up_to": from, "requested_up_to": label }))
            }
            Err(error) => Err(laravel::abort_with(422, error.to_string())),
        }
    })
}

inventory::submit! {
    DemoSet {
        key: "core-connections",
        depends_on: &[],
        description: "Clearances of the connections GitLab and mail (V2), as rows the operator sees",
        seed: seed_demo,
    }
}

/// Stores the start clearance of every [`START`] kind as a row; an existing
/// row (a clearance someone set) stays as it is.
fn seed_demo(_context: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async move {
        let now = laravel::now().timestamp();
        for (kind, class) in START {
            let label = class.label();
            db::query!(
                "INSERT INTO data_connections (kind, cleared_up_to, created_at, updated_at)
                 VALUES ({kind}, {label}, {now}, {now}) ON CONFLICT (kind) DO NOTHING"
            )
            .update()
            .await?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ulb_core::{Definition, Zone};

    #[test]
    fn connection_kinds_are_short_lower_case_names() {
        for kind in ["gitlab", "mail", "mcp-client", "s3", "ab"] {
            assert!(kind_is_valid(kind), "{kind}");
        }
        for kind in [
            "",
            "a",
            "Git",
            "git lab",
            "git_lab",
            "1mail",
            "-x",
            &"a".repeat(33),
            "gitläb",
        ] {
            assert!(!kind_is_valid(kind), "{kind}");
        }
        assert!(kind_is_valid(&"a".repeat(32)));
    }

    #[test]
    fn only_the_kinds_before_the_rule_start_above_open_data() {
        // The MCP door answered intranet data before the rule (#369), like
        // GitLab and mail; no other kind joins.
        assert_eq!(START.len(), 3, "no kind joins the start list");
        assert_eq!(start("gitlab"), InformationClass::V2);
        assert_eq!(start("mail"), InformationClass::V2);
        assert_eq!(start("mcp-client"), InformationClass::V2);
        assert_eq!(start("grafana"), InformationClass::V1);
        assert_eq!(start(""), InformationClass::V1);
    }

    #[test]
    fn an_unknown_stored_class_counts_as_open_data_only() {
        assert_eq!(class("V2"), InformationClass::V2);
        assert_eq!(class("V3"), InformationClass::V3);
        assert_eq!(class("V9"), InformationClass::V1);
        assert_eq!(class(""), InformationClass::V1);
    }

    #[test]
    fn data_connections_are_intranet_rows_of_zone_n() {
        assert_eq!(
            Definition::of::<DataConnection>("data_connections").check(Zone::N),
            Ok(InformationClass::V2)
        );
    }
}
