//! The console doors of pipelines (#421, PIPE-03): `bi:pipelines:import`
//! and `bi:pipelines:export` act as one account, with exactly its rights
//! and clearance, like the REST and MCP commands they share their code
//! with.

use laravel::console::{Console, command};

use super::pipelines::{export, import};
use crate::identity::account::normalize_email;
use crate::models::User;

/// The account `email`, or the message why there is none: a disabled
/// account acts at no door (I7), so here neither.
async fn account(email: &str) -> laravel::Result<Result<User, String>> {
    let email = normalize_email(email);
    Ok(User::first_where(User::email.eq(&email))
        .await?
        .filter(|user| user.disabled_at.is_none())
        .ok_or_else(|| format!("There is no active account `{email}`.")))
}

/// The message of a refusal: the text of `422` and `403`, one sentence for
/// `404`, so hidden and missing read alike.
fn refusal(error: &laravel::Error) -> String {
    let text = error.to_string();
    if error.status() == 404 || text.trim().is_empty() {
        "No such pipeline or version, or not visible to this account.".to_owned()
    } else {
        text
    }
}

/// Save a pipeline file (Python, format ulb-pipeline/1) as the next version, as an account.
#[command("bi:pipelines:import")]
pub async fn bi_pipelines_import(
    /// The file to read.
    file: String,
    /// The account that saves: its rights and clearance apply.
    #[arg(long = "as")]
    author: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    let user = match account(&author).await? {
        Ok(user) => user,
        Err(problem) => {
            console.error(problem);
            return Ok(1);
        }
    };
    let Ok(text) = std::fs::read_to_string(&file) else {
        console.error(format!("The file `{file}` cannot be read."));
        return Ok(1);
    };
    match import(user.id, &text).await {
        Ok(saved) => {
            console.success(format!("Pipeline `{}` saved as version {}.", saved.key, saved.version));
            Ok(0)
        }
        Err(error) => {
            console.error(refusal(&error));
            Ok(1)
        }
    }
}

/// Print the canonical file of a pipeline version (the latest by default), as an account.
#[command("bi:pipelines:export")]
pub async fn bi_pipelines_export(
    /// The pipeline's key.
    key: String,
    /// The account that reads: its rights and clearance apply.
    #[arg(long = "as")]
    reader: String,
    /// The version; the latest when left out.
    #[arg(long)]
    version: Option<i64>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let user = match account(&reader).await? {
        Ok(user) => user,
        Err(problem) => {
            console.error(problem);
            return Ok(1);
        }
    };
    match export(user.id, &key, version).await {
        Ok(file) => {
            console.line(file.file.trim_end_matches('\n'));
            Ok(0)
        }
        Err(error) => {
            console.error(refusal(&error));
            Ok(1)
        }
    }
}
