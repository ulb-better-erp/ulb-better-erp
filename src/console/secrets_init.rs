use std::path::Path;

use laravel::console::{Console, command};
use ulb_core::secrets::{Database, Groups, random32, write_missing};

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
    // Stub for the red tests of #598: `tighten` not yet called.
    let groups = groups.then_some(Groups::COMPOSE);
    match write_missing(Path::new(&dir), random32, &database, groups.as_ref()) {
        Ok(written) => {
            for name in written {
                console.line(format!("created {name}"));
            }
            0
        }
        Err(error) => {
            console.error(error.to_string());
            1
        }
    }
}
