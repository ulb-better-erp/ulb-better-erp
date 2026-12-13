//! A wrong declaration stops the start: `registry::check` (run at boot)
//! reports every problem of every kind, the core's rules and each bundle's
//! own [`DeclarationCheck`]. This binary registers one wrong declaration of
//! each kind, so it never boots an application; the other test binaries
//! prove that the real declarations pass.

use app::bundles::mail_gateway::{InboundSubscriber, SubscriberFuture};
use app::registry::{self, Call, Command, CommandFuture, DeclarationCheck, Method};
use serde_json::{Value, json};
use ulb_core::outbox::Outcome;

fn take(_inbound: app::bundles::mail_gateway::Inbound) -> SubscriberFuture {
    Box::pin(async { Outcome::Delivered })
}

/// The longest valid name (40 characters) and the shortest too long one.
const LONGEST: &str = "a234567890123456789012345678901234567890";
const TOO_LONG: &str = "a2345678901234567890123456789012345678901";

inventory::submit! { InboundSubscriber { name: LONGEST, run: take } }
inventory::submit! { InboundSubscriber { name: "z_0", run: take } }
inventory::submit! { InboundSubscriber { name: TOO_LONG, run: take } }
inventory::submit! { InboundSubscriber { name: "", run: take } }
inventory::submit! { InboundSubscriber { name: "Bad-Name", run: take } }
inventory::submit! { InboundSubscriber { name: "twice", run: take } }
inventory::submit! { InboundSubscriber { name: "twice", run: take } }

fn untyped_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "fine": { "type": "string" }, "field": Value::Null },
        "additionalProperties": false,
    })
}

fn never(_call: Call) -> CommandFuture {
    Box::pin(async { Ok(Value::Null) })
}

inventory::submit! {
    Command {
        bundle: "core", name: "declarations.untyped", method: Method::Post, path: "/api/declarations-untyped",
        status: 200, description: "Fixture of tests/declarations.rs", input_schema: untyped_schema, run: never,
    }
}

fn reports_one() -> Vec<String> {
    vec!["one problem".to_owned()]
}

inventory::submit! { DeclarationCheck { bundle: "declarations-fixture", problems: reports_one } }

#[test]
fn every_wrong_declaration_is_reported_and_nothing_else() {
    let rule = "is not 1 to 40 of a-z, 0-9, _";
    let mut expected = vec![
        "command `declarations.untyped`: input property `field` must be an object with \"type\" of string, \
         integer, number, boolean, object, array or null"
            .to_owned(),
        "bundle `declarations-fixture`: one problem".to_owned(),
        format!("bundle `mail-gateway`: inbound subscriber name `` {rule}"),
        format!("bundle `mail-gateway`: inbound subscriber name `Bad-Name` {rule}"),
        format!("bundle `mail-gateway`: inbound subscriber name `{TOO_LONG}` {rule}"),
        "bundle `mail-gateway`: inbound subscriber `twice` is registered twice".to_owned(),
    ];
    let mut reported: Vec<String> = registry::check()
        .expect_err("wrong declarations stop the start")
        .lines()
        .map(str::to_owned)
        .collect();
    expected.sort();
    reported.sort();
    assert_eq!(reported, expected);
}
