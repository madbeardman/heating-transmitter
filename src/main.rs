#![no_std]
#![no_main]

use core::panic::PanicInfo;
use esp_hal::main;
use esp_println::println;

esp_bootloader_esp_idf::esp_app_desc!();

#[main]
fn main() -> ! {
    let _peripherals = esp_hal::init(esp_hal::Config::default());
    println!(
        "{} v{} startup successful",
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION")
    );
    idle()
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
