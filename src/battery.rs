//! Read-only telemetry for the Basic v2.7's I²C IP5306. See README for register sources.

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Status {
    Charging,
    Discharging,
    FullyCharged,
    #[default]
    Unknown,
}

impl Status {
    pub fn api(self) -> &'static str {
        match self {
            Self::Charging => "charging",
            Self::Discharging => "discharging",
            Self::FullyCharged => "fully_charged",
            Self::Unknown => "unknown",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Charging => "Charging",
            Self::Discharging => "Discharging",
            Self::FullyCharged => "Fully charged",
            Self::Unknown => "Unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Reading {
    pub level: Option<u8>,
    pub status: Status,
    pub running_on_battery: Option<bool>,
}

impl Reading {
    pub fn level_label(self) -> &'static str {
        match self.level {
            Some(100) => "100%",
            Some(75) => "75%",
            Some(50) => "50%",
            Some(25) => "25%",
            _ => "Unknown",
        }
    }

    /// LCD only. A full gauge alone does not confirm charge completion.
    pub fn state_label(self) -> &'static str {
        if self.status == Status::FullyCharged {
            self.status.label()
        } else {
            self.level_label()
        }
    }

    // USB-C is the only external supply in this installation.
    pub fn source_label(self) -> &'static str {
        match self.running_on_battery {
            Some(true) => "Battery",
            Some(false) => "USB",
            None => "Unknown",
        }
    }
}

const SYS_CTL0: u8 = 0x00;
const READ0: u8 = 0x70;
const READ1: u8 = 0x71;
const LEVEL: u8 = 0x78;
const CHARGER_ENABLED: u8 = 1 << 4;
const BOOST_ENABLED: u8 = 1 << 5;
const CHARGE_ACTIVE: u8 = 1 << 3;
const CHARGE_FULL: u8 = 1 << 3;

fn decode(control: u8, effective: u8, full: u8, gauge: u8) -> Reading {
    // M5Stack's four indicator segments. No lit segments can also mean no pack.
    let level = match gauge >> 4 {
        0x0 => Some(100),
        0x8 => Some(75),
        0xc => Some(50),
        0xe => Some(25),
        _ => None,
    };
    // A floating bus can return all ones. Never promote it to a full charge.
    if [control, effective, full, gauge].contains(&0xff) || control == 0 {
        return Reading::default();
    }

    // Compare the configured charger with its effective state (M5Unified).
    // A disabled charger removes our ability to distinguish the two supplies.
    let enabled = control & CHARGER_ENABLED != 0;
    let supplied = effective & CHARGE_ACTIVE != 0;
    let complete = full & CHARGE_FULL != 0;
    let boosting = control & BOOST_ENABLED != 0;
    let (status, running_on_battery) = match (enabled, supplied, level) {
        (true, true, Some(100)) if complete => (Status::FullyCharged, Some(false)),
        (true, true, Some(_)) if !complete => (Status::Charging, Some(false)),
        (true, true, _) => (Status::Unknown, Some(false)),
        // READ1 can retain the previous full flag after unplugging.
        (true, false, Some(_)) if boosting => (Status::Discharging, Some(true)),
        _ => (Status::Unknown, None),
    };
    Reading {
        level,
        status,
        running_on_battery,
    }
}

// Single-byte reads only. Bracket the sample with the effective supply flag
// so that a cable transition cannot combine two different charger states.
async fn sample<E>(mut read: impl AsyncFnMut(u8) -> Result<u8, E>) -> Result<Reading, E> {
    let control = read(SYS_CTL0).await?;
    let before = read(READ0).await?;
    let full = read(READ1).await?;
    let gauge = read(LEVEL).await?;
    let after = read(READ0).await?;
    if (before ^ after) & CHARGE_ACTIVE != 0 || after == 0xff {
        return Ok(Reading::default());
    }
    Ok(decode(control, before, full, gauge))
}

#[cfg(target_arch = "xtensa")]
pub use board::{BusPins, monitor, snapshot};

#[cfg(target_arch = "xtensa")]
mod board {
    use super::{Reading, sample};
    use core::cell::Cell;
    use critical_section::Mutex;
    use embassy_time::{Duration, Ticker, with_timeout};
    use esp_hal::{
        i2c::master::{Config, I2c},
        peripherals::{GPIO21, GPIO22, I2C0},
        time::Rate,
    };

    const ADDRESS: u8 = 0x75;
    static LATEST: Mutex<Cell<Reading>> = Mutex::new(Cell::new(Reading {
        level: None,
        status: super::Status::Unknown,
        running_on_battery: None,
    }));

    pub struct BusPins(pub I2C0<'static>, pub GPIO21<'static>, pub GPIO22<'static>);

    pub fn snapshot() -> Reading {
        critical_section::with(|cs| LATEST.borrow(cs).get())
    }

    #[embassy_executor::task]
    pub async fn monitor(pins: BusPins) {
        let Ok(bus) = I2c::new(
            pins.0,
            Config::default().with_frequency(Rate::from_khz(100)),
        ) else {
            return;
        };
        let mut bus = bus.with_sda(pins.1).with_scl(pins.2).into_async();
        let mut ticks = Ticker::every(Duration::from_secs(5));
        loop {
            ticks.next().await;
            let poll = sample(async |register| {
                let mut byte = [0];
                // Only the address pointer precedes the repeated START. No data writes.
                bus.write_read_async(ADDRESS, &[register], &mut byte)
                    .await?;
                Ok::<_, esp_hal::i2c::master::Error>(byte[0])
            });
            let reading = match with_timeout(Duration::from_millis(25), poll).await {
                Ok(Ok(value)) => value,
                _ => Reading::default(),
            };
            critical_section::with(|cs| LATEST.borrow(cs).set(reading));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        future::Future,
        pin::pin,
        task::{Context, Poll, Waker},
    };

    #[test]
    fn only_manufacturer_level_patterns_are_reported() {
        for nibble in 0..16 {
            let expected = match nibble {
                0 => Some(100),
                8 => Some(75),
                12 => Some(50),
                14 => Some(25),
                _ => None,
            };
            for lower in 0..16 {
                let reading = decode(0x30, 0, 0, nibble << 4 | lower);
                assert_eq!(reading.level, expected);
                assert_eq!(
                    reading.level_label(),
                    expected.map_or("Unknown".into(), |n| format!("{n}%"))
                );
                if expected.is_none() {
                    assert_eq!(reading, Reading::default());
                }
            }
        }
    }

    #[test]
    fn supplied_charging_and_full_are_distinct() {
        let charging = decode(0x37, 0x08, 0, 0x80);
        assert_eq!(charging.status, Status::Charging);
        assert_eq!(charging.running_on_battery, Some(false));
        assert_eq!(charging.source_label(), "USB");
        let full = decode(0x37, 0x08, 0x08, 0x00);
        assert_eq!(full.status, Status::FullyCharged);
        assert_eq!(full.status.label(), "Fully charged");
        assert_eq!(full.level, Some(100));
        assert_eq!(full.running_on_battery, Some(false));
        assert_eq!(decode(0x37, 8, 8, 0xc0).status, Status::Unknown);
        assert_eq!(decode(0x37, 8, 0, 0).status, Status::Charging);
    }

    #[test]
    fn battery_operation_requires_enabled_charger_boost_and_a_valid_gauge() {
        let reading = decode(0x37, 0, 8, 0xc0);
        assert_eq!(reading.status, Status::Discharging);
        assert_eq!(reading.source_label(), "Battery");
        assert_eq!(reading.running_on_battery, Some(true));
        for control in [0x27, 0x17, 0x07] {
            let uncertain = decode(control, 0, 0, 0x80);
            assert_eq!(uncertain.running_on_battery, None);
            assert_eq!(uncertain.status, Status::Unknown);
        }
    }

    #[test]
    fn unavailable_and_empty_indications_cannot_claim_zero_or_full() {
        for gauge in [0xf0, 0xff, 0x10, 0xa0] {
            let reading = decode(0x37, 8, 8, gauge);
            assert_eq!(reading.level, None);
            assert_eq!(reading.status, Status::Unknown);
            assert_eq!(
                reading.source_label(),
                if gauge == 0xff { "Unknown" } else { "USB" }
            );
        }
        for value in [0, 0xff] {
            assert_eq!(decode(value, value, value, value), Reading::default());
        }
    }

    fn simulate(results: &[Result<u8, ()>]) -> Reading {
        let mut inputs = results.iter().copied().enumerate();
        let mut poll = pin!(sample(async |address| {
            let (index, value) = inputs.next().unwrap();
            assert_eq!(address, [0x00, 0x70, 0x71, 0x78, 0x70][index]);
            value
        }));
        let Poll::Ready(r) = poll.as_mut().poll(&mut Context::from_waker(Waker::noop())) else {
            panic!("mock I2C should complete immediately")
        };
        r.unwrap_or_default()
    }

    #[test]
    fn transfer_failure_at_each_register_drops_entire_sample_then_recovers() {
        let valid = [Ok(0x37), Ok(8), Ok(0), Ok(0x80), Ok(8)];
        for index in 0..valid.len() {
            let mut failed = valid;
            failed[index] = Err(());
            assert_eq!(simulate(&failed), Reading::default());
        }
        assert_eq!(simulate(&valid).status, Status::Charging);
    }

    #[test]
    fn supply_change_during_poll_is_unknown() {
        assert_eq!(
            simulate(&[Ok(0x37), Ok(8), Ok(0), Ok(0x80), Ok(0)]),
            Reading::default()
        );
    }
}

#[cfg(test)]
mod display_tests {
    use super::*;

    #[test]
    fn full_flag_takes_precedence_over_the_top_band() {
        assert_eq!(decode(0x37, 8, 8, 0).state_label(), "Fully charged");
        assert_eq!(decode(0x37, 8, 0, 0).state_label(), "100%");
        assert_eq!(decode(0x37, 0, 8, 0).state_label(), "100%");
    }

    #[test]
    fn valid_bands_remain_visible_even_if_status_is_uncertain() {
        for (gauge, label) in [(0, "100%"), (0x80, "75%"), (0xc0, "50%"), (0xe0, "25%")] {
            assert_eq!(decode(0x37, 0, 0, gauge).state_label(), label);
            assert_eq!(decode(0x27, 0, 0, gauge).state_label(), label);
        }
    }

    #[test]
    fn invalid_or_missing_levels_never_imply_an_empty_pack() {
        for level in [None, Some(0), Some(10), Some(255)] {
            assert_eq!(
                Reading {
                    level,
                    ..Reading::default()
                }
                .state_label(),
                "Unknown"
            );
        }
        for gauge in [0xf0, 0xff, 0xa0] {
            assert_eq!(decode(0x37, 8, 8, gauge).state_label(), "Unknown");
        }
    }

    #[test]
    fn supply_labels_follow_only_the_validated_source() {
        for (source, expected) in [
            (Some(false), "USB"),
            (Some(true), "Battery"),
            (None, "Unknown"),
        ] {
            let reading = Reading {
                running_on_battery: source,
                ..Reading::default()
            };
            assert_eq!(reading.source_label(), expected);
        }
    }
}
