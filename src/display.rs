//! Integrated ILI9342C and startup diagnostics for the M5Stack Basic v2.7.

#[path = "display_text.rs"]
mod display_text;

use core::{
    fmt::Write,
    net::Ipv4Addr,
    str,
    sync::atomic::{AtomicBool, Ordering},
};

use embedded_graphics::{
    mono_font::{MonoTextStyle, MonoTextStyleBuilder, ascii::FONT_10X20},
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{PrimitiveStyle, Rectangle},
    text::{Baseline, Text},
};
use embedded_hal::delay::DelayNs;
use esp_hal::{
    clock::cpu_clock,
    gpio::{Level, Output, OutputConfig},
    peripherals::{
        GPIO4, GPIO14, GPIO18, GPIO19, GPIO23, GPIO27, GPIO32, GPIO33, GPIO37, GPIO38, GPIO39,
        Peripherals, SPI3,
    },
    time::Instant,
};
use esp_println::println;
use heapless::String;
use mipidsi::{
    Builder,
    interface::SpiInterface,
    models::ILI9342CRgb565,
    options::{ColorInversion, ColorOrder, Orientation},
};

use crate::{
    battery,
    buttons::{Buttons, DisplayState, Page},
    radio,
    uptime::clock_digits,
    wifi::{self, Snapshot, Status},
};

const BG: Rgb565 = Rgb565::new(2, 5, 4);
const PANEL: Rgb565 = Rgb565::new(3, 8, 7);
const TEXT: Rgb565 = Rgb565::new(29, 59, 31);
const MUTED: Rgb565 = Rgb565::new(21, 44, 24);
const READY: Rgb565 = Rgb565::new(11, 54, 19);
const CLOCK_AT: Point = Point::new(214, 189);
const WIFI_AT: Point = Point::new(146, 102);
// One 10 px gap after "Battery state:", then 15 cells through x=315.
const STATE_Y: i32 = 92;
const SOURCE_Y: i32 = 112;
const HARDWARE_VALUE_X: i32 = 166;
const IP_AT: Point = Point::new(HARDWARE_VALUE_X, 142);
const RSSI_AT: Point = Point::new(HARDWARE_VALUE_X, 162);
const RSSI_REFRESH_MS: u64 = 5_000;
static BACKLIGHT_ON: AtomicBool = AtomicBool::new(false);

pub fn backlight_on() -> bool {
    BACKLIGHT_ON.load(Ordering::Relaxed)
}

pub struct DisplayPins {
    gpio32: GPIO32<'static>,
    gpio14: GPIO14<'static>,
    radio: radio::Pins,
    gpio4: GPIO4<'static>,
    gpio27: GPIO27<'static>,
    gpio33: GPIO33<'static>,
    spi3: SPI3<'static>,
    gpio18: GPIO18<'static>,
    gpio23: GPIO23<'static>,
    gpio19: GPIO19<'static>,
    gpio39: GPIO39<'static>,
    gpio38: GPIO38<'static>,
    gpio37: GPIO37<'static>,
}

impl DisplayPins {
    pub fn take_from(
        peripherals: Peripherals,
    ) -> (
        Self,
        esp_hal::peripherals::TIMG0<'static>,
        esp_hal::peripherals::WIFI<'static>,
        battery::BusPins,
        esp_hal::peripherals::GPIO25<'static>,
    ) {
        radio::install(peripherals.IO_MUX, peripherals.GPIO13, peripherals.GPIO35);
        let pins = Self {
            gpio32: peripherals.GPIO32,
            gpio14: peripherals.GPIO14,
            radio: radio::Pins {
                cs: peripherals.GPIO15,
            },
            gpio4: peripherals.GPIO4,
            gpio27: peripherals.GPIO27,
            gpio33: peripherals.GPIO33,
            spi3: peripherals.SPI3,
            gpio18: peripherals.GPIO18,
            gpio23: peripherals.GPIO23,
            gpio19: peripherals.GPIO19,
            gpio39: peripherals.GPIO39,
            gpio38: peripherals.GPIO38,
            gpio37: peripherals.GPIO37,
        };
        let power_bus = battery::BusPins(peripherals.I2C0, peripherals.GPIO21, peripherals.GPIO22);
        (
            pins,
            peripherals.TIMG0,
            peripherals.WIFI,
            power_bus,
            peripherals.GPIO25,
        )
    }
}

pub async fn run(pins: DisplayPins) {
    println!("Display: initialising ILI9342C (320x240, SPI mode 0 at 10 MHz)");
    let mut backlight = Output::new(pins.gpio32, Level::Low, OutputConfig::default());
    let lcd_cs = Output::new(pins.gpio14, Level::High, OutputConfig::default());
    // The microSD reader shares these signals even when its driver is absent.
    let _sd_cs = Output::new(pins.gpio4, Level::High, OutputConfig::default());
    let dc = Output::new(pins.gpio27, Level::Low, OutputConfig::default());
    let reset = Output::new(pins.gpio33, Level::High, OutputConfig::default());
    let mut guard = pins.radio.inactive();
    let Some(owner) = radio::initialise(
        &mut guard,
        lcd_cs,
        pins.spi3,
        pins.gpio18,
        pins.gpio23,
        pins.gpio19,
    ) else {
        println!("Display: SPI unavailable");
        return;
    };

    let mut delay = DisplayDelay;
    let device = owner.lcd();
    let mut buffer = [0; 512];
    let interface = SpiInterface::new(device, dc, &mut buffer);
    let mut screen = match Builder::new(ILI9342CRgb565, interface)
        .orientation(Orientation::new())
        .color_order(ColorOrder::Bgr)
        .invert_colors(ColorInversion::Inverted)
        .reset_pin(reset)
        .init(&mut delay)
    {
        Ok(screen) => screen,
        Err(error) => {
            println!("Display: panel setup failed: {:?}", error);
            return;
        }
    };

    let mut buttons = Buttons::new(
        pins.gpio39,
        pins.gpio38,
        pins.gpio37,
        Instant::now().duration_since_epoch().as_millis(),
    );
    let page = Page::Dashboard;
    let mut drawn_page = page;
    let mut last_second = uptime_seconds();
    let mut drawn_wifi = wifi::snapshot();
    let mut drawn_battery = battery::Reading::default();
    let mut last_rssi_draw_ms = 0;
    if let Err(error) = draw_frame(&mut screen, last_second)
        .and_then(|()| draw_page(&mut screen, page, drawn_wifi, &mut drawn_battery))
    {
        println!("Display: initial draw failed: {:?}", error);
        return;
    }
    backlight.set_high();
    let mut state = DisplayState::startup(Instant::now().duration_since_epoch().as_millis());
    BACKLIGHT_ON.store(true, Ordering::Relaxed);
    println!("Display: initialised, diagnostic screen drawn, backlight enabled");

    owner.request_check();
    loop {
        if let Err(error) = owner.service() {
            println!("SPI3 stopped: {:?}", error);
            break;
        }
        owner.log();
        owner.wait().await;
        if let Err(error) = owner.service() {
            println!("SPI3 stopped: {:?}", error);
            break;
        }
        let elapsed = Instant::now().duration_since_epoch();
        let now_ms = elapsed.as_millis();
        let presses = buttons.poll(now_ms);
        let seconds = elapsed.as_secs();

        let was_lit = state.lit();
        state.update(now_ms, &presses);
        let page = state.page;
        if was_lit && !state.lit() {
            backlight.set_low();
            BACKLIGHT_ON.store(false, Ordering::Relaxed);
            println!(
                "Backlight off: {}",
                if presses.a { "button A" } else { "inactivity" }
            );
        }
        if presses.c {
            owner.toggle();
        }
        if presses.b {
            println!("Button B: {}", page.name());
        }
        if !state.lit() {
            continue;
        }

        let wifi = wifi::snapshot();
        // Refresh the entire selected page before exposing it, even on a same-page wake.
        if !was_lit || page != drawn_page {
            owner.request_check();
            // The two pages use different field widths. Erase gaps as well as glyphs.
            // Startup already cleared the panel. Header and footer use opaque fixed cells.
            let body = Rectangle::new(Point::new(0, 60), Size::new(320, 122));
            if let Err(error) = screen
                .fill_solid(&body, BG)
                .and_then(|()| draw_page(&mut screen, page, wifi, &mut drawn_battery))
            {
                println!("Display: page draw failed: {:?}", error);
                break;
            }
            drawn_page = page;
            drawn_wifi = wifi;
            last_rssi_draw_ms = now_ms;
        } else {
            let result = match page {
                Page::Dashboard if drawn_wifi.status != wifi.status => {
                    drawn_wifi.status = wifi.status;
                    draw_wifi_status(&mut screen, wifi.status)
                }
                Page::Hardware => {
                    let update_ip = drawn_wifi.ip != wifi.ip;
                    let update_rssi = drawn_wifi.rssi != wifi.rssi
                        && now_ms - last_rssi_draw_ms >= RSSI_REFRESH_MS;
                    let result = if update_ip {
                        drawn_wifi.ip = wifi.ip;
                        draw_ip(&mut screen, wifi.ip)
                    } else {
                        Ok(())
                    };
                    result.and_then(|()| {
                        if update_rssi {
                            drawn_wifi.rssi = wifi.rssi;
                            last_rssi_draw_ms = now_ms;
                            draw_rssi(&mut screen, wifi.rssi)?;
                        }
                        let current = battery::snapshot();
                        if current != drawn_battery {
                            draw_battery(&mut screen, current, Some(drawn_battery))?;
                            drawn_battery = current;
                        }
                        Ok(())
                    })
                }
                Page::Dashboard => Ok(()),
            };
            if let Err(error) = result {
                println!("Display: field update failed: {:?}", error);
                break;
            }
        }
        if seconds != last_second {
            if let Err(error) = draw_uptime(&mut screen, seconds) {
                println!("Display: uptime update failed: {:?}", error);
                break;
            }
            last_second = seconds;
        }
        if !was_lit {
            backlight.set_high();
            BACKLIGHT_ON.store(true, Ordering::Relaxed);
        }
    }
    // A rendering failure stops polling. Do not strand the backlight on.
    if backlight_on() {
        backlight.set_low();
        BACKLIGHT_ON.store(false, Ordering::Relaxed);
    }
}

struct DisplayDelay;

impl DelayNs for DisplayDelay {
    fn delay_ns(&mut self, nanos: u32) {
        if nanos == 0 {
            return;
        }
        let start = Instant::now();
        // Round up and allow one tick for the timer's discrete sampling.
        let micros = u64::from(nanos).div_ceil(1_000) + 1;
        while start.elapsed().as_micros() < micros {
            core::hint::spin_loop();
        }
    }
}

fn uptime_seconds() -> u64 {
    Instant::now().duration_since_epoch().as_secs()
}

// Draw the shared chrome once. Page changes replace only the body and page labels.
fn draw_frame<D: DrawTarget<Color = Rgb565>>(screen: &mut D, seconds: u64) -> Result<(), D::Error> {
    screen.clear(BG)?;
    Rectangle::new(Point::zero(), Size::new(320, 60))
        .into_styled(PrimitiveStyle::with_fill(PANEL))
        .draw(screen)?;
    Rectangle::new(Point::new(0, 182), Size::new(320, 36))
        .into_styled(PrimitiveStyle::with_fill(PANEL))
        .draw(screen)?;
    label(screen, "Uptime", 16, 189, MUTED)?;
    draw_uptime(screen, seconds)?;
    label(screen, "A: Light", 8, 220, TEXT)?;
    label(screen, "C: RX test", 202, 220, MUTED)
}

fn draw_page<D: DrawTarget<Color = Rgb565>>(
    screen: &mut D,
    page: Page,
    wifi: Snapshot,
    drawn_battery: &mut battery::Reading,
) -> Result<(), D::Error> {
    let (title, next_label) = match page {
        Page::Dashboard => ("Heating Transmitter", "B: Info"),
        Page::Hardware => ("M5 Basic v2.7 16 MB", "B: Home"),
    };
    draw_fixed_text::<20, _>(screen, title, Point::new(16, 10), TEXT, PANEL)?;
    let mut line = String::<30>::new();
    let (version, subtitle) = match page {
        Page::Dashboard => ("", concat!("Firmware v", env!("CARGO_PKG_VERSION"))),
        Page::Hardware => {
            radio::snapshot()
                .hardware_line(&mut line)
                .expect("radio summary fits");
            (concat!("v", env!("CARGO_PKG_VERSION")), line.as_str())
        }
    };
    draw_fixed_text::<8, _>(screen, version, Point::new(216, 10), MUTED, PANEL)?;
    draw_fixed_text::<30, _>(screen, subtitle, Point::new(16, 33), MUTED, PANEL)?;
    draw_fixed_text::<7, _>(screen, next_label, Point::new(112, 220), TEXT, BG)?;

    match page {
        Page::Dashboard => draw_dashboard(screen, wifi.status),
        Page::Hardware => {
            *drawn_battery = battery::snapshot();
            draw_hardware(screen, wifi)?;
            draw_battery(screen, *drawn_battery, None)
        }
    }
}

fn draw_dashboard<D: DrawTarget<Color = Rgb565>>(
    screen: &mut D,
    status: Status,
) -> Result<(), D::Error> {
    draw_body_row(screen, "System", "Ready", 62, READY)?;
    draw_body_row(screen, "Display", "Initialised", 82, READY)?;
    draw_body_label(screen, "Wi-Fi", WIFI_AT.y)?;
    draw_wifi_status(screen, status)?;
    let rf = radio::snapshot();
    draw_body_row(
        screen,
        "CC1101",
        rf.status(),
        122,
        if rf.error.is_none() { READY } else { MUTED },
    )?;
    Ok(())
}

fn draw_wifi_status<D: DrawTarget<Color = Rgb565>>(
    screen: &mut D,
    status: Status,
) -> Result<(), D::Error> {
    let color = if status == Status::Connected {
        READY
    } else {
        MUTED
    };
    draw_fixed_text::<17, _>(screen, status.label(), WIFI_AT, color, BG)
}

fn draw_ip<D: DrawTarget<Color = Rgb565>>(
    screen: &mut D,
    ip: Option<Ipv4Addr>,
) -> Result<(), D::Error> {
    let mut text = String::<15>::new();
    if let Some(ip) = ip {
        write!(text, "{ip}").expect("IPv4 fits in 15 characters");
    }
    let value = if text.is_empty() { "-" } else { &text };
    draw_fixed_text::<15, _>(screen, value, IP_AT, MUTED, BG)
}

fn draw_rssi<D: DrawTarget<Color = Rgb565>>(
    screen: &mut D,
    rssi: Option<i32>,
) -> Result<(), D::Error> {
    let mut text = String::<15>::new();
    if let Some(rssi) = rssi {
        write!(text, "{rssi} dBm").expect("RSSI fits in 15 characters");
    }
    let value = if text.is_empty() { "-" } else { &text };
    draw_fixed_text::<15, _>(screen, value, RSSI_AT, MUTED, BG)
}

fn draw_hardware<D: DrawTarget<Color = Rgb565>>(
    screen: &mut D,
    wifi: Snapshot,
) -> Result<(), D::Error> {
    // Compact the static description into the header and one body row.
    let mhz = cpu_clock().as_hz() / 1_000_000;
    let mut cpu = String::<30>::new();
    write!(cpu, "ESP32 LX6 x2 {mhz}MHz esp-hal").expect("ESP32 clock fits in three digits");
    draw_fixed_text::<30, _>(screen, &cpu, Point::new(16, 62), TEXT, BG)?;
    // Centre the power rows between the processor and network groups.
    draw_fixed_text::<14, _>(screen, "Battery state", Point::new(16, STATE_Y), TEXT, BG)?;
    draw_fixed_text::<14, _>(screen, "Running on", Point::new(16, SOURCE_Y), TEXT, BG)?;
    draw_body_label(screen, "IPv4", IP_AT.y)?;
    draw_body_label(screen, "Wi-Fi signal", RSSI_AT.y)?;
    draw_ip(screen, wifi.ip)?;
    draw_rssi(screen, wifi.rssi)
}

fn draw_battery<D: DrawTarget<Color = Rgb565>>(
    screen: &mut D,
    current: battery::Reading,
    previous: Option<battery::Reading>,
) -> Result<(), D::Error> {
    let state = current.state_label();
    if previous.is_none_or(|old| old.state_label() != state) {
        draw_fixed_text::<15, _>(
            screen,
            state,
            Point::new(HARDWARE_VALUE_X, STATE_Y),
            MUTED,
            BG,
        )?;
    }
    if previous.is_none_or(|old| old.running_on_battery != current.running_on_battery) {
        draw_fixed_text::<15, _>(
            screen,
            current.source_label(),
            Point::new(HARDWARE_VALUE_X, SOURCE_Y),
            MUTED,
            BG,
        )?;
    }
    Ok(())
}

fn draw_body_label<D: DrawTarget<Color = Rgb565>>(
    screen: &mut D,
    title: &str,
    row: i32,
) -> Result<(), D::Error> {
    draw_fixed_text::<13, _>(screen, title, Point::new(16, row), TEXT, BG)
}

fn draw_body_row<D: DrawTarget<Color = Rgb565>>(
    screen: &mut D,
    title: &str,
    value: &str,
    row: i32,
    color: Rgb565,
) -> Result<(), D::Error> {
    draw_body_label(screen, title, row)?;
    draw_fixed_text::<17, _>(screen, value, Point::new(146, row), color, BG)
}

fn label<D: DrawTarget<Color = Rgb565>>(
    screen: &mut D,
    text: &str,
    x: i32,
    y: i32,
    color: Rgb565,
) -> Result<(), D::Error> {
    Text::with_baseline(
        text,
        Point::new(x, y),
        MonoTextStyle::new(&FONT_10X20, color),
        Baseline::Top,
    )
    .draw(screen)?;
    Ok(())
}

// Draw opaque glyphs, including the trailing spaces, in a single pass.
fn draw_fixed_text<const WIDTH: usize, D: DrawTarget<Color = Rgb565>>(
    screen: &mut D,
    text: &str,
    at: Point,
    foreground: Rgb565,
    background: Rgb565,
) -> Result<(), D::Error> {
    let padded = display_text::padded::<WIDTH>(text);
    let text = str::from_utf8(&padded).expect("padding preserves UTF-8");
    let style = MonoTextStyleBuilder::new()
        .font(&FONT_10X20)
        .text_color(foreground)
        .background_color(background)
        .build();
    Text::with_baseline(text, at, style, Baseline::Top).draw(screen)?;
    Ok(())
}

fn draw_uptime<D: DrawTarget<Color = Rgb565>>(
    screen: &mut D,
    seconds: u64,
) -> Result<(), D::Error> {
    let digits = clock_digits(seconds);
    let text = str::from_utf8(&digits).expect("clock digits are ASCII");
    draw_fixed_text::<8, _>(screen, text, CLOCK_AT, TEXT, PANEL)
}
