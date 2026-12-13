//! Operator command: create a team's space from the console, for setup and
//! demos, before roles (#9) bring an operator role.

use laravel::console::{Console, command};

use super::create_space;
use crate::org::unit_by_ref;

/// Create the space of a team.
#[command("space:create")]
pub async fn space_create(
    /// The space's name.
    name: String,
    /// The team: unit id or its exact, unique name.
    #[arg(long)]
    team: String,
    /// Information class: V1, V2 (default) or V3 (zone V3 only).
    #[arg(long, default_value = "V2")]
    class: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    let Ok(class) = class.parse() else {
        console.error(format!("`--class {class}`: use V1, V2 or V3."));
        return Ok(1);
    };
    let team = match unit_by_ref(&team).await? {
        Ok(team) => team,
        Err(problem) => {
            console.error(problem);
            return Ok(1);
        }
    };
    match create_space(team.id, &name, class).await {
        Ok(space) => {
            console.success(format!(
                "Space {} `{}` created for team `{}`.",
                space.id, space.name, team.name
            ));
            Ok(0)
        }
        Err(error) => {
            console.error(error.to_string());
            Ok(1)
        }
    }
}
