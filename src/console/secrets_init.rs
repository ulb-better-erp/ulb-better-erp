use std::path::Path;

use laravel::console::{Console, command};
use ulb_core::secrets::{Database, Groups, random32, tighten, write_missing};

/// Write the missing secrets of a single-host installation; existing files are kept.
#[command("secrets:init")]
async fn secrets_init(
    console: &mut Console,
    #[arg(long, default_value = "/run/ulb-secrets")] dir: String,
    #[arg(long, default_value = "db")] db_host: String,
    #[arg(long, default_value = "ulb")] db_name: String,
    /// Hand each reader's files to its group (#598); this command must be a
    /// member of them (Compose `group_add`).
    #[arg(long)]
    groups: bool,
) -> u8 {
    let database = Database {
        host: &db_host,
        name: &db_name,
    };
    let groups = groups.then_some(Groups::COMPOSE);
    let dir = Path::new(&dir);
    // Files of an installation written before #598 are closed on the next start.
    let result = write_missing(dir, random32, &database, groups.as_ref()).map_err(|error| error.to_string());
    let result = result.and_then(|written| {
        let tightened = tighten(dir, groups.as_ref()).map_err(|error| error.to_string())?;
        // A file just written has its access already; `tighten` names only the others.
        Ok((written, tightened))
    });
    match result {
        Ok((written, tightened)) => {
            for name in written {
                console.line(format!("created {name}"));
            }
            for name in tightened {
                console.line(format!("tightened {name}"));
            }
            0
        }
        Err(error) => {
            console.error(error);
            1
        }
    }
}
