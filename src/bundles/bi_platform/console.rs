//! The console doors of pipelines (#421, PIPE-03): `bi:pipelines:import`
//! and `bi:pipelines:export` act as one account, with exactly its rights
//! and clearance, like the REST and MCP commands they share their code
//! with.

use laravel::console::{Console, command};

use super::pipelines::{export, import};
use crate::identity::account::normalize_email;
use crate::models::User;
use crate::registry::reader::issue;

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

/// Issue the read-only token of Airflow's technical account and write it to
/// `--file` (the volume Airflow reads, `compose.bi.yaml`), never to the
/// screen. An earlier token stops working. The account reads only what its
/// roles let it see: give it `bi_platform.pipelines.view` and the clearance
/// of the pipelines' sources.
#[command("bi:airflow-token")]
pub async fn bi_airflow_token(
    /// Email address of the technical account (created if missing).
    email: String,
    /// The file to write, such as `/run/bi-airflow/ulb_api_token`.
    #[arg(long)]
    file: String,
    /// Display name of a new account.
    #[arg(long, default_value = "Airflow (BI)")]
    name: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    // The draft comes first: a file Airflow could not read, or could not
    // be written at all, must not cost the token that works now.
    let draft = match Draft::open(&file) {
        Ok(draft) => draft,
        Err(error) => {
            console.error(format!("The token could not be written to `{file}`: {error}"));
            return Ok(1);
        }
    };
    let token = match issue(&email, &name).await? {
        Ok(token) => token,
        Err(refusal) => {
            console.error(refusal.to_string());
            return Ok(1);
        }
    };
    if let Err(error) = draft.finish(&token) {
        console.error(format!(
            "The token could not be written to `{file}`: {error}; the earlier token no longer works, run again"
        ));
        return Ok(1);
    }
    console.success(format!(
        "Airflow's token of `{}` written to `{file}`; an earlier one no longer works.",
        normalize_email(&email)
    ));
    Ok(0)
}

/// The next token file: `{path}.new`, readable by owner and group only
/// (Airflow reads it through its group), renamed to `path` once written.
/// Dropped unfinished, it removes itself, so no token stays behind.
struct Draft {
    file: std::fs::File,
    draft: String,
    path: String,
}

impl Draft {
    /// Creates the draft and refuses it unless it carries the group of its
    /// directory: the group Airflow reads through (setgid directory).
    fn open(path: &str) -> std::io::Result<Self> {
        use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _};
        let draft = format!("{path}.new");
        let _ = std::fs::remove_file(&draft);
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o440)
            .open(&draft)?;
        let draft = Self {
            file,
            draft,
            path: path.to_owned(),
        };
        let dir = std::path::Path::new(&draft.draft)
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or(std::path::Path::new("."));
        let (own, wanted) = (draft.file.metadata()?.gid(), std::fs::metadata(dir)?.gid());
        if own != wanted {
            return Err(std::io::Error::other(format!(
                "it would belong to group {own}, not to group {wanted} of its directory; give the directory the setgid bit"
            )));
        }
        Ok(draft)
    }

    fn finish(mut self, token: &str) -> std::io::Result<()> {
        use std::io::Write as _;
        self.file.write_all(token.as_bytes())?;
        self.file.sync_all()?;
        std::fs::rename(&self.draft, &self.path)?;
        self.draft.clear();
        Ok(())
    }
}

impl Drop for Draft {
    fn drop(&mut self) {
        if !self.draft.is_empty() {
            let _ = std::fs::remove_file(&self.draft);
        }
    }
}
