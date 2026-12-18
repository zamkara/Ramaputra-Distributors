//! Where the time goes at start, for measuring: `RPD_TRACE=1 distributor` prints the milliseconds since the process began at
//! each step. Nothing is printed, and nothing is read, without it.

use std::sync::OnceLock;
use std::time::Instant;

static START: OnceLock<Instant> = OnceLock::new();
static ON: OnceLock<bool> = OnceLock::new();

/// The first call fixes time zero: call it first in `main`.
pub fn begin() {
    START.get_or_init(Instant::now);
}

pub fn step(name: &str) {
    if *ON.get_or_init(|| std::env::var_os("RPD_TRACE").is_some()) {
        let start = START.get_or_init(Instant::now);
        eprintln!("[trace] {:>6.1} ms  {name}", start.elapsed().as_secs_f64() * 1000.0);
    }
}
