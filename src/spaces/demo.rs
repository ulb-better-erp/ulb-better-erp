//! Demo set `core-spaces`: one space for each demo team.
//!
//! A team holds one space. When a team already has one under another name
//! (the e2e setup names it "Raum Team 1.1.1"), the demo keeps it, so other
//! demo sets find a demo space through its team: [`demo_space`].

use ulb_core::InformationClass;

use super::{Space, create_space};
use crate::org::unit_by_ref;
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};

/// Team, space name, information class.
const SPACES: [(&str, &str, InformationClass); 3] = [
    ("Team 1.1.1", "Katalogdienste", InformationClass::V2),
    ("Team 1.1.2", "Digitale Sammlungen", InformationClass::V2),
    ("Team A.1", "Offene Lehrmaterialien", InformationClass::V1),
];

inventory::submit! {
    DemoSet {
        key: "core-spaces",
        depends_on: &["core-org"],
        description: "A space for each demo team",
        seed: seed_spaces,
    }
}

fn seed_spaces(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        for (team, name, class) in SPACES {
            let team = unit_by_ref(team)
                .await?
                .map_err(|problem| laravel::abort_with(500, problem))?;
            if Space::query().filter(Space::team_id.eq(team.id)).count().await? == 0 {
                create_space(team.id, name, class).await?;
            }
        }
        Ok(())
    })
}

/// The space of the demo team that `name` stands for in [`SPACES`],
/// whatever that space is called.
///
/// # Errors
///
/// `name` is no demo space, or its team has no space (500).
pub async fn demo_space(name: &str) -> laravel::Result<Space> {
    let team = SPACES
        .iter()
        .find(|(_, space, _)| *space == name)
        .map(|(team, ..)| *team);
    let space = match team {
        Some(team) => match unit_by_ref(team).await? {
            Ok(unit) => Space::first_where(Space::team_id.eq(unit.id)).await?,
            Err(_) => None,
        },
        None => None,
    };
    space.ok_or_else(|| laravel::abort_with(500, format!("demo space `{name}` is missing")))
}
