//! Active-low front buttons and timed press-edge detection.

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

#[cfg(target_arch = "xtensa")]
mod board {
    use super::Debouncer;
    use esp_hal::{
        gpio::{Input, InputConfig, Pull},
        peripherals::{GPIO37, GPIO38, GPIO39},
    };

    pub struct Buttons<'d> {
        inputs: [Input<'d>; 3],
        debounce: [Debouncer; 3],
    }

    pub struct Presses {
        pub a: bool,
        pub b: bool,
        pub c: bool,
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
