mod demo_seed;
mod healthcheck;
mod inspire;
mod keycloak_realm;
mod live_check;
mod secrets_init;

use laravel::schedule::{self, Schedule};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("inspire").hourly();
}
