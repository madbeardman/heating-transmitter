//! Fixed Family C receive path. All calls run under the shared SPI3 owner.
use super::{Bus, Fault, read, transaction};

const PROFILE: [u8; 25] = [
    0x06, 0x2e, 0x04, 0x07, 0x9a, 0xd3, 0x10, 0x04, 0x00, 0x00, 0x00, 0x06, 0x00, 0x21, 0x64, 0xe3,
    0x99, 0xe6, 0x02, 0x22, 0xf8, 0x42, 0x07, 0x30, 0x18,
];
const IDLE: u8 = 1;
const RX: u8 = 0x0d;
const SESSION_US: u64 = 2_400_000_000;

fn checks(data: &[u8; 16]) -> (bool, bool) {
    let sum = data[..13].iter().fold(0u8, |s, b| s.wrapping_add(*b));
    (
        sum == data[13],
        crc16(&data[..14]) == u16::from_be_bytes([data[14], data[15]]),
    )
}

fn crc16(payload: &[u8]) -> u16 {
    let mut crc = 0xffffu16;
    for &byte in payload {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x8005
            } else {
                crc << 1
            };
        }
    }
    crc
}

fn status(bus: &mut impl Bus, reg: u8) -> Result<u8, Fault> {
    let mut prev = read(bus, reg, 100)?;
    for _ in 0..3 {
        let next = read(bus, reg, 100)?;
        if prev == next {
            return Ok(next);
        }
        prev = next;
    }
    Err(Fault::State)
}

fn state(bus: &mut impl Bus) -> Result<u8, Fault> {
    let mode = status(bus, 0x35)? & 31;
    super::verified(mode);
    Ok(mode)
}

enum Command {
    Idle = 0x36,
    Flush = 0x3a,
    Receive = 0x34,
}
fn command(bus: &mut impl Bus, cmd: Command) -> Result<(), Fault> {
    transaction(bus, &mut [cmd as u8], false, 100)
}

fn profile(bus: &mut impl Bus, quiet: bool) -> Result<(), Fault> {
    let values: &[u8] = if quiet { &[0x2e, 0x2e, 0x2f] } else { &PROFILE };
    for (i, &value) in values.iter().enumerate() {
        transaction(bus, &mut [i as u8, value], false, 100)?;
        let mut data = [0x80 | i as u8, 0];
        transaction(bus, &mut data, false, 100)?;
        if data[1] != value {
            return Err(Fault::State);
        }
    }
    Ok(())
}

fn empty(bus: &mut impl Bus) -> Result<(), Fault> {
    command(bus, Command::Idle)?;
    for _ in 0..8 {
        if state(bus)? == IDLE {
            command(bus, Command::Flush)?;
            return if status(bus, 0x3b)? == 0 {
                Ok(())
            } else {
                Err(Fault::State)
            };
        }
    }
    Err(Fault::Timeout)
}

fn arm(bus: &mut impl Bus) -> Result<(), Fault> {
    let start = now();
    command(bus, Command::Receive)?;
    for _ in 0..64 {
        if now() - start >= 5000 {
            break;
        }
        match state(bus)? {
            RX => return Ok(()),
            0x01..=0x0c => (),
            _ => return Err(Fault::State),
        }
    }
    Err(Fault::Timeout)
}

#[derive(Default, Debug)]
struct Counts {
    frames: u32,
    valid: u32,
    invalid: u32,
    bad_sum: u32,
    bad_crc: u32,
    lost: u32,
    timeout: u32,
    overflow: u32,
    length: u32,
    recoveries: u32,
    drops: u32,
    dead_us: u64,
    max_lag_us: u64,
    max_rearm_us: u64,
}

#[derive(Clone, Copy)]
enum Edge {
    Sync(u64),
    End(u64),
    Overflow,
}

#[derive(Clone, Copy)]
enum Notice {
    Start,
    Stop,
    Limit,
}

#[derive(Default)]
pub(super) struct Session {
    until: u64,
    summary: u64,
    health: u64,
    sync: Option<u64>,
    counts: Counts,
    records: Queue<Record>,
    pub(super) start_requested: bool,
    burst: u8,
    window: u64,
    stopping: bool,
    notice: Option<Notice>,
    final_status: Option<(u64, Result<(), Fault>, Result<(), Fault>)>,
}

enum Record {
    Valid {
        seq: u32,
        sync: u64,
        end: u64,
        lag: u64,
        data: [u8; 16],
        reading: super::Reading,
        rssi: u8,
        lqi: u8,
    },
    Invalid(u64, bool, bool),
    Started(u64),
}

impl Session {
    pub(super) fn active(&self) -> bool {
        self.until != 0
    }
    pub(super) fn due(&self) -> bool {
        self.active() && (self.stopping || pending() || now() >= self.deadline())
    }
    pub(super) fn deadline(&self) -> u64 {
        self.sync
            .map_or(self.health, |t| t + 10_000)
            .min(self.until)
    }
    fn enqueue(&mut self, item: Record) {
        if !self.records.push(item) {
            self.counts.drops += 1;
        }
    }
    pub(super) fn begin(&mut self, bus: &mut impl Bus) -> Result<(), Fault> {
        // Preserve the deferred Button C notice across the session reset.
        *self = Self {
            notice: self.notice,
            ..Self::default()
        };
        let start = now();
        self.until = start + SESSION_US;
        self.summary = start + 60_000_000;
        self.window = start;
        if state(bus)? != IDLE {
            return Err(Fault::State);
        }
        profile(bus, false)?;
        empty(bus)?;
        listen(true);
        arm(bus)?;
        self.health = now() + 2_000_000;
        self.enqueue(Record::Started(now()));
        Ok(())
    }

    pub(super) fn stop(&mut self, bus: &mut impl Bus) -> Result<(), Fault> {
        super::ended();
        listen(false);
        self.until = 0;
        self.sync = None;
        empty(bus)?;
        profile(bus, true)?;
        if state(bus)? != IDLE {
            return Err(Fault::State);
        }
        Ok(())
    }

    fn recover(&mut self, bus: &mut impl Bus) -> Result<(), Fault> {
        let start = now();
        self.counts.recoveries += 1;
        self.sync = None;
        listen(false);
        empty(bus)?;
        listen(true);
        arm(bus)?;
        self.counts.dead_us += now() - start;
        self.health = now() + 2_000_000;
        Ok(())
    }

    fn complete(&mut self, bus: &mut impl Bus, sync: u64, end: u64) -> Result<(), Fault> {
        let lag = now().saturating_sub(end);
        self.counts.max_lag_us = self.counts.max_lag_us.max(lag);
        let mode = state(bus)?;
        let count = status(bus, 0x3b)?;
        if count & 0x80 != 0 || mode == 0x11 {
            self.counts.overflow += 1;
            return self.recover(bus);
        }
        if mode != IDLE || count != 18 {
            self.counts.length += 1;
            return self.recover(bus);
        }
        let mut fifo = [0u8; 19];
        fifo[0] = 0xff;
        transaction(bus, &mut fifo, false, 100)?;
        if status(bus, 0x3b)? != 0 {
            self.counts.length += 1;
            return self.recover(bus);
        }
        arm(bus)?;
        let gap = now().saturating_sub(end);
        self.counts.dead_us += gap;
        self.counts.max_rearm_us = self.counts.max_rearm_us.max(gap);
        self.health = now() + 2_000_000;
        let mut data = [0; 16];
        data.copy_from_slice(&fifo[1..17]);
        let (sum, crc) = checks(&data);
        let c = &mut self.counts;
        c.frames += 1;
        if sum && crc {
            let reading = super::Reading::decode(&data, end);
            super::received(reading);
            c.valid += 1;
            if c.valid <= 36 {
                let seq = c.valid;
                self.enqueue(Record::Valid {
                    seq,
                    sync,
                    end,
                    lag,
                    data,
                    reading,
                    rssi: fifo[17],
                    lqi: fifo[18],
                });
            }
        } else {
            c.invalid += 1;
            c.bad_sum += u32::from(!sum);
            c.bad_crc += u32::from(!crc);
            if c.invalid <= 8 {
                self.enqueue(Record::Invalid(end, sum, crc));
            }
        }
        Ok(())
    }

    pub(super) fn poll(&mut self, bus: &mut impl Bus) -> Result<(), Fault> {
        let t = now();
        if self.stopping || t >= self.until {
            if !self.stopping {
                self.notice = Some(Notice::Limit);
            }
            return self.stop(bus);
        }
        if t - self.window >= 1_000_000 {
            self.window = t;
            self.burst = 0;
        }
        self.burst += 1;
        if self.burst > 32 {
            return Err(Fault::State);
        }
        let (events, lost) = drain();
        if lost != 0 {
            self.counts.lost += lost;
            return self.recover(bus);
        }
        let mut events = events;
        while let Some(edge) = events.pop() {
            match edge {
                Edge::Overflow => {
                    self.counts.overflow += 1;
                    return self.recover(bus);
                }
                Edge::Sync(at) if self.sync.is_none() => self.sync = Some(at),
                Edge::End(at) if self.sync.is_some() => {
                    let sync = self.sync.take().unwrap();
                    if at.saturating_sub(sync) > 10_000 {
                        self.counts.timeout += 1;
                        return self.recover(bus);
                    }
                    return self.complete(bus, sync, at);
                }
                _ => {
                    self.counts.lost += 1;
                    return self.recover(bus);
                }
            }
        }
        if let Some(sync) = self.sync {
            if now() >= sync + 10_000 {
                self.counts.timeout += 1;
                return self.recover(bus);
            }
        } else if t >= self.health {
            let mode = state(bus)?;
            let count = status(bus, 0x3b)?;
            if pending() {
                return Ok(());
            }
            if mode == 0x11 || count & 128 != 0 {
                self.counts.overflow += 1;
            } else if mode == RX && count == 0 {
                self.health = now() + 2_000_000;
                return Ok(());
            } else {
                self.counts.lost += 1;
            }
            return self.recover(bus);
        }
        Ok(())
    }
}

// Single producer and consumer per queue. Preserve oldest timestamps on saturation.
struct Queue<T> {
    slots: [Option<T>; 8],
    head: usize,
    len: usize,
}
impl<T> Queue<T> {
    const fn new() -> Self {
        Self {
            slots: [const { None }; 8],
            head: 0,
            len: 0,
        }
    }
    fn push(&mut self, item: T) -> bool {
        if self.len == 8 {
            return false;
        }
        self.slots[(self.head + self.len) % 8] = Some(item);
        self.len += 1;
        true
    }
    fn pop(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        let item = self.slots[self.head].take();
        self.head = (self.head + 1) % 8;
        self.len -= 1;
        item
    }
}
impl<T> Default for Queue<T> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(test))]
mod irq {
    use super::{Edge, Queue};
    use core::{
        cell::RefCell,
        task::{Poll, Waker},
    };
    use esp_hal::gpio::{Event, Input, InputConfig};
    struct Capture {
        overflow: Input<'static>,
        sync: Input<'static>,
        events: Queue<Edge>,
        lost: u32,
        wake: Option<Waker>,
    }
    static CAPTURE: critical_section::Mutex<RefCell<Option<Capture>>> =
        critical_section::Mutex::new(RefCell::new(None));

    pub(crate) fn install(
        io: esp_hal::peripherals::IO_MUX<'static>,
        overflow: esp_hal::peripherals::GPIO13<'static>,
        sync: esp_hal::peripherals::GPIO35<'static>,
    ) {
        let mut gpio = esp_hal::gpio::Io::new(io);
        critical_section::with(|cs| {
            CAPTURE.borrow(cs).replace(Some(Capture {
                overflow: Input::new(overflow, InputConfig::default()),
                sync: Input::new(sync, InputConfig::default()),
                events: Queue::new(),
                lost: 0,
                wake: None,
            }))
        });
        gpio.set_interrupt_handler(on_edge);
    }

    fn with_capture<T>(f: impl FnOnce(&mut Capture) -> T) -> T {
        critical_section::with(|cs| f(CAPTURE.borrow(cs).borrow_mut().as_mut().unwrap()))
    }

    pub(super) fn listen(enabled: bool) {
        with_capture(|c| {
            c.sync.unlisten();
            c.overflow.unlisten();
            c.sync.clear_interrupt();
            c.overflow.clear_interrupt();
            c.events = Queue::new();
            c.lost = 0;
            c.wake = None;
            if enabled {
                c.sync.listen(Event::AnyEdge);
                c.overflow.listen(Event::RisingEdge);
                if c.sync.is_high() || c.overflow.is_high() {
                    c.lost = 1;
                }
            }
        })
    }
    #[esp_hal::handler]
    fn on_edge() {
        capture_edge()
    }
    #[esp_hal::ram]
    fn capture_edge() {
        let at = now();
        let wake = with_capture(|c| {
            let event = if c.overflow.is_interrupt_set() {
                c.overflow.clear_interrupt();
                Edge::Overflow
            } else if c.sync.is_interrupt_set() {
                c.sync.clear_interrupt();
                if c.sync.is_high() {
                    Edge::Sync(at)
                } else {
                    Edge::End(at)
                }
            } else {
                return None;
            };
            if !c.events.push(event) {
                c.lost = c.lost.saturating_add(1);
                c.sync.unlisten();
                c.overflow.unlisten();
            }
            c.wake.take()
        });
        if let Some(w) = wake {
            w.wake()
        }
    }

    pub(super) fn now() -> u64 {
        esp_hal::time::Instant::now()
            .duration_since_epoch()
            .as_micros()
    }
    pub(super) fn pending() -> bool {
        with_capture(|c| c.events.len > 0 || c.lost != 0)
    }
    pub(super) fn drain() -> (Queue<Edge>, u32) {
        with_capture(|c| (core::mem::take(&mut c.events), core::mem::take(&mut c.lost)))
    }
    pub(crate) async fn wait(us: u64) {
        let signal = core::future::poll_fn(|cx| {
            with_capture(|c| {
                if c.events.len > 0 || c.lost != 0 {
                    Poll::Ready(())
                } else {
                    c.wake = Some(cx.waker().clone());
                    Poll::Pending
                }
            })
        });
        embassy_futures::select::select(signal, embassy_time::Timer::after_micros(us)).await;
    }
}
#[cfg(not(test))]
use irq::{drain, listen, now, pending};
#[cfg(not(test))]
pub(crate) use irq::{install, wait};

impl Session {
    // Called from the display loop or its teardown, never from IRQ or SPI service.
    pub(super) fn log(&mut self) {
        #[cfg(not(test))]
        use esp_println::println;
        #[cfg(test)]
        use simulated::println;
        let t = now();
        let notice = self.notice.take();
        match notice {
            Some(Notice::Start) => println!("Button C pressed: requesting RF reception"),
            Some(Notice::Stop) => println!("Button C pressed: requesting RF stop"),
            _ => (),
        }
        while let Some(record) = self.records.pop() {
            match record {
                Record::Started(at) => {
                    println!("RF reception started: RX verified");
                    println!("Family C RX verified t_us={} limit=2400s 99/E6 2164E3", at)
                }
                Record::Invalid(end, sum, crc) => {
                    println!("C invalid end_us={} len=16 sum={} crc={}", end, sum, crc)
                }
                Record::Valid {
                    seq,
                    sync,
                    end,
                    lag,
                    data,
                    reading,
                    rssi,
                    lqi,
                } => {
                    let half = i16::from(rssi as i8) - 148;
                    println!(
                        "C #{} sync_us={} end_us={} lag_us={} {:02X?} RSSI={} ({} dBm) LQI={} raw={} sum+crc OK {reading}",
                        seq,
                        sync,
                        end,
                        lag,
                        data,
                        rssi,
                        half as f32 / 2.0,
                        lqi & 127,
                        lqi
                    );
                }
            }
        }
        let final_line = self.final_status.take();
        if let Some((at, reason, idle)) = final_line {
            match (reason, idle) {
                (Ok(()), Ok(())) if matches!(notice, Some(Notice::Limit)) => {
                    println!("RF reception stopped: 40-minute session limit reached");
                    println!("RF module: IDLE verified");
                }
                (Ok(()), Ok(())) => println!("RF reception stopped: IDLE verified"),
                (Err(error), _) => {
                    let action = match notice {
                        Some(Notice::Start) => "start",
                        Some(Notice::Stop | Notice::Limit) => "stop",
                        None => "session",
                    };
                    println!("RF reception {} failed: {:?}", action, error);
                    match idle {
                        Ok(()) => println!("RF module: IDLE verified"),
                        Err(fault) => println!("RF module: IDLE verification failed: {:?}", fault),
                    }
                }
                (Ok(()), Err(error)) => println!(
                    "RF reception stop failed: IDLE verification failed: {:?}",
                    error
                ),
            }
            println!(
                "Family C stop t_us={} session={:?} IDLE={:?}",
                at, reason, idle
            );
        }
        if final_line.is_some() || (self.active() && t >= self.summary) {
            self.summary = t + 60_000_000;
            println!("C t_us={} {:?}", t, self.counts);
        }
    }
}

impl Session {
    pub(super) fn button_press(&mut self) {
        self.notice = Some(if self.active() {
            Notice::Stop
        } else {
            Notice::Start
        });
        self.toggle();
    }
    pub(super) fn toggle(&mut self) {
        if self.active() {
            self.stopping = true;
        } else {
            self.start_requested = true;
        }
    }

    pub(super) fn finish_service(
        &mut self,
        bus: &mut impl Bus,
        result: Result<(), Fault>,
    ) -> Result<(), Fault> {
        if result.is_ok() && self.active() {
            return Ok(());
        }
        // Retry cleanup only on a released, usable bus. Preserve the original
        // session failure separately from the final verified IDLE result.
        let idle = if self.active() && matches!(result, Err(Fault::State | Fault::Timeout)) {
            self.stop(bus)
        } else {
            if self.active() {
                listen(false);
                self.until = 0;
            }
            result
        };
        self.final_status = Some((now(), result, idle));
        idle
    }

    pub(super) fn abort(&mut self, error: Fault) {
        if self.active() || (self.start_requested && self.final_status.is_none()) {
            listen(false);
            self.until = 0;
            self.final_status = Some((now(), Err(error), Err(error)));
        }
    }
    #[cfg(not(test))]
    pub(super) fn delay(&self) -> Option<u64> {
        if self.active() {
            Some(self.deadline().saturating_sub(now()).min(5000))
        } else {
            None
        }
    }
}

#[cfg(test)]
use simulated::{drain, listen, now, pending};

#[cfg(test)]
mod simulated {
    use super::*;
    use std::cell::{Cell, RefCell};
    thread_local! {
        pub(super) static LINES:RefCell<Vec<String>>=const{RefCell::new(Vec::new())};
    }
    macro_rules! capture_line {
        ($($arg:tt)*)=>{{simulated::LINES.with_borrow_mut(|lines|lines.push(format!($($arg)*)));}};
    }
    pub(super) use capture_line as println;
    fn messages(s: &mut Session) -> Vec<String> {
        LINES.set(Vec::new());
        s.log();
        LINES.take()
    }
    thread_local! {
        static CLOCK:Cell<u64>=const{Cell::new(0)};
        static EVENTS:RefCell<Queue<Edge>>=const{RefCell::new(Queue::new())};
    }
    pub(super) fn now() -> u64 {
        CLOCK.get()
    }
    pub(super) fn pending() -> bool {
        EVENTS.with_borrow(|q| q.len > 0)
    }
    pub(super) fn listen(_: bool) {
        EVENTS.set(Queue::new());
    }
    pub(super) fn drain() -> (Queue<Edge>, u32) {
        (EVENTS.take(), 0)
    }

    const ON: [u8; 16] = [
        0x11, 0x78, 0x56, 0x20, 0x72, 0x07, 0xdc, 0x6c, 0x05, 0x07, 0xd0, 0x07, 0x32, 0xd5, 0xeb,
        0xa5,
    ];
    const OFF: [u8; 16] = [
        0x11, 0x78, 0x56, 0x00, 0x02, 0x08, 0xdc, 0x6c, 0x05, 0x07, 0xd0, 0x07, 0x32, 0x46, 0xe6,
        0x4c,
    ];

    #[test]
    fn archived_family_c_and_independent_checks() {
        for mut data in [ON, OFF] {
            assert_eq!(checks(&data), (true, true));
            data[15] ^= 1;
            assert_eq!(checks(&data), (true, false));
            data[15] ^= 1;
            data[0] += 1;
            data[1] -= 1;
            assert_eq!(checks(&data), (true, false));
            data[13] ^= 1;
            assert_eq!(checks(&data), (false, false));
        }
    }
    struct Chip {
        mode: u8,
        bytes: u8,
        selected: bool,
        registers: [u8; 25],
        data: [u8; 16],
        reads: u8,
    }
    impl Bus for Chip {
        fn lcd_select(&mut self, _: bool) {
            panic!()
        }
        fn configure(&mut self, _: u32) -> Result<(), Fault> {
            Ok(())
        }
        fn select(&mut self, active: bool) {
            assert_ne!(active, self.selected);
            self.selected = active
        }
        fn wait_ready(&mut self, limit: u64) -> Result<(), Fault> {
            assert_eq!(limit, 100);
            Ok(())
        }
        fn exchange(&mut self, b: &mut [u8]) -> Result<(), Fault> {
            assert!(self.selected);
            match b[0] {
                0x00..=0x18 => {
                    assert_eq!(self.mode, IDLE);
                    self.registers[b[0] as usize] = b[1]
                }
                0x80..=0x98 => b[1] = self.registers[(b[0] & 31) as usize],
                0x36 => self.mode = IDLE,
                0x3a => {
                    assert_eq!(self.mode, IDLE);
                    self.bytes = 0;
                }
                0x34 => {
                    assert_eq!(self.registers, PROFILE);
                    assert_eq!(self.bytes, 0);
                    self.mode = RX;
                }
                0xf5 => b[1] = self.mode,
                0xfb => b[1] = self.bytes,
                0xff => {
                    assert_eq!((self.bytes, self.mode, b.len()), (18, IDLE, 19));
                    b[1..17].copy_from_slice(&self.data);
                    b[17] = 0xd0;
                    b[18] = 0x81;
                    self.reads += 1;
                    self.bytes = 0;
                }
                other => panic!("unexpected header {other:x}"),
            }
            Ok(())
        }
        fn flush(&mut self) -> Result<(), Fault> {
            Ok(())
        }
        fn released(&self) -> bool {
            !self.selected
        }
    }
    fn start() -> (Session, Chip) {
        CLOCK.set(100_000);
        let mut chip = Chip {
            mode: IDLE,
            bytes: 0,
            selected: false,
            registers: [0; 25],
            data: ON,
            reads: 0,
        };
        let mut session = Session::default();
        session.begin(&mut chip).unwrap();
        assert_eq!(chip.mode, RX);
        assert!(matches!(
            session.records.pop(),
            Some(Record::Started(100_000))
        ));
        (session, chip)
    }
    fn packet(session: &mut Session, chip: &mut Chip, count: u8) {
        chip.mode = IDLE;
        chip.bytes = count;
        EVENTS.with_borrow_mut(|q| {
            assert!(q.push(Edge::Sync(now())));
            CLOCK.set(now() + 5310);
            assert!(q.push(Edge::End(now())));
        });
        assert!(session.due());
        session.poll(chip).unwrap();
        assert_eq!(chip.mode, RX);
        assert!(!chip.selected);
    }

    #[test]
    fn button_notices_are_once_only_and_follow_verified_states() {
        for manual in [true, false] {
            let (_, mut chip) = start();
            chip.mode = IDLE;
            let mut session = Session::default();
            session.button_press();
            session.begin(&mut chip).unwrap();
            session.finish_service(&mut chip, Ok(())).unwrap();
            let lines = messages(&mut session);
            assert_eq!(lines[0], "Button C pressed: requesting RF reception");
            assert_eq!(lines[1], "RF reception started: RX verified");
            assert!(lines[2].starts_with("Family C RX verified"));
            assert!(messages(&mut session).is_empty());
            if manual {
                session.button_press()
            } else {
                CLOCK.set(session.until)
            }
            let result = session.poll(&mut chip);
            session.finish_service(&mut chip, result).unwrap();
            let lines = messages(&mut session);
            if manual {
                assert_eq!(lines[0], "Button C pressed: requesting RF stop");
                assert_eq!(lines[1], "RF reception stopped: IDLE verified");
            } else {
                assert_eq!(
                    lines[0],
                    "RF reception stopped: 40-minute session limit reached"
                );
                assert_eq!(lines[1], "RF module: IDLE verified");
            }
            assert!(lines[2].contains("IDLE=Ok(())"));
            assert!(lines[3].starts_with("C t_us="));
            assert!(messages(&mut session).is_empty());
        }
    }

    #[test]
    fn failed_setup_before_begin_reports_request_without_rx_success() {
        let mut s = Session::default();
        s.button_press();
        s.abort(Fault::Restore);
        let lines = messages(&mut s);
        assert_eq!(lines[0], "Button C pressed: requesting RF reception");
        assert!(lines[1].contains("start failed"));
        assert!(lines[2].contains("IDLE verification failed"));
        assert!(messages(&mut s).is_empty());
    }

    #[test]
    fn failed_start_with_verified_cleanup_never_announces_rx() {
        let (_, mut chip) = start();
        let mut session = Session::default();
        session.button_press();
        let result = session.begin(&mut chip); // Already RX instead of IDLE.
        assert_eq!(result, Err(Fault::State));
        session.finish_service(&mut chip, result).unwrap();
        let lines = messages(&mut session);
        assert!(lines[1].contains("start failed"));
        assert_eq!(lines[2], "RF module: IDLE verified");
        assert!(!lines.iter().any(|l| l.contains("RX verified")));
    }

    #[test]
    fn failed_stop_never_claims_verified_idle() {
        let (mut session, mut chip) = start();
        session.button_press();
        let result = session.finish_service(&mut chip, Err(Fault::Spi));
        assert_eq!(result, Err(Fault::Spi));
        let lines = messages(&mut session);
        assert!(lines[1].contains("stop failed"));
        assert!(lines[2].contains("IDLE verification failed"));
        assert!(!lines.iter().any(|l| l.contains("IDLE verified")));
    }

    #[test]
    fn family_c_measured_little_endian_and_target_big_endian() {
        let (mut session, mut chip) = start();
        for (bytes, expected, text) in [
            ([0x43, 0x07], 1859, "18.59"),
            ([0xe7, 0x07], 2023, "20.23"),
            ([0x31, 0x08], 2097, "20.97"),
        ] {
            chip.data[4..6].copy_from_slice(&bytes);
            chip.data[9..11].copy_from_slice(&[0x07, 0xd0]);
            chip.data[13] = chip.data[..13]
                .iter()
                .fold(0u8, |sum, b| sum.wrapping_add(*b));
            let crc = crc16(&chip.data[..14]);
            chip.data[14..].copy_from_slice(&crc.to_be_bytes());
            packet(&mut session, &mut chip, 18);
            let Some(Record::Valid { reading, .. }) = session.records.pop() else {
                panic!("expected a valid UART record");
            };
            assert_eq!(super::super::thermostat(), (Some(reading), true));
            assert_eq!((reading.measured, reading.target), (expected, 2000));
            assert!(
                reading
                    .to_string()
                    .ends_with(&format!("measured={text}C target=20.00C"))
            );
        }
    }

    #[test]
    fn validated_packets_publish_even_when_uart_is_capped() {
        let (mut s, mut b) = start();
        assert_eq!(super::super::cached().report.status(), "receiving");
        assert_eq!(super::super::thermostat(), (None, false));
        packet(&mut s, &mut b, 18);
        let (Some(first), true) = super::super::thermostat() else {
            panic!()
        };
        assert_eq!(first.candidate_id, [0x78, 0x56]);
        assert!(first.demand);
        assert_eq!(first.measured, 1906);
        assert_eq!(first.target, 2000);
        assert_eq!(first.received_us, now());
        b.data = OFF;
        b.data[15] ^= 1;
        packet(&mut s, &mut b, 18);
        assert_eq!(super::super::thermostat(), (Some(first), true));
        b.data = OFF;
        b.data[13] ^= 1;
        let crc = crc16(&b.data[..14]);
        b.data[14..].copy_from_slice(&crc.to_be_bytes());
        assert_eq!(checks(&b.data), (false, true));
        packet(&mut s, &mut b, 18);
        assert_eq!(super::super::thermostat(), (Some(first), true));
        s.counts.valid = 36;
        b.data = OFF;
        packet(&mut s, &mut b, 18);
        let (Some(last), true) = super::super::thermostat() else {
            panic!()
        };
        assert_eq!(last.received_us, now());
        assert!(!last.demand);
        assert_eq!(last.measured, 2050);
        assert_eq!(last.target, 2000);
        assert_eq!(
            last.to_string(),
            "candidate=7856 demand=false measured=20.50C target=20.00C"
        );
    }

    #[test]
    fn recovery_and_stop_publish_verified_states_without_reviving_old_demand() {
        for manual in [true, false] {
            let (mut s, mut b) = start();
            packet(&mut s, &mut b, 18);
            let latest = super::super::thermostat().0;
            packet(&mut s, &mut b, 0x92);
            assert_eq!(super::super::cached().report.state, Some(RX));
            assert_eq!(super::super::thermostat(), (latest, true));
            if manual {
                s.toggle()
            } else {
                CLOCK.set(s.until)
            }
            s.poll(&mut b).unwrap();
            assert_eq!(super::super::cached().report.status(), "idle");
            assert_eq!(super::super::thermostat(), (latest, false));
            s.begin(&mut b).unwrap();
            assert_eq!(super::super::cached().report.state, Some(RX));
            assert_eq!(super::super::thermostat(), (latest, false));
            s.stop(&mut b).unwrap();
        }
    }

    #[test]
    fn exact_fifo_status_and_repeat_preservation() {
        let (mut s, mut b) = start();
        for n in 1..=2 {
            packet(&mut s, &mut b, 18);
            match s.records.pop().unwrap() {
                Record::Valid {
                    seq,
                    sync,
                    end,
                    lag,
                    data,
                    reading,
                    rssi,
                    lqi,
                } => {
                    assert_eq!(reading.received_us, end);
                    assert_eq!(
                        (seq, end - sync, lag, data, rssi, lqi),
                        (n, 5310, 0, ON, 0xd0, 0x81)
                    );
                }
                _ => panic!(),
            }
        }
        b.data[15] ^= 1;
        packet(&mut s, &mut b, 18);
        assert!(matches!(
            s.records.pop(),
            Some(Record::Invalid(_, true, false))
        ));
        assert_eq!((s.counts.valid, s.counts.invalid), (2, 1));
    }
    #[test]
    fn malformed_counts_overflow_and_sync_timeout_flush_before_rearm() {
        let (mut s, mut b) = start();
        for n in [0, 17, 19, 64, 0x92] {
            packet(&mut s, &mut b, n)
        }
        assert_eq!((b.reads, s.counts.overflow, s.counts.length), (0, 1, 4));
        EVENTS.with_borrow_mut(|q| q.push(Edge::Overflow));
        s.poll(&mut b).unwrap();
        EVENTS.with_borrow_mut(|q| q.push(Edge::Sync(now())));
        s.poll(&mut b).unwrap();
        CLOCK.set(now() + 10_000);
        assert!(s.due());
        s.poll(&mut b).unwrap();
        assert_eq!((s.counts.timeout, s.counts.recoveries, b.mode), (1, 7, RX));
    }
    #[test]
    fn bounded_sessions_manual_and_automatic_stop() {
        for manual in [false, true] {
            let (mut s, mut b) = start();
            if manual {
                s.toggle()
            } else {
                CLOCK.set(s.until)
            }
            assert!(s.due());
            s.poll(&mut b).unwrap();
            assert!(!s.active());
            assert_eq!((b.mode, b.bytes, b.selected), (IDLE, 0, false));
            assert_eq!(&b.registers[..3], &[0x2e, 0x2e, 0x2f]);
        }
    }
    #[test]
    fn overload_ends_session_and_preserves_reason() {
        let (mut s, mut b) = start();
        s.burst = 32;
        let failure = s.poll(&mut b);
        assert_eq!(failure, Err(Fault::State));
        s.finish_service(&mut b, failure).unwrap();
        assert_eq!(b.mode, IDLE);
        assert!(matches!(
            s.final_status,
            Some((_, Err(Fault::State), Ok(())))
        ));
        assert!(!s.active());
    }

    #[test]
    fn uncertain_bus_masks_events_without_further_spi() {
        let (mut s, b) = start();
        let before = b.mode;
        s.abort(Fault::Restore);
        assert!(!s.active());
        assert_eq!(b.mode, before);
        assert!(matches!(
            s.final_status,
            Some((_, Err(Fault::Restore), Err(Fault::Restore)))
        ));
    }

    #[test]
    fn record_capacity_drops_newest() {
        let (mut s, mut b) = start();
        for _ in 0..10 {
            packet(&mut s, &mut b, 18)
        }
        assert_eq!((s.records.len, s.counts.drops), (8, 2));
        assert!(matches!(
            s.records.pop(),
            Some(Record::Valid { seq: 1, .. })
        ));
    }
}
