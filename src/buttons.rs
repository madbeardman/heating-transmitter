//! Active-low front buttons, press edges and display inactivity policy.

const DEBOUNCE_MS: u64 = 25;

struct Debouncer {
    raw_pressed: bool,
    stable_pressed: bool,
    raw_since_ms: u64,
}

impl Debouncer {
    fn new(pressed: bool, now_ms: u64) -> Self {
        Self {
            raw_pressed: pressed,
            stable_pressed: pressed,
            raw_since_ms: now_ms,
        }
    }

    /// Returns true once when a press has been stable for the debounce window.
    fn sample(&mut self, pressed: bool, now_ms: u64) -> bool {
        if pressed != self.raw_pressed {
            self.raw_pressed = pressed;
            self.raw_since_ms = now_ms;
        }

        if self.raw_pressed != self.stable_pressed
            && now_ms.wrapping_sub(self.raw_since_ms) >= DEBOUNCE_MS
        {
            self.stable_pressed = self.raw_pressed;
            return self.stable_pressed;
        }
        false
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Dashboard,
    Hardware,
}

impl Page {
    fn next(self) -> Self {
        match self {
            Self::Dashboard => Self::Hardware,
            Self::Hardware => Self::Dashboard,
        }
    }

    #[cfg(target_arch = "xtensa")]
    pub fn name(self) -> &'static str {
        match self {
            Self::Dashboard => "Dashboard",
            Self::Hardware => "Hardware information",
        }
    }
}

#[derive(Default)]
pub struct Presses {
    pub a: bool,
    pub b: bool,
    pub c: bool,
}

const LIGHT_MS: u64 = 30_000;

// Only debounced press edges count. None means the display is asleep.
pub struct DisplayState {
    pub page: Page,
    deadline_ms: Option<u64>,
}

impl DisplayState {
    pub fn startup(now_ms: u64) -> Self {
        Self {
            page: Page::Dashboard,
            deadline_ms: Some(now_ms + LIGHT_MS),
        }
    }

    pub fn lit(&self) -> bool {
        self.deadline_ms.is_some()
    }

    pub fn update(&mut self, now_ms: u64, presses: &Presses) {
        if presses.b {
            self.page = self.page.next();
        }
        // Expiry wins a tie with B/C. Only A can wake a dark screen.
        if self.deadline_ms.is_some_and(|deadline| now_ms >= deadline) {
            self.deadline_ms = None;
        }
        if presses.a {
            self.deadline_ms = if self.lit() {
                None
            } else {
                Some(now_ms + LIGHT_MS)
            };
        } else if self.lit() && (presses.b || presses.c) {
            self.deadline_ms = Some(now_ms + LIGHT_MS);
        }
    }
}

#[cfg(target_arch = "xtensa")]
mod board {
    use super::{Debouncer, Presses};
    use esp_hal::{
        gpio::{Input, InputConfig, Pull},
        peripherals::{GPIO37, GPIO38, GPIO39},
    };

    pub struct Buttons<'d> {
        inputs: [Input<'d>; 3],
        debounce: [Debouncer; 3],
    }

    impl<'d> Buttons<'d> {
        pub fn new(a: GPIO39<'d>, b: GPIO38<'d>, c: GPIO37<'d>, now_ms: u64) -> Self {
            // Board pull-ups hold these input-only pins high until pressed.
            let config = InputConfig::default().with_pull(Pull::None);
            let inputs = [
                Input::new(a, config),
                Input::new(b, config),
                Input::new(c, config),
            ];
            let debounce = core::array::from_fn(|i| Debouncer::new(inputs[i].is_low(), now_ms));
            Self { inputs, debounce }
        }

        pub fn poll(&mut self, now_ms: u64) -> Presses {
            Presses {
                a: self.debounce[0].sample(self.inputs[0].is_low(), now_ms),
                b: self.debounce[1].sample(self.inputs[1].is_low(), now_ms),
                c: self.debounce[2].sample(self.inputs[2].is_low(), now_ms),
            }
        }
    }
}

#[cfg(target_arch = "xtensa")]
pub use board::Buttons;

#[cfg(test)]
mod tests {
    use super::Debouncer;

    #[test]
    fn bounce_restarts_the_stability_window() {
        let mut b = Debouncer::new(false, 0);
        assert!(!b.sample(true, 5));
        assert!(!b.sample(false, 12));
        assert!(!b.sample(true, 17));
        assert!(!b.sample(true, 41));
        assert!(b.sample(true, 42));
    }

    #[test]
    fn short_tap_is_filtered() {
        let mut b = Debouncer::new(false, 0);
        assert!(!b.sample(true, 5));
        assert!(!b.sample(false, 20));
        assert!(!b.sample(false, 100));
    }

    #[test]
    fn hold_emits_once_and_release_must_debounce() {
        let mut b = Debouncer::new(false, 0);
        assert!(!b.sample(true, 5));
        assert!(b.sample(true, 30));
        assert!(!b.sample(true, 600));
        assert!(!b.sample(false, 610));
        assert!(!b.sample(true, 620));
        assert!(!b.sample(true, 650));
        assert!(!b.sample(false, 660));
        assert!(!b.sample(false, 685));
        assert!(!b.sample(true, 690));
        assert!(b.sample(true, 715));
    }

    #[test]
    fn held_at_startup_must_be_released_before_first_press() {
        let mut b = Debouncer::new(true, 0);
        assert!(!b.sample(true, 100));
        assert!(!b.sample(false, 101));
        assert!(!b.sample(false, 126));
        assert!(!b.sample(true, 130));
        assert!(b.sample(true, 155));
    }
}

#[cfg(test)]
mod display_tests {
    use super::*;

    const NONE: Presses = Presses {
        a: false,
        b: false,
        c: false,
    };
    const A: Presses = Presses { a: true, ..NONE };
    const B: Presses = Presses { b: true, ..NONE };
    const C: Presses = Presses { c: true, ..NONE };

    #[test]
    fn startup_uses_illumination_time_not_epoch() {
        let mut light = DisplayState::startup(47_321);
        assert!(light.lit());
        light.update(77_320, &NONE);
        assert!(light.lit());
        light.update(77_321, &NONE);
        assert!(!light.lit());
    }

    #[test]
    fn manual_off_cancels_deadline_and_wake_gets_full_interval() {
        let mut light = DisplayState::startup(0);
        light.update(1_000, &A);
        assert!(!light.lit());
        light.update(2_000, &A);
        light.update(31_999, &NONE);
        assert!(light.lit());
        light.update(32_000, &NONE);
        assert!(!light.lit());
    }

    #[test]
    fn page_change_restarts_timeout_on_either_page() {
        let mut light = DisplayState::startup(0);
        for (t, page) in [(29_999, Page::Hardware), (59_998, Page::Dashboard)] {
            light.update(t, &B);
            assert!(light.page == page);
            light.update(t + 29_999, &NONE);
            assert!(light.lit());
        }
        light.update(89_998, &NONE);
        assert!(!light.lit());
    }

    #[test]
    fn reserved_press_restarts_deadline_without_changing_page() {
        let mut light = DisplayState::startup(0);
        light.update(20_000, &C);
        assert!(light.page == Page::Dashboard);
        light.update(49_999, &NONE);
        assert!(light.lit());
        light.update(50_000, &NONE);
        assert!(!light.lit());
    }

    #[test]
    fn background_ticks_do_not_extend_the_interval() {
        let mut light = DisplayState::startup(0);
        for t in (5..30_000).step_by(5) {
            light.update(t, &NONE);
            assert!(light.lit());
        }
        light.update(30_005, &NONE);
        assert!(!light.lit());
    }

    #[test]
    fn dark_buttons_preserve_selection_until_wake() {
        let mut light = DisplayState::startup(0);
        light.update(30_000, &NONE);
        light.update(32_000, &B);
        light.update(40_000, &C);
        assert!(!light.lit());
        light.update(92_000, &A);
        assert!(light.lit());
        assert!(light.page == Page::Hardware);
        light.update(122_000, &NONE);
        assert!(!light.lit());
        assert!(light.page == Page::Hardware);
    }

    #[test]
    fn repeated_cycles_never_latch_on() {
        let mut light = DisplayState::startup(0);
        for n in 1..=20 {
            let now = n * 31_000;
            light.update(now, &NONE);
            assert!(!light.lit());
            light.update(now + 10, &A);
            assert!(light.lit());
            light.update(now + 30_010, &NONE);
            assert!(!light.lit());
        }
    }

    #[test]
    fn held_button_only_renews_once() {
        let mut light = DisplayState::startup(0);
        let mut b = Debouncer::new(false, 0);
        for now in [10, 35, 1000, 29_999, 30_034, 30_035, 80_000] {
            light.update(
                now,
                &Presses {
                    b: b.sample(true, now),
                    ..NONE
                },
            );
            assert_eq!(light.lit(), now < 30_035);
        }
        assert!(light.page == Page::Hardware);
    }

    #[test]
    fn only_a_can_wake_at_or_after_expiry() {
        for key in [B, C] {
            let mut light = DisplayState::startup(0);
            light.update(30_000, &key);
            assert!(!light.lit());
        }
        let mut light = DisplayState::startup(0);
        light.update(30_000, &A);
        assert!(light.lit());
        light.update(60_000, &NONE);
        assert!(!light.lit());
    }
}
