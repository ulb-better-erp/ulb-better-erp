//! The checks of the workflow registries (#38, #39, #44, TKT-07) find what
//! they promise: this test program alone registers a hook, a hook
//! condition, a chooser and a feedback receiver twice, and one of each key
//! that is no valid key. The other test programs assert that the real
//! registrations have no problems; here the checks must name every
//! planted one, and nothing else.

use app::bundles::workflows::{
    self, ChooseFuture, ConditionCall, ConditionFuture, ConditionHook, FeedbackCall, FeedbackSink, HookCall,
    HookFuture, PostHook, WorkflowChooser,
};

fn run(_: HookCall) -> HookFuture {
    Box::pin(async { Ok(()) })
}

fn holds(_: ConditionCall) -> ConditionFuture {
    Box::pin(async { Ok(true) })
}

fn choose(_: u64) -> ChooseFuture {
    Box::pin(async { Ok(None) })
}

fn deliver(_: FeedbackCall) -> HookFuture {
    Box::pin(async { Ok(()) })
}

inventory::submit! { PostHook { key: "planted.twice", bundle: "workflows", description: "first", run } }
inventory::submit! { PostHook { key: "planted.twice", bundle: "workflows", description: "second", run } }
inventory::submit! { PostHook { key: "Planted Hook", bundle: "workflows", description: "invalid", run } }

inventory::submit! { ConditionHook { key: "planted.twice", bundle: "workflows", description: "first", holds } }
inventory::submit! { ConditionHook { key: "planted.twice", bundle: "workflows", description: "second", holds } }
inventory::submit! { ConditionHook { key: "9planted", bundle: "workflows", description: "invalid", holds } }

inventory::submit! { WorkflowChooser { prefix: "ZZ", bundle: "workflows", choose } }
inventory::submit! { WorkflowChooser { prefix: "ZZ", bundle: "workflows", choose } }

inventory::submit! { FeedbackSink { prefix: "ZZ", bundle: "workflows", run: deliver } }
inventory::submit! { FeedbackSink { prefix: "ZZ", bundle: "workflows", run: deliver } }

#[test]
fn a_hook_key_twice_or_invalid_is_named() {
    assert_eq!(
        workflows::hook_problems(),
        [
            "post-function hook `Planted Hook` has no valid key",
            "post-function hook `planted.twice` is registered twice",
        ]
    );
}

#[test]
fn a_condition_key_twice_or_invalid_is_named() {
    assert_eq!(
        workflows::condition_problems(),
        [
            "condition hook `9planted` has no valid key",
            "condition hook `planted.twice` is registered twice",
        ]
    );
}

#[test]
fn an_artifact_type_with_two_choosers_is_named_once() {
    assert_eq!(
        workflows::chooser_problems(),
        ["workflow chooser of artifact type `ZZ` is registered twice"]
    );
}

#[test]
fn an_artifact_type_with_two_feedback_receivers_is_named_once() {
    assert_eq!(
        workflows::feedback_problems(),
        ["feedback for artifact type `ZZ` is registered twice"]
    );
}
