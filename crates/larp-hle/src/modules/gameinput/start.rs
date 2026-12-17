//! Presses A for the player at the title's first menu, `LARP_PRESS_START=1`:
//! a launcher that was told which server to join sets it, so one press of its
//! Play leads all the way there. It stops for good once the title loads its
//! world, when the settings menu is open, and after [`GIVE_UP`] with every
//! pipeline made: the player then presses it themselves.

use std::time::{Duration, Instant};

use super::{A, KeyState, PadState, Rumbler, Source, mnk};
use larp_gpu::pipeline::launch;

const EVERY: Duration = Duration::from_millis(2000);
const HELD: Duration = Duration::from_millis(150);
const GIVE_UP: Duration = Duration::from_secs(45);
/// The title draws this many frames before its menu can be there.
const FRAMES: u64 = 30;

struct Presser {
    host: Box<dyn Source>,
    began: Option<Instant>,
    drained: Option<Instant>,
    done: bool,
}

/// Whether A is down so long after the first press began.
fn down(since: Duration) -> bool {
    since.as_millis() % EVERY.as_millis() < HELD.as_millis()
}

impl Presser {
    fn now(&mut self) -> bool {
        if self.done {
            return false;
        }
        if launch::was_pressed() {
            self.done = true;
            tracing::info!("start: the title loads its world, A is the player's again");
            return false;
        }
        if larp_gpu::frame::current() < FRAMES || mnk::menu_open() {
            return false;
        }
        if launch::drained() && self.drained.get_or_insert_with(Instant::now).elapsed() > GIVE_UP {
            self.done = true;
            tracing::warn!("start: the title's menu did not take A, it is left to the player");
            return false;
        }
        down(self.began.get_or_insert_with(Instant::now).elapsed())
    }
}

impl Source for Presser {
    fn pad(&mut self, slot: usize) -> Option<(PadState, u32)> {
        self.host.pad(slot)
    }
    fn pad_is_playstation(&self, slot: usize) -> bool {
        self.host.pad_is_playstation(slot)
    }
    fn apply_script(&mut self, slot_zero: &mut Option<PadState>) -> bool {
        let b = self.host.apply_script(slot_zero);
        let press = self.now();
        // A pad stays there between two presses: one coming and going makes
        // the title ask for its controller.
        if !self.done {
            let mut pad = slot_zero.unwrap_or_default();
            if press {
                pad.buttons |= A;
            }
            *slot_zero = Some(pad);
        }
        b
    }
    fn keys(&mut self) -> Vec<KeyState> {
        self.host.keys()
    }
    fn rumbler(&self) -> Rumbler {
        self.host.rumbler()
    }
}

pub(super) fn wrap(host: Box<dyn Source>) -> Box<dyn Source> {
    if !std::env::var("LARP_PRESS_START").is_ok_and(|v| v.trim() == "1") {
        return host;
    }
    tracing::info!("start: A is pressed for the player at the title's first menu (LARP_PRESS_START)");
    Box::new(Presser { host, began: None, drained: None, done: false })
}

#[test]
fn a_is_tapped_not_held() {
    let at = |ms| down(Duration::from_millis(ms));
    assert_eq!([0, 100, 200, 1900, 2050, 2200].map(at), [true, true, false, false, true, false]);
}
