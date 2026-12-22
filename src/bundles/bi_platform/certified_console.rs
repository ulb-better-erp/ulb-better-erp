//! Operator command `bi:dashboards:import` (#417): imports the certified
//! dashboards of the build (`bi/dashboards/`), never automatically.

use laravel::console::{Console, command};

use crate::identity::account::normalize_email;
use crate::models::User;

/// Import the certified dashboards of `bi/dashboards/` (new files are
/// created, changed files get a new version).
#[command("bi:dashboards:import")]
pub async fn bi_dashboards_import(
    /// The account the versions are saved in the name of: its e-mail.
    #[arg(long)]
    author: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    // A disabled account acts at no door (I7), so here neither.
    let email = normalize_email(&author);
    let Some(author) = User::first_where(User::email.eq(&email))
        .await?
        .filter(|user| user.disabled_at.is_none())
    else {
        console.error(format!("`--author {email}`: no active account with that e-mail."));
        return Ok(1);
    };
    let outcomes = super::import(super::FILES, "", author.id).await?;
    let mut failed = false;
    for outcome in &outcomes {
        match (&outcome.problem, outcome.imported) {
            (Some(problem), _) => {
                failed = true;
                console.error(problem.clone());
            }
            (None, Some(imported)) => console.success(format!(
                "{}: {imported:?} in space {}",
                outcome.path,
                outcome.space.as_deref().unwrap_or_default()
            )),
            (None, None) => {}
        }
    }
    if outcomes.is_empty() {
        console.info("No files in bi/dashboards/.");
    }
    Ok(u8::from(failed))
}
