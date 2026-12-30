//! One identification attempt per boot. No RF operating modes.
use core::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    NoResponse,
    Timeout,
    InvalidId,
    Inconsistent,
    Revision,
    State,
    Contention,
    Spi,
    Restore,
}

impl Fault {
    fn name(self) -> &'static str {
        match self {
            Self::NoResponse => "no_response",
            Self::Timeout => "ready_timeout",
            Self::InvalidId => "invalid_id",
            Self::Inconsistent => "inconsistent_id",
            Self::Revision => "unverified",
            Self::State => "unexpected_state",
            Self::Contention => "bus_contention",
            Self::Spi => "spi_error",
            Self::Restore => "restore_failed",
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Report {
    pub part: Option<u8>,
    pub version: Option<u8>,
    pub state: Option<u8>,
    pub error: Option<Fault>,
}

impl Report {
    pub fn status(self) -> &'static str {
        match self.error {
            Some(e) => e.name(),
            None if self.state == Some(1) => "idle",
            None => "not_initialised",
        }
    }

    pub fn hardware_line(self, out: &mut impl Write) -> core::fmt::Result {
        let label = match self.error {
            Some(Fault::State) => "bad state",
            Some(Fault::Timeout) => "timeout",
            Some(Fault::Restore) => "restore",
            Some(Fault::Spi) => "SPI",
            _ => self.status(),
        };
        write!(out, "CC1101 {label}")?;
        if let (Some(p), Some(v)) = (self.part, self.version) {
            write!(out, " P{p:02X} V{v:02X}")?;
        }
        if let Some(state) = self.state {
            write!(out, " S{state:02X}")?;
        }
        Ok(())
    }

    pub fn diagnostics(self, out: &mut impl Write) -> core::fmt::Result {
        for (key, value) in [
            ("rf_partnum", self.part),
            ("rf_version", self.version),
            ("rf_marcstate", self.state),
        ] {
            write!(out, ",\"{key}\":")?;
            match value {
                Some(n) => write!(out, "{n}")?,
                None => out.write_str("null")?,
            }
        }
        out.write_str(",\"rf_init_error\":")?;
        match self.error {
            Some(e) => write!(out, "\"{}\"", e.name()),
            None => out.write_str("null"),
        }
    }
}

const fn header(address: u8) -> u8 {
    0xc0 | address
}

trait Bus {
    fn configure(&mut self, mhz: u32) -> Result<(), Fault>;
    fn select(&mut self, active: bool);
    fn wait_ready(&mut self) -> Result<(), Fault>;
    fn exchange(&mut self, data: &mut [u8]) -> Result<(), Fault>;
    fn flush(&mut self) -> Result<(), Fault>;
    fn released(&self) -> bool;
}

// No transaction can return early with CSN asserted, even if SO never becomes ready.
fn wait_for_so(
    mut high: impl FnMut() -> bool,
    mut elapsed_us: impl FnMut() -> u64,
) -> Result<(), Fault> {
    while high() {
        if elapsed_us() >= 10_000 {
            return Err(Fault::Timeout);
        }
    }
    Ok(())
}

fn transaction(bus: &mut impl Bus, data: &mut [u8], reset: bool) -> Result<(), Fault> {
    bus.select(true);
    let result = (|| {
        bus.wait_ready()?;
        bus.exchange(data)?;
        if reset {
            bus.wait_ready()?;
        }
        Ok(())
    })();
    let flushed = bus.flush();
    bus.select(false);
    result.and(flushed)?;
    if !bus.released() {
        return Err(Fault::Contention);
    }
    Ok(())
}

fn read(bus: &mut impl Bus, register: u8) -> Result<u8, Fault> {
    let mut data = [header(register), 0];
    transaction(bus, &mut data, false)?;
    Ok(data[1])
}

fn identify(bus: &mut impl Bus, report: &mut Report) -> Result<(), Fault> {
    bus.flush()?;
    if !bus.released() {
        return Err(Fault::Contention);
    }
    bus.configure(1)?;
    transaction(bus, &mut [0x30], true)?;
    let part = read(bus, 0x30)?;
    let version = read(bus, 0x31)?;
    if (part, version) != (read(bus, 0x30)?, read(bus, 0x31)?) {
        return Err(Fault::Inconsistent);
    }
    if (part, version) == (0xff, 0xff) || (part, version) == (0, 0) {
        return Err(Fault::NoResponse);
    }
    report.part = Some(part);
    report.version = Some(version);
    if part != 0 || version == 0xff {
        return Err(Fault::InvalidId);
    }
    if version != 0x14 {
        return Err(Fault::Revision);
    }
    // Silence the reset clock on GDO0. GDO1 stays high impedance when deselected.
    transaction(bus, &mut [0x02, 0x2f], false)?;
    let state = read(bus, 0x35)? & 0x1f;
    report.state = Some(state);
    if state != 1 {
        return Err(Fault::State);
    }
    Ok(())
}

fn probe(bus: &mut impl Bus) -> Report {
    let mut report = Report::default();
    report.error = identify(bus, &mut report).err();
    bus.select(false);
    let flushed = bus.flush();
    let restored = bus.configure(10);
    if flushed.is_err() || restored.is_err() {
        report.error = Some(Fault::Restore);
    }
    report
}

#[cfg(not(test))]
pub use board::{Pins, initialise, snapshot};

#[cfg(not(test))]
mod board {
    use super::*;
    use core::cell::Cell;
    use embedded_hal::{delay::DelayNs, spi::SpiBus};
    use esp_hal::{
        gpio::{Input, InputConfig, Level, Output, OutputConfig, Pull},
        peripherals::{GPIO13, GPIO15, GPIO18, GPIO19, GPIO23, GPIO35, SPI3},
        spi::{
            Mode,
            master::{Config, Spi},
        },
        time::{Instant, Rate},
    };

    static CACHE: critical_section::Mutex<Cell<Report>> =
        critical_section::Mutex::new(Cell::new(Report {
            part: None,
            version: None,
            state: None,
            error: None,
        }));
    pub fn snapshot() -> Report {
        critical_section::with(|cs| CACHE.borrow(cs).get())
    }

    pub struct Pins {
        pub cs: GPIO15<'static>,
        pub gdo0: GPIO13<'static>,
        pub gdo2: GPIO35<'static>,
    }
    pub struct GuardPins {
        cs: Output<'static>,
        _gdo0: Input<'static>,
        _gdo2: Input<'static>,
    }
    impl Pins {
        pub fn inactive(self) -> GuardPins {
            GuardPins {
                cs: Output::new(self.cs, Level::High, OutputConfig::default()),
                _gdo0: Input::new(self.gdo0, InputConfig::default()),
                _gdo2: Input::new(self.gdo2, InputConfig::default()),
            }
        }
    }
    struct Port<'a> {
        spi: &'a mut Spi<'static, esp_hal::Blocking>,
        cs: &'a mut Output<'static>,
        so: Input<'static>,
    }
    fn config(mhz: u32) -> Config {
        Config::default()
            .with_frequency(Rate::from_mhz(mhz))
            .with_mode(Mode::_0)
    }
    impl Bus for Port<'_> {
        fn configure(&mut self, mhz: u32) -> Result<(), Fault> {
            self.spi.apply_config(&config(mhz)).map_err(|_| Fault::Spi)
        }
        fn select(&mut self, active: bool) {
            self.cs
                .set_level(if active { Level::Low } else { Level::High });
            esp_hal::delay::Delay::new().delay_us(if active { 1 } else { 10 });
        }
        fn wait_ready(&mut self) -> Result<(), Fault> {
            let start = Instant::now();
            wait_for_so(|| self.so.is_high(), || start.elapsed().as_micros())
        }
        fn exchange(&mut self, data: &mut [u8]) -> Result<(), Fault> {
            // Controller clocks a fixed one or two bytes even with an absent slave.
            self.spi.transfer(data).map_err(|_| Fault::Spi)
        }
        fn flush(&mut self) -> Result<(), Fault> {
            self.spi.flush().map_err(|_| Fault::Spi)
        }
        fn released(&self) -> bool {
            self.so.is_high()
        }
    }

    pub fn initialise(
        pins: &mut GuardPins,
        controller: SPI3<'static>,
        clock: GPIO18<'static>,
        mosi: GPIO23<'static>,
        miso: GPIO19<'static>,
    ) -> Option<Spi<'static, esp_hal::Blocking>> {
        let mut so = Input::new(miso, InputConfig::default());
        let mut delay = esp_hal::delay::Delay::new();
        // SWRS061I §19.1.2. All other CS lines are high. Complete the
        // high-clock pulse before routing mode 0 with CSN inactive.
        let mut sck = Output::new(clock, Level::High, OutputConfig::default());
        let si = Output::new(mosi, Level::Low, OutputConfig::default());
        delay.delay_us(5);
        pins.cs.set_low();
        delay.delay_us(5);
        pins.cs.set_high();
        delay.delay_us(45);
        sck.set_low();
        let Ok(mut spi) = Spi::new(controller, config(10)).map(|s| {
            s.with_sck(sck.into_peripheral_output())
                .with_mosi(si.into_peripheral_output())
                .with_miso(so.peripheral_input())
        }) else {
            publish(Report {
                error: Some(Fault::Spi),
                ..Report::default()
            });
            return None;
        };
        // with_miso installs InputConfig::default(), so apply the bias afterwards.
        so.apply_config(&InputConfig::default().with_pull(Pull::Up));
        delay.delay_us(10);
        let report = probe(&mut Port {
            spi: &mut spi,
            cs: &mut pins.cs,
            so,
        });
        publish(report);
        if report.error == Some(Fault::Restore) {
            None
        } else {
            Some(spi)
        }
    }
    fn publish(report: Report) {
        critical_section::with(|cs| CACHE.borrow(cs).set(report));
        esp_println::println!("CC1101: {} {:?}", report.status(), report);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Mock {
        selected: bool,
        dirty: bool,
        speeds: Vec<u32>,
        commands: Vec<Vec<u8>>,
        replies: [u8; 5],
        waits: usize,
        timeout: Option<usize>,
        broken: bool,
        stuck: bool,
        fail_restore: bool,
    }
    impl Mock {
        fn good() -> Self {
            Self {
                replies: [0, 0x14, 0, 0x14, 0x81],
                ..Self::default()
            }
        }
        fn run(&mut self) -> Report {
            let r = probe(self);
            assert!(!self.selected);
            assert!(!self.dirty);
            assert_eq!(self.speeds, [1, 10]);
            r
        }
    }

    impl Bus for Mock {
        fn configure(&mut self, mhz: u32) -> Result<(), Fault> {
            assert!(!self.selected && !self.dirty);
            self.speeds.push(mhz);
            if mhz == 10 && self.fail_restore {
                Err(Fault::Spi)
            } else {
                Ok(())
            }
        }
        fn select(&mut self, active: bool) {
            assert!(!self.dirty);
            if active {
                assert!(!self.selected);
            }
            self.selected = active;
        }
        fn wait_ready(&mut self) -> Result<(), Fault> {
            assert!(self.selected);
            self.waits += 1;
            if self.timeout == Some(self.waits) {
                Err(Fault::Timeout)
            } else {
                Ok(())
            }
        }
        fn exchange(&mut self, data: &mut [u8]) -> Result<(), Fault> {
            assert!(self.selected);
            assert_eq!(self.speeds, [1]);
            self.dirty = true;
            self.commands.push(data.to_vec());
            if self.broken {
                return Err(Fault::Spi);
            }
            if data[0] >= 0xf0 {
                data[1] = self.replies[if data[0] == 0xf5 {
                    4
                } else {
                    self.commands.len() - 2
                }];
                data[0] = 0xaa;
            }
            Ok(())
        }
        fn flush(&mut self) -> Result<(), Fault> {
            self.dirty = false;
            Ok(())
        }
        fn released(&self) -> bool {
            !self.stuck || self.commands.is_empty()
        }
    }

    #[test]
    fn status_headers_and_idle_sequence() {
        let mut m = Mock::good();
        let r = m.run();
        assert_eq!(r.status(), "idle");
        assert_eq!((r.part, r.version, r.state), (Some(0), Some(20), Some(1)));
        assert_eq!(
            m.commands,
            vec![
                vec![0x30],
                vec![0xf0, 0],
                vec![0xf1, 0],
                vec![0xf0, 0],
                vec![0xf1, 0],
                vec![2, 0x2f],
                vec![0xf5, 0]
            ]
        );
        assert_eq!(m.waits, 8);
    }
    #[test]
    fn unsupported_revisions_are_preserved() {
        for v in [4, 0x15] {
            let mut m = Mock::good();
            m.replies = [0, v, 0, v, 1];
            let r = m.run();
            assert_eq!(r.error, Some(Fault::Revision));
            assert_eq!(r.version, Some(v));
            assert_eq!(m.commands.len(), 5);
        }
    }
    #[test]
    fn reject_unstable_or_invalid_part() {
        for (bytes, error) in [
            ([0, 20, 0, 21, 1], Fault::Inconsistent),
            ([1, 20, 1, 20, 1], Fault::InvalidId),
        ] {
            let mut m = Mock::good();
            m.replies = bytes;
            assert_eq!(m.run().error, Some(error));
        }
    }
    #[test]
    fn absent_device_patterns() {
        for byte in [0, 255] {
            let mut m = Mock::good();
            m.replies = [byte; 5];
            assert_eq!(m.run().error, Some(Fault::NoResponse));
        }
    }
    #[test]
    fn readiness_failures_release_and_restore() {
        for n in 1..=8 {
            let mut m = Mock::good();
            m.timeout = Some(n);
            assert_eq!(m.run().error, Some(Fault::Timeout));
            assert_eq!(m.waits, n);
        }
    }
    #[test]
    fn unexpected_state_is_retained() {
        let mut m = Mock::good();
        m.replies[4] = 0x6d;
        let r = m.run();
        assert_eq!(r.state, Some(13));
        assert_eq!(r.error, Some(Fault::State));
    }
    #[test]
    fn transfer_error_flushes_before_release() {
        let mut m = Mock::good();
        m.broken = true;
        assert_eq!(m.run().error, Some(Fault::Spi));
    }
    #[test]
    fn suspected_contention_stops_after_reset() {
        let mut m = Mock::good();
        m.stuck = true;
        assert_eq!(m.run().error, Some(Fault::Contention));
        assert_eq!(m.commands.len(), 1);
    }
    #[test]
    fn failed_restoration_is_visible() {
        let mut m = Mock::good();
        m.fail_restore = true;
        assert_eq!(m.run().error, Some(Fault::Restore));
    }
}

#[cfg(test)]
mod guards {
    use super::*;
    #[test]
    fn stuck_high_times_out_at_the_deadline() {
        let mut us = 0;
        assert_eq!(
            wait_for_so(
                || true,
                || {
                    us += 1000;
                    us
                }
            ),
            Err(Fault::Timeout)
        );
        assert_eq!(us, 10_000);
        assert_eq!(
            wait_for_so(|| false, || panic!("ready immediately")),
            Ok(())
        );
    }
    #[test]
    fn hardware_summary_fits_even_on_cleanup_failure() {
        for error in [
            Fault::NoResponse,
            Fault::Timeout,
            Fault::InvalidId,
            Fault::Inconsistent,
            Fault::Revision,
            Fault::State,
            Fault::Contention,
            Fault::Spi,
            Fault::Restore,
        ] {
            let mut text = String::new();
            let mut report = Report {
                error: Some(error),
                ..Report::default()
            };
            if matches!(
                error,
                Fault::InvalidId
                    | Fault::Revision
                    | Fault::State
                    | Fault::Spi
                    | Fault::Restore
                    | Fault::Timeout
                    | Fault::Contention
            ) {
                report.part = Some(0);
                report.version = Some(20);
            }
            if matches!(error, Fault::State | Fault::Restore) {
                report.state = Some(31);
            }
            report.hardware_line(&mut text).unwrap();
            assert!(text.len() <= 30, "{text}");
            assert!(report.status().len() <= 17);
        }
    }
}
