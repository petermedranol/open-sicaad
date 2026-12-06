mod create_platform_admin;
mod seed_demo;
mod seed_e2e;

use laravel::schedule::{self, Schedule};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.call(crate::auth::maintenance::prune).hourly();
}
