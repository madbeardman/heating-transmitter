//! Boot identification and shared SPI3 access. Supervised receive-only sessions.
#[path = "reception.rs"]
mod rx;
use core::fmt::Write;
#[cfg(not(test))]
pub(crate) use rx::install;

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
    pub runtime_error: bool,
}

impl Report {
    pub fn status(self) -> &'static str {
        if self.error.is_some() || self.runtime_error {
            return "error";
        }
        match self.state {
            None => "not_initialised",
            Some(1) => "idle",
            Some(0x0d) => "receiving",
            Some(_) => "error",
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

// Only the SPI owner publishes observations. HTTP copies them without using SPI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub received_us: u64,
    pub candidate_id: [u8; 2],
    pub demand: bool,
    pub measured: u16,
    pub target: u16,
}

impl Reading {
    fn decode(frame: &[u8; 16], received_us: u64) -> Self {
        Self {
            received_us,
            candidate_id: [frame[1], frame[2]],
            demand: frame[3] & 0x20 != 0,
            measured: u16::from_le_bytes([frame[4], frame[5]]),
            target: u16::from_be_bytes([frame[9], frame[10]]),
        }
    }
}

// Fixed-point formatting keeps the JSON numeric and preserves hundredths.
pub struct Celsius(pub u16);
impl core::fmt::Display for Celsius {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}.{:02}", self.0 / 100, self.0 % 100)
    }
}

impl core::fmt::Display for Reading {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "candidate={:02X}{:02X} demand={} measured={}C target={}C",
            self.candidate_id[0],
            self.candidate_id[1],
            self.demand,
            Celsius(self.measured),
            Celsius(self.target)
        )
    }
}

#[derive(Default, Clone, Copy)]
struct Telemetry {
    report: Report,
    latest: Option<Reading>,
    // Invalidate on stop, including a stop followed immediately by restart.
    in_session: bool,
}

#[cfg(test)]
std::thread_local! {
    static TEST_CACHE:core::cell::Cell<Telemetry>=core::cell::Cell::new(Telemetry::default());
}
#[cfg(test)]
fn update(f: impl FnOnce(&mut Telemetry)) {
    let mut t = TEST_CACHE.get();
    f(&mut t);
    TEST_CACHE.set(t);
}
#[cfg(test)]
fn cached() -> Telemetry {
    TEST_CACHE.get()
}

#[cfg(not(test))]
use board::{cached, update};

fn verified(state: u8) {
    update(|t| t.report.state = Some(state));
}

fn received(reading: Reading) {
    update(|t| {
        t.latest = Some(reading);
        t.in_session = true;
    });
}

fn ended() {
    update(|t| t.in_session = false);
}

pub fn thermostat() -> (Option<Reading>, bool) {
    let t = cached();
    (t.latest, t.in_session && t.report.status() == "receiving")
}

const fn header(address: u8) -> u8 {
    0xc0 | address
}

trait Bus {
    fn lcd_select(&mut self, active: bool);

    fn configure(&mut self, mhz: u32) -> Result<(), Fault>;
    fn select(&mut self, active: bool);
    fn wait_ready(&mut self, limit: u64) -> Result<(), Fault>;
    fn exchange(&mut self, data: &mut [u8]) -> Result<(), Fault>;
    fn flush(&mut self) -> Result<(), Fault>;
    fn released(&self) -> bool;
}

// No transaction can return early with CSN asserted, even if SO never becomes ready.
fn wait_for_so(
    limit: u64,
    mut high: impl FnMut() -> bool,
    mut elapsed_us: impl FnMut() -> u64,
) -> Result<(), Fault> {
    while high() {
        if elapsed_us() >= limit {
            return Err(Fault::Timeout);
        }
    }
    Ok(())
}

fn transaction(bus: &mut impl Bus, data: &mut [u8], reset: bool, limit: u64) -> Result<(), Fault> {
    bus.select(true);
    let result = (|| {
        bus.wait_ready(limit)?;
        bus.exchange(data)?;
        if reset {
            bus.wait_ready(10_000)?;
        }
        Ok(())
    })();
    let flushed = bus.flush();
    bus.select(false);
    flushed.map_err(|_| Fault::Restore)?;
    if !bus.released() {
        return Err(Fault::Contention);
    }
    result
}

fn read(bus: &mut impl Bus, register: u8, limit: u64) -> Result<u8, Fault> {
    let mut data = [header(register), 0];
    transaction(bus, &mut data, false, limit)?;
    Ok(data[1])
}

fn identify(bus: &mut impl Bus, report: &mut Report) -> Result<(), Fault> {
    bus.flush()?;
    if !bus.released() {
        return Err(Fault::Contention);
    }
    bus.configure(1)?;
    transaction(bus, &mut [0x30], true, 10_000)?;
    let part = read(bus, 0x30, 10_000)?;
    let version = read(bus, 0x31, 10_000)?;
    if (part, version) != (read(bus, 0x30, 10_000)?, read(bus, 0x31, 10_000)?) {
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
    transaction(bus, &mut [0x02, 0x2f], false, 10_000)?;
    let state = read(bus, 0x35, 10_000)? & 0x1f;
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

// A level-triggered request coalesces duplicate checks. Only the display task
// drains it. GDO interrupts remain masked until the receive profile is installed.
struct Shared<B> {
    bus: B,
    session: rx::Session,
    pending: bool,
    stopped: Option<Fault>,
}

impl<B: Bus> Shared<B> {
    fn service(&mut self) -> Result<(), Fault> {
        if let Some(error) = self.stopped {
            return Err(error);
        }
        let running = self.session.active() || self.session.start_requested;
        let requested = core::mem::take(&mut self.pending);
        if !requested && !self.session.due() {
            return Ok(());
        }
        let result = (|| {
            self.bus.flush().map_err(|_| Fault::Restore)?;
            if !self.bus.released() {
                return Err(Fault::Contention);
            }
            self.bus.configure(1)?;
            if self.session.active() {
                return self.session.poll(&mut self.bus);
            }
            if self.session.start_requested {
                return self.session.begin(&mut self.bus);
            }
            let state = read(&mut self.bus, 0x35, 100)? & 0x1f;
            verified(state);
            if state != 1 {
                return Err(Fault::State);
            }
            Ok(())
        })();
        let result = if running {
            self.session.finish_service(&mut self.bus, result)
        } else {
            result
        };
        let restored = self.bus.configure(10);
        let result = if restored.is_err() {
            Err(Fault::Restore)
        } else {
            result
        };
        self.finish(result)
    }

    fn finish(&mut self, result: Result<(), Fault>) -> Result<(), Fault> {
        if let Err(error) = result {
            self.session.abort(error);
            update(|t| {
                t.report.runtime_error = true;
                t.in_session = false;
            });
        }
        self.stopped = result.err();
        result
    }

    fn lcd(&mut self, transfer: impl FnOnce(&mut B) -> Result<(), Fault>) -> Result<(), Fault> {
        self.service()?;
        self.bus.lcd_select(true);
        let result = transfer(&mut self.bus);
        let flushed = self.bus.flush();
        self.bus.lcd_select(false);
        let result = flushed.and(result);
        self.finish(result)
    }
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
        peripherals::{GPIO15, GPIO18, GPIO19, GPIO23, SPI3},
        spi::{
            Mode,
            master::{Config, Spi},
        },
        time::{Instant, Rate},
    };

    static CACHE: critical_section::Mutex<Cell<Telemetry>> =
        critical_section::Mutex::new(Cell::new(Telemetry {
            report: Report {
                part: None,
                version: None,
                state: None,
                error: None,
                runtime_error: false,
            },
            latest: None,
            in_session: false,
        }));
    pub(super) fn cached() -> Telemetry {
        critical_section::with(|cs| CACHE.borrow(cs).get())
    }
    pub(super) fn update(f: impl FnOnce(&mut Telemetry)) {
        critical_section::with(|cs| {
            let cell = CACHE.borrow(cs);
            let mut value = cell.get();
            f(&mut value);
            cell.set(value);
        })
    }
    pub fn snapshot() -> Report {
        cached().report
    }

    pub struct Pins {
        pub cs: GPIO15<'static>,
    }
    pub struct GuardPins {
        cs: Output<'static>,
    }
    impl Pins {
        pub fn inactive(self) -> GuardPins {
            GuardPins {
                cs: Output::new(self.cs, Level::High, OutputConfig::default()),
            }
        }
    }
    struct Port<'a> {
        lcd: Output<'static>,
        spi: Spi<'static, esp_hal::Blocking>,
        cs: &'a mut Output<'static>,
        so: Input<'static>,
    }
    fn config(mhz: u32) -> Config {
        Config::default()
            .with_frequency(Rate::from_mhz(mhz))
            .with_mode(Mode::_0)
    }
    impl Bus for Port<'_> {
        fn lcd_select(&mut self, active: bool) {
            self.lcd
                .set_level(if active { Level::Low } else { Level::High });
        }
        fn configure(&mut self, mhz: u32) -> Result<(), Fault> {
            self.spi.apply_config(&config(mhz)).map_err(|_| Fault::Spi)
        }
        fn select(&mut self, active: bool) {
            self.cs
                .set_level(if active { Level::Low } else { Level::High });
            esp_hal::delay::Delay::new().delay_us(if active { 1 } else { 10 });
        }
        fn wait_ready(&mut self, limit: u64) -> Result<(), Fault> {
            let start = Instant::now();
            wait_for_so(limit, || self.so.is_high(), || start.elapsed().as_micros())
        }
        fn exchange(&mut self, data: &mut [u8]) -> Result<(), Fault> {
            // Fixed transfers including one FIFO header and 18 received bytes.
            self.spi.transfer(data).map_err(|_| Fault::Spi)
        }
        fn flush(&mut self) -> Result<(), Fault> {
            self.spi.flush().map_err(|_| Fault::Spi)
        }
        fn released(&self) -> bool {
            self.so.is_high()
        }
    }

    pub fn initialise<'a>(
        pins: &'a mut GuardPins,
        lcd: Output<'static>,
        controller: SPI3<'static>,
        clock: GPIO18<'static>,
        mosi: GPIO23<'static>,
        miso: GPIO19<'static>,
    ) -> Option<Owner<'a>> {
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
        let Ok(spi) = Spi::new(controller, config(10)).map(|s| {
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
        let mut bus = Port {
            lcd,
            spi,
            cs: &mut pins.cs,
            so,
        };
        let report = probe(&mut bus);
        publish(report);
        if report.error == Some(Fault::Restore) {
            None
        } else {
            Some(Owner(core::cell::RefCell::new(Shared {
                bus,
                session: rx::Session::default(),
                pending: false,
                stopped: None,
            })))
        }
    }
    pub struct Owner<'a>(core::cell::RefCell<Shared<Port<'a>>>);
    pub struct Lcd<'a, 'b>(&'a Owner<'b>);
    impl<'a> Owner<'a> {
        pub fn lcd(&self) -> Lcd<'_, 'a> {
            Lcd(self)
        }
        pub fn toggle(&self) {
            // Only the debounced front-button path requests a UART notice.
            let mut owner = self.0.borrow_mut();
            // Expiry can complete between the last log drain and button polling.
            // Drain its summary before a new session resets the counters.
            if !owner.session.active() {
                owner.session.log();
            }
            if !owner.session.active() && snapshot().status() != "idle" {
                drop(owner);
                esp_println::println!("Button C pressed: requesting RF reception");
                esp_println::println!("RF reception start failed: radio unavailable");
                esp_println::println!("C refused: radio unavailable");
                return;
            }
            owner.session.button_press();
            owner.pending = true;
        }
        pub fn log(&self) {
            self.0.borrow_mut().session.log()
        }
        pub async fn wait(&self) {
            let delay = self.0.borrow().session.delay();
            match delay {
                Some(us) => rx::wait(us).await,
                None => embassy_time::Timer::after_millis(5).await,
            }
        }
        pub fn request_check(&self) {
            if self.0.borrow().session.active() {
                return;
            }

            if matches!(
                snapshot(),
                Report {
                    error: None,
                    state: Some(1),
                    ..
                }
            ) {
                self.0.borrow_mut().pending = true;
            }
        }
        pub fn service(&self) -> Result<(), Fault> {
            let mut owner = self.0.try_borrow_mut().map_err(|_| Fault::Spi)?;
            let pending =
                owner.pending && !owner.session.active() && !owner.session.start_requested;
            let result = owner.service();
            drop(owner);
            if pending {
                esp_println::println!("CC1101 runtime IDLE check: {:?}", result);
            }
            result
        }
    }
    impl Drop for Owner<'_> {
        fn drop(&mut self) {
            let owner = self.0.get_mut();
            if owner.session.active() {
                owner.session.toggle();
                owner.pending = true;
                let _ = owner.service();
            }
            owner.session.log();
        }
    }
    use embedded_hal::spi::{ErrorKind, ErrorType, Operation, SpiDevice};
    impl ErrorType for Lcd<'_, '_> {
        type Error = ErrorKind;
    }
    impl SpiDevice for Lcd<'_, '_> {
        fn transaction(&mut self, ops: &mut [Operation<'_, u8>]) -> Result<(), ErrorKind> {
            let mut owner = self.0.0.try_borrow_mut().map_err(|_| ErrorKind::Other)?;
            owner
                .lcd(|port| {
                    for op in ops {
                        match op {
                            Operation::Read(data) => SpiBus::read(&mut port.spi, data),
                            Operation::Write(data) => SpiBus::write(&mut port.spi, data),
                            Operation::Transfer(rx, tx) => SpiBus::transfer(&mut port.spi, rx, tx),
                            Operation::TransferInPlace(data) => {
                                SpiBus::transfer_in_place(&mut port.spi, data)
                            }
                            Operation::DelayNs(ns) => {
                                port.flush()?;
                                esp_hal::delay::Delay::new().delay_ns(*ns);
                                continue;
                            }
                        }
                        .map_err(|_| Fault::Spi)?;
                    }
                    Ok(())
                })
                .map_err(|_| ErrorKind::Other)
        }
    }
    fn publish(report: Report) {
        update(|t| t.report = report);
        esp_println::println!("CC1101: {} {:?}", report.status(), report);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Mock {
        lcd: bool,
        selected: bool,
        dirty: bool,
        speeds: Vec<u32>,
        commands: Vec<Vec<u8>>,
        replies: [u8; 5],
        waits: usize,
        timeout: Option<usize>,
        broken: bool,
        fail_flush: bool,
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
        fn lcd_select(&mut self, active: bool) {
            assert!(!self.selected && !self.dirty);
            assert_ne!(self.lcd, active);
            self.lcd = active;
        }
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
            assert!(!self.dirty && !self.lcd);
            if active {
                assert!(!self.selected);
            }
            self.selected = active;
        }
        fn wait_ready(&mut self, _limit: u64) -> Result<(), Fault> {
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
            let failed = self.dirty && self.fail_flush;
            self.dirty = false;
            if failed { Err(Fault::Spi) } else { Ok(()) }
        }
        fn released(&self) -> bool {
            !self.stuck || self.commands.is_empty()
        }
    }

    fn shared() -> Shared<Mock> {
        Shared {
            bus: Mock::good(),
            session: rx::Session::default(),
            pending: true,
            stopped: None,
        }
    }

    #[test]
    fn terminal_bus_fault_preserves_last_verified_state() {
        let mut owner = shared();
        owner.service().unwrap();
        assert_eq!(cached().report.status(), "idle");
        let result = owner.lcd(|_| Err(Fault::Spi));
        assert_eq!(result, Err(Fault::Spi));
        let report = cached().report;
        assert_eq!(report.status(), "error");
        assert_eq!(report.state, Some(1));
        assert!(report.error.is_none());
    }

    #[test]
    fn pending_status_precedes_lcd_and_restores_speed() {
        let mut owner = shared();
        owner
            .lcd(|bus| {
                assert!(bus.lcd && !bus.selected);
                assert_eq!(bus.speeds, [1, 10]);
                bus.dirty = true;
                Ok(())
            })
            .unwrap();
        owner.service().unwrap();
        assert_eq!(owner.bus.commands, [vec![0xf5, 0]]);
        assert!(!owner.bus.lcd && !owner.bus.dirty);
    }

    #[test]
    fn runtime_fault_releases_csn_and_blocks_lcd() {
        for error in [
            Fault::Timeout,
            Fault::Spi,
            Fault::Contention,
            Fault::Restore,
            Fault::State,
        ] {
            let mut owner = shared();
            match error {
                Fault::Timeout => owner.bus.timeout = Some(1),
                Fault::Spi => owner.bus.broken = true,
                Fault::Contention => owner.bus.stuck = true,
                Fault::Restore => owner.bus.fail_restore = true,
                _ => owner.bus.replies[4] = 13,
            }
            assert_eq!(owner.lcd(|_| panic!()), Err(error));
            assert_eq!(owner.service(), Err(error));
            assert!(!owner.bus.selected && !owner.bus.lcd && !owner.bus.dirty);
            assert_eq!(owner.bus.speeds, [1, 10]);
        }
    }

    #[test]
    fn flush_failure_releases_either_device_and_latches_fault() {
        for pending in [true, false] {
            let mut owner = shared();
            owner.pending = pending;
            owner.bus.fail_flush = true;
            assert!(
                owner
                    .lcd(|bus| {
                        bus.dirty = true;
                        Ok(())
                    })
                    .is_err()
            );
            assert!(!owner.bus.lcd && !owner.bus.selected);
            assert!(owner.lcd(|_| panic!()).is_err());
        }
    }

    #[test]
    fn lcd_failure_flushes_and_stops_radio() {
        let mut owner = shared();
        owner.pending = false;
        assert_eq!(
            owner.lcd(|bus| {
                bus.dirty = true;
                Err(Fault::Spi)
            }),
            Err(Fault::Spi)
        );
        owner.pending = true;
        assert_eq!(owner.service(), Err(Fault::Spi));
        assert!(!owner.bus.lcd && !owner.bus.dirty && owner.bus.commands.is_empty());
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
                10_000,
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
            wait_for_so(100, || false, || panic!("ready immediately")),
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
