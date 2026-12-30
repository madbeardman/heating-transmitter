#![no_std]
#![no_main]

mod battery;
mod buttons;
mod display;
mod http;
mod http_protocol;
mod uptime;
mod wifi;
mod wifi_retry;

use core::panic::PanicInfo;
use embassy_executor::Spawner;
use esp_hal::timer::timg::TimerGroup;
use esp_println::println;

esp_bootloader_esp_idf::esp_app_desc!();

#[esp_rtos::main]
async fn main(spawner: Spawner) {
    let peripherals = esp_hal::init(esp_hal::Config::default());
    println!(
        "{} v{} startup successful",
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION")
    );
    let (display_pins, timer, radio, power_bus) = display::DisplayPins::take_from(peripherals);
    esp_alloc::heap_allocator!(size: 72 * 1024);
    esp_rtos::start(TimerGroup::new(timer).timer0);
    wifi::start(spawner, radio);
    spawner.spawn(battery::monitor(power_bus).expect("single battery monitor"));
    display::run(display_pins).await;
}

#[panic_handler]
fn panic(info: &PanicInfo<'_>) -> ! {
    println!("Firmware panic: {}", info);
    idle()
}

fn idle() -> ! {
    loop {
        core::hint::spin_loop();
    }
}
