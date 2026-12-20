//! Submissions by stakeholders (#74, ANF-11): a space opens an intake, a
//! door for accounts outside its team; any signed-in account submits a
//! requirement through an open intake without any right in the space.
//!
//! * **Open or close an intake:** `spaces.manage` on the space's team, like
//!   a ticket desk; the intake has its own name, so a submitter never
//!   learns the space's.
//! * **Submit:** a new requirement in the intake's space, its first version
//!   by the submitter. It starts in the requirement's workflow like any
//!   other, and the submitter, as author of a version, is one of its
//!   writers: they never approve it. A submission carries no images
//!   (files of a space the submitter cannot read).
//! * **Read:** the submitter reads their own submissions (and nothing else
//!   of the space); `404` alike for a closed, switched-off and unknown
//!   intake.

use laravel::db;
use serde::Serialize;
use serde_json::Value;
use ulb_bundle_requirements as rules;
use ulb_core::{Classified, InformationClass};

use super::{Detail, KEY, RequirementIntake, RequirementSubmission, refused, show};
use crate::spaces::{SPACES_MANAGE, Space};

/// An intake's name and state: intranet data like the space [D].
impl Classified for RequirementIntake {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Who submitted which requirement: intranet data; the account is an id,
/// never shown by this bundle [D].
impl Classified for RequirementSubmission {
    const CLASS: InformationClass = InformationClass::V2;
}

/// An intake as the views show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IntakeView {
    pub id: u64,
    pub name: String,
    pub open: bool,
}

impl From<RequirementIntake> for IntakeView {
    fn from(intake: RequirementIntake) -> Self {
        Self {
            id: intake.id,
            name: intake.name,
            open: intake.open,
        }
    }
}

fn not_found() -> laravel::Error {
    laravel::abort_with(404, "no open intake")
}

/// The intake of `space`, open or closed, if it has one.
///
/// # Errors
///
/// A database error.
pub async fn intake_of(space: &Space) -> laravel::Result<Option<IntakeView>> {
    Ok(RequirementIntake::query()
        .filter(RequirementIntake::space_id.eq(space.id))
        .first()
        .await?
        .map(IntakeView::from))
}

/// Names `space`'s intake and opens or closes it.
///
/// # Errors
///
/// `404` for a hidden space, `403` without `spaces.manage` on its team,
/// `422` for a bad name; a database error.
pub async fn update_intake(user_id: u64, space_id: u64, name: &str, open: bool) -> laravel::Result<IntakeView> {
    let space = crate::spaces::require_visible(user_id, space_id).await?;
    let tree = crate::org::load_tree().await?;
    crate::roles::require(user_id, &tree, SPACES_MANAGE, space.team_id).await?;
    let name = rules::check_intake_name(name).map_err(|problem| refused(&[format!("name: {problem}")]))?;
    let now = laravel::now().timestamp();
    let space_id = space.id;
    // One statement, so two managers saving at once never collide on the
    // unique space.
    db::query!(
        "INSERT INTO requirement_intakes (space_id, name, open, created_at, updated_at)
         VALUES ({space_id}, {name}, {open}, {now}, {now})
         ON CONFLICT (space_id) DO UPDATE SET name = EXCLUDED.name, open = EXCLUDED.open,
         updated_at = EXCLUDED.updated_at"
    )
    .statement()
    .await?;
    intake_of(&space)
        .await?
        .ok_or_else(|| laravel::abort_with(500, "the intake was not stored"))
}

/// The open intakes every signed-in account may submit to: open, and the
/// bundle on in the space; sorted by name.
///
/// # Errors
///
/// A database error.
pub async fn open_intakes() -> laravel::Result<Vec<IntakeView>> {
    let switches = crate::registry::all_switches().await?;
    let mut intakes: Vec<IntakeView> = RequirementIntake::query()
        .filter(RequirementIntake::open.eq(true))
        .get()
        .await?
        .into_iter()
        .filter(|intake| ulb_core::registry::is_on(KEY, Some(intake.space_id), &switches, &crate::registry::depends_on))
        .map(IntakeView::from)
        .collect();
    intakes.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)));
    Ok(intakes)
}

/// The open intake `id`, else `404`. Whether the bundle is on in its space
/// is checked by the door through [`space_of_intake`].
///
/// # Errors
///
/// `404`; a database error.
pub async fn open_intake(id: u64) -> laravel::Result<RequirementIntake> {
    RequirementIntake::find(id)
        .await?
        .filter(|intake| intake.open)
        .ok_or_else(not_found)
}

/// The space of intake `id`, for the switch check of the doors; `404` for
/// an unknown intake.
///
/// # Errors
///
/// `404`; a database error.
pub async fn space_of_intake(id: u64) -> laravel::Result<u64> {
    Ok(RequirementIntake::find(id).await?.ok_or_else(not_found)?.space_id)
}

/// Submits a requirement through intake `intake_id` as `user_id`, who
/// needs no right in the space.
///
/// # Errors
///
/// `404` for a closed or unknown intake (a switched-off space is refused
/// at the door, [`space_of_intake`]), `422` with every
/// problem of title and sections (images included); a database error.
pub async fn submit(user_id: u64, intake_id: u64, title: &str, sections: &Value) -> laravel::Result<Detail> {
    let intake = open_intake(intake_id).await?;
    let title = rules::check_title(title);
    let sections = rules::check_content(sections);
    let mut problems = Vec::new();
    if let Err(problem) = &title {
        problems.push(format!("title: {problem}"));
    }
    match &sections {
        Err(found) => problems.extend(found.iter().cloned()),
        Ok(sections) => problems.extend(rules::submission_problems(sections)),
    }
    let (Ok(title), Ok(sections), true) = (title, sections, problems.is_empty()) else {
        return Err(refused(&problems));
    };
    let space = crate::spaces::Space::find(intake.space_id)
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    let class = crate::references::classes::check(
        &crate::references::classes::Asked::default(),
        crate::spaces::class_of(&space),
        ulb_core::InformationClass::V3,
    )
    .await?;
    let id = super::insert(intake.space_id, &title, &sections, user_id, Some(intake.id), &class).await?;
    show(user_id, id, None).await
}
