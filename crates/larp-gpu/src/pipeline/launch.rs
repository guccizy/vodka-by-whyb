//! Where the start of the title stands, for a mod that draws a loading
//! screen of its own over it: `LARP_LAUNCH=<stage> <made> <of>` in this
//! process's environment, kept up to date by the pipelines' progress thread.
//!
//! Stages: `menu` (the title stands at its first menu or before it),
//! `world` (Start was pressed, its world is being loaded).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

static PRESSED: AtomicBool = AtomicBool::new(false);
static DRAINED: AtomicBool = AtomicBool::new(false);

/// The title's first menu was left: its world is being loaded.
pub fn pressed() {
    PRESSED.store(true, Ordering::Release);
}

pub fn was_pressed() -> bool {
    PRESSED.load(Ordering::Acquire)
}

/// The pipelines queued at the start are all made.
pub fn drained() -> bool {
    DRAINED.load(Ordering::Acquire)
}

fn words(pressed: bool, made: u64, of: u64) -> String {
    format!("{} {made} {of}", if pressed { "world" } else { "menu" })
}

/// `hold`: those queued at the start are not all made yet.
pub(super) fn publish(made: u64, of: u64, hold: bool) {
    static LAST: Mutex<String> = Mutex::new(String::new());
    if !hold {
        DRAINED.store(true, Ordering::Release);
    }
    // Between two batches there is nothing left to make.
    let (made, of) = if hold || made < of { (made, of) } else { (1, 1) };
    let now = words(was_pressed(), made, of);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if *last != now {
        // SAFETY: Windows keeps its own lock on the environment.
        unsafe { std::env::set_var("LARP_LAUNCH", &now) };
        *last = now;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_words_a_mod_reads() {
        assert_eq!(super::words(false, 3, 10), "menu 3 10");
        assert_eq!(super::words(true, 1, 1), "world 1 1");
    }
}
