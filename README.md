# Heating Transmitter

## Development

The project selects the installed Espressif toolchain named `esp` locally via
`rust-toolchain.toml`. Verified compiler version is 1.100.0-nightly (860c29730).
Cargo builds `core` from the Rust sources included with the toolchain.
Cargo.lock records the resolved firmware dependencies. The first build can
require fetching crates. The firmware operates locally, with serial as its sole
interface in this step.

From the project directory:

```sh
source ~/export-esp.sh
cargo build --release --locked
rustfmt +stable --edition 2024 --check src/main.rs
cargo clippy --release --locked -- -D warnings
```

The release ELF is `target/xtensa-esp32-none-elf/release/heating-transmitter`.
This bare-metal binary has no host test harness. An offline ESP32 image check
uses the ELF without a serial connection:

```sh
espflash save-image --chip esp32 --flash-size 16mb --merge \
  target/xtensa-esp32-none-elf/release/heating-transmitter \
  target/heating-transmitter-esp32.bin
```

## Flash and monitor after review and explicit approval

With the release ELF built, flash and monitor at 115200 baud:

```sh
espflash flash --chip esp32 --flash-size 16mb \
  --port /dev/cu.usbserial-5B1E0353411 --monitor --monitor-baud 115200 \
  target/xtensa-esp32-none-elf/release/heating-transmitter
```

To attach to the serial output separately:

```sh
espflash monitor --port /dev/cu.usbserial-5B1E0353411 --monitor-baud 115200 \
  --elf target/xtensa-esp32-none-elf/release/heating-transmitter
```

The application emits one line per boot. If it has already booted when
monitoring starts, use the board's reset control while the monitor is open.
Expected application line:

```text
heating-transmitter v0.1.0 startup successful
```

The linked binary and ESP32 image are verified on the development host. The
serial startup line awaits the approved on-board smoke test.
