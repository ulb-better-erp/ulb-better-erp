//! Requirements as artifacts `REQ-<id>` (#11 references), their writers for
//! the four-eyes rule of the bundle `approvals`, and the workflow
//! post-function that records the released version.

use std::collections::BTreeSet;

use ulb_core::InformationClass;

use super::{KEY, PREFIX, Requirement, RequirementVersion};
use crate::bundles::approvals::{WriterSource, WritersFuture};
use crate::bundles::workflows::{HookCall, HookFuture, PostHook};
use crate::references::{ArtifactType, Badge, Lookup, ResolveFuture};

inventory::submit! {
    ArtifactType {
        prefix: PREFIX,
        bundle: KEY,
        label: "Anforderung",
        class: InformationClass::V2,
        resolve,
    }
}

fn resolve(lookup: Lookup) -> ResolveFuture {
    Box::pin(async move {
        let rows = Requirement::query()
            .filter(Requirement::id.is_in(&lookup.numbers))
            .get()
            .await?;
        let mut badges = Vec::with_capacity(rows.len());
        for row in rows {
            if crate::spaces::find_visible(lookup.user_id, row.space_id)
                .await?
                .is_some()
            {
                badges.push((
                    row.id,
                    Badge {
                        summary: match row.released_version {
                            Some(released) => {
                                format!(
                                    "Anforderung, Version {}, freigegeben: Version {released}",
                                    row.current_version
                                )
                            }
                            None => format!("Anforderung, Version {}, noch nicht freigegeben", row.current_version),
                        },
                        title: row.title,
                        url: format!("/requirements/{}", row.id),
                        class: InformationClass::V2,
                        space: Some(row.space_id),
                    },
                ));
            }
        }
        Ok(badges)
    })
}

inventory::submit! {
    WriterSource { prefix: PREFIX, bundle: KEY, writers }
}

/// Who created the requirement and every author of a version.
fn writers(number: u64) -> WritersFuture {
    Box::pin(async move {
        let mut writers = BTreeSet::new();
        if let Some(requirement) = Requirement::find(number).await? {
            writers.insert(requirement.created_by);
        }
        let versions = RequirementVersion::query()
            .filter(RequirementVersion::requirement_id.eq(number))
            .get()
            .await?;
        writers.extend(versions.iter().map(|version| version.author_id));
        Ok(writers)
    })
}

/// Key of the post-function that records the released version.
pub const RELEASE: &str = "requirements.release";

inventory::submit! {
    PostHook {
        key: RELEASE,
        bundle: KEY,
        description: "Records the newest version of the requirement as the released one (put it on the transition \
            that needs approvals.approved).",
        run: run_release,
    }
}

fn run_release(call: HookCall) -> HookFuture {
    Box::pin(async move {
        let number = call
            .artifact
            .strip_prefix(PREFIX)
            .and_then(|rest| rest.strip_prefix('-'))
            .and_then(|number| number.parse::<u64>().ok());
        match number {
            Some(number) => super::release(number).await,
            None => Ok(()),
        }
    })
}
