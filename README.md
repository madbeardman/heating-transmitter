# Heating Transmitter

**[v0.1.1 — No RF](BENCHMARKS.md)** records the tested hardware, endurance, stability, mains power and release limitations. No RF refers to the CC1101. Wi-Fi remains enabled.

## v0.1.1 · Battery and power monitoring

On Basic Core v2.7, press **B** to view the hardware page. It shows the four-step
battery gauge, charger state and whether the unit is running on battery. Wait
five seconds for the first reading. Button A still controls the backlight and
monitoring continues in the dark. See the [build comparison and physical
checklist](DEVELOPMENT-BASELINE.md#v011-battery-monitoring-review).

### Board and register evidence

M5Stack specifies the **custom I²C IP5306** for the Basic v2.7. The schematic
identifies U5 as IP5306_I2C, with GPIO21 as SDA and GPIO22 as SCL on the bus
shared with Port A. The seven-bit address is **0x75** (wire bytes 0xEA/0xEB).
These two pins were free in the transmitter. I2C0 uses them at 100 kHz.
Leave the external bus free of address conflicts. The LCD, SD select, button
and backlight pins retain their assignments. The installed CC1101 has its
switches off and its driver remains uninitialised.

| Register | Read-only interpretation |
| --- | --- |
| 0x00, bits 4 and 5 | Configured charger and boost enables. These settings alone cannot identify the supply. |
| 0x70, bit 3 | Effective charger enable. M5Stack compares this with the charger configuration to distinguish a disabled charger from loss of input. This flag can remain set at charge completion. |
| 0x71, bit 3 | Full indication. Its initial state is unspecified. Report full only on a supplied charger with a matching top gauge indication. |
| 0x78, bits 7:4 | M5Stack’s custom indicator encoding. High nibbles 0, 8, C and E give 100, 75, 50 and 25% respectively. Other codes, including F, yield an unknown level. The low nibble does not encode extra precision. |
| 0x72, bit 2 | Output load indication. It cannot establish the input source. The monitor skips this register. |

The chip document describes the status bits and the read protocol. The 0x78
mapping comes from the board libraries. A generic IP5306 or another M5Stack
model may have a different interface. The chip has no cell-presence flag,
current measurement or voltage ADC. The schematic provides no dedicated
ESP32 battery-voltage input. The level is an indicator band, so the top
band can still accompany charging. A missing pack can mimic an installed
cell on USB. An attached, enabled pack and the normal board power path are
assumptions for interpreting the indications. A known disconnected pack
invalidates the gauge and charge interpretation even when the chip responds.
No voltage field is available.

Sources inspected for this release:

- [M5Stack Basic v2.7 pin map and coarse level table](https://docs.m5stack.com/en/core/Basic_v2.7)
  and [Basic v2.7 schematic, sheets 1 and 2](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/654/K001_V2.7_SCH.pdf#page=2).
- [Injoinic IP5306 I²C register manual, sections 1–3](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/IIC_IP5306_REG_V1.4_cn.pdf)
  and [M5Stack’s register manual](https://github.com/m5stack/M5-Schematic/blob/master/Core/IIC_IP5306_REG_V1.4.pdf).
- [M5Stack Power.cpp, level mapping](https://github.com/m5stack/M5Stack/blob/e4e05109297c/src/utility/Power.cpp#L303-L322),
  [M5Unified IP5306 driver](https://github.com/m5stack/M5Unified/blob/9aac9ffe76ad/src/utility/power/IP5306_Class.inl#L48-L95)
  and [M5Unified charge-state interpretation and presence limitation](https://github.com/m5stack/M5Unified/blob/9aac9ffe76ad/src/utility/Power_Class.inl#L4401-L4415).

### Sampling and error handling

A separate Embassy task owns I2C0. Every five seconds it reads 0x00, 0x70,
0x71, 0x78 and 0x70 in that order. Each transfer selects a single register
and uses a repeated START for its one-byte read. There are no register data
writes, scans, charger setup or key-flag clears. The two effective flags must
agree. Embassy limits the whole asynchronous poll to 25 ms. The ESP HAL can
add bounded synchronous bus cleanup on cancellation or bus faults. A failed
transfer, timeout, all-high response byte or invalid zero control byte discards
the sample. The next tick retries. Setup failure leaves the initial unknown
snapshot until reboot.

A short critical section publishes a single consistent copy. The HTTP and LCD
paths read that copy without performing bus operations. The hardware page
draws all fields on entry and then refreshes only changed battery values.
It retains the 10 × 20 font, with firmware and board details in the header,
CPU details at y=62, battery rows at y=82, 102 and 122, and network rows at
y=142 and 162. The bottom body row ends at y=181, just above uptime.
The rightmost padded value ends at x=315.

### Battery fields on GET /status

| Field | JSON values | Meaning |
| --- | --- | --- |
| `battery_level_percent` | 25, 50, 75, 100 or null | Coarse indication. An empty, unrecognised or unavailable gauge is null. |
| `battery_status` | `charging`, `fully_charged`, `discharging`, `unknown` | Effective charger plus full and level flags, subject to the checks below. |
| `running_on_battery` | true, false or null | Inferred supply on this board with its internal pack and USB-C as the only external input. |

When charging is configured and effective, the source is external (false).
With a recognised level, the status is charging until the completion flag
and top level agree. A full indication at a lower level leaves status unknown.
For battery operation (true), the configured charger **and** boost must be
enabled, the effective charger flag must be clear across the sample and the
gauge must show a recognised non-empty band. This follows the manufacturer’s
configured/effective distinction with extra checks. A full flag alone can
remain after unplugging. If charging is disabled or the evidence is insufficient,
source is null and status is unknown. An independently powered 5 V bus or
unusual supply arrangement would invalidate the source inference. The PMIC
does not measure the direction of cell current or provide a USB cable detector.

Before the first successful poll, or after a failed poll, the three additional
fields read `null`, `"unknown"` and `null`. Hardware labels use Unknown,
Charging, Discharging and Fully charged, with Yes/No/Unknown for the source.
Existing clients can continue using the original status keys. Health and
diagnostics retain their existing formats.

## Phase 5A software foundation

Version 0.1.0 completed all six software milestones, Steps 5A.8 through 5A.13.
Physical verification on 18 December 2026 covered deployment, the LCD and
buttons, Wi-Fi and DHCP, automatic reconnection, the read-only HTTP API and
IPv4 ping. Sixteen host tests passed. The
[development baseline](DEVELOPMENT-BASELINE.md) records the measurements,
test limitations and the planned 19–20 December stability run.

## Integrated LCD

Version 0.1.0 initializes the M5Stack Basic Core v2.7 (K001-V27) ILI9342C
IPS panel in its native 320 × 240 landscape orientation. The dark diagnostic
screen shows the application version, system and display readiness, Wi-Fi
status, IPv4 address and signal strength, RF module status, and uptime.

`src/main.rs` initializes the ESP32, prints the existing UART0 startup line and
starts the ESP32 scheduler, and runs the display loop in `src/display.rs`. The display module owns the board pins, panel
initialization and drawing. It holds the backlight off until the first draw
succeeds and reports initialization or drawing errors over UART0.
`src/uptime.rs` formats uptime from the HAL's monotonic clock as HH:MM:SS, with
hours wrapping at 100. Each page draws on entry. The eight opaque, fixed-width clock glyphs update once per elapsed second.
The dashboard updates the Wi-Fi status field only when its value changes.
The hardware information page updates the IPv4 and signal fields independently.
Dynamic fields use opaque, fixed-width text and leave the rest of the screen intact.

| Signal | ESP32 GPIO | Use |
|---|---:|---|
| LCD serial data / SPI MOSI | 23 | LCD writes on the panel's shared serial data line |
| SPI MISO | 19 | Shared bus return line for the microSD and future peripherals |
| SPI SCLK | 18 | SPI3 (VSPI), mode 0, 10 MHz |
| LCD CS | 14 | Active low, managed per SPI device transaction |
| LCD D/C | 27 | Command/data select |
| LCD reset | 33 | Active-low hardware reset |
| LCD backlight | 32 | Active high |
| microSD CS | 4 | Held high while the LCD owns the bus |

The [official v2.7 pin map](https://docs.m5stack.com/en/core/Basic_v2.7)
identifies the panel and pins. The [M5GFX board setup](https://github.com/m5stack/M5GFX/blob/master/src/M5GFX.cpp)
and [panel configuration](https://github.com/m5stack/M5GFX/blob/master/src/lgfx/v1/panel/Panel_Device.hpp)
inform the native orientation, BGR order and IPS inversion. Firmware uses
write-only LCD transactions at a conservative initial 10 MHz. Configure and
check brightness, orientation and colours when verifying future display changes.

Display dependencies are `mipidsi` for the ILI9342C, `embedded-graphics` for text
and shapes, `embedded-hal-bus` for device transactions and `embedded-hal` for
the delay trait. Display transactions use a 512-byte scratch buffer. A small
delay adapter uses the stable esp-hal monotonic timer.

The display already uses an SPI device with its own chip select.
`ExclusiveDevice` owns SPI3 for this step. To share the bus later, replace the
adapter with a coordinated shared-bus implementation with per-device chip
select and SPI settings. Check the [M146 pin map and switch options](https://docs.m5stack.com/en/module/Module_CC1101)
against the installed board before selecting its CS and interrupt pins.
GPIO14 and GPIO4 are already reserved for the LCD and microSD.

## Front buttons

| Button | ESP32 GPIO | Short press |
|---|---:|---|
| A | 39 | Toggle the LCD backlight |
| B | 38 | Switch between the dashboard and hardware information |
| C | 37 | Log a reserved press on UART0 |

The [Basic v2.7 pin map](https://docs.m5stack.com/en/core/Basic_v2.7) and
[board schematic](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/static/pdf/static/en/core/Basic_v2.7.pdf#page=6)
show active-low switches with board pull-ups. `src/buttons.rs` uses GPIO inputs
with internal pulls disabled and an independent 25 ms stability window for
each press and release. The main display loop polls nominally every 5 ms when
it is not drawing. It uses elapsed-time comparisons to debounce, without a
wait on a button edge. A held button fires once per debounced press. A button
held during initialization must be released before it can fire.

A controls the backlight GPIO only. Page switching, UART logs and monotonic
uptime continue while it is dark. B redraws the selected page and uses the
same uptime clock. C is reserved and leaves the screen unchanged. The footer
on each page shows the three button assignments.

The hardware page labels the model, processor description and flash capacity
as configured board information. Firmware version comes from Cargo metadata.
The active CPU frequency comes from the HAL at runtime when the page is drawn,
and uptime comes from the monotonic timer.

## Wi-Fi station

The firmware can join a 2.4 GHz WPA2-Personal network and lease an IPv4 address
by DHCP. With no credentials, it starts with Wi-Fi **Not configured** and
leaves the radio uninitialised. With credentials, the dashboard shows
**Connecting** on the first attempt, **Connected** once it has a DHCP lease,
**Disconnected** between attempts, and **Reconnecting** on subsequent attempts.
The hardware information page shows the assigned IPv4 address and AP RSSI in
dBm. A dash indicates an unavailable value. The IPv4 field updates only when
the address changes. While the page is visible, changed RSSI values are drawn
at most once every five seconds. Opening the page or re-enabling the backlight
shows the latest values immediately. The Wi-Fi task still samples RSSI about
once per second.

### Local credentials

From the project directory, copy the tracked placeholder example into a
private directory and replace the contents of both files in a local editor.

```sh
(umask 077; mkdir -p wifi.local; cp -n wifi.example/ssid wifi.example/password wifi.local/)
chmod 700 wifi.local
chmod 600 wifi.local/ssid wifi.local/password
```

Put the SSID in `wifi.local/ssid` (1–32 UTF-8 bytes) and the WPA2 passphrase
in `wifi.local/password` (8–63 printable ASCII bytes). Each file contains one
value, with an optional final newline. The build rejects the example placeholders
and reports invalid configuration without including credential values.

The build script generates configuration under Cargo's `OUT_DIR` with owner-only
file permissions on Unix. Both `wifi.local/` and the default `target/` directory
are Git-ignored. Configured release ELFs and flash images embed the credentials
and must be kept private. Anyone with access to the image or readable device
flash can recover them. Treat custom build output paths, backups and older
configured images as sensitive too. Changing or removing credentials requires
rebuilding and deploying again. Keep the access permissions on the credential
files and use a private build output directory on shared machines. The firmware
does not display or log either credential.

### Architecture

The project retains esp-hal. The current esp-rs stack provides ESP32 station
mode while preserving the existing display and button drivers. An ESP-IDF
migration would require changing this working hardware integration. The
[official esp-rs DHCP example](https://github.com/esp-rs/esp-hal/blob/main/examples/wifi/embassy_dhcp/src/main.rs)
demonstrates the radio, scheduler and DHCP stack together.

| Added dependency | Role |
|---|---|
| `esp-radio` 1.0.0-rc.0 | ESP32 Wi-Fi station driver and RSSI. Pinned release candidate. |
| `esp-rtos` 0.5 | Radio scheduling and Embassy integration, using TIMG0 timer 0. |
| `esp-alloc` 0.12 | Radio and scheduler allocator, with a 72 KiB RAM reservation. |
| `embassy-executor` 0.10 and `embassy-time` 0.5 | Async tasks and timers for networking and input polling. |
| `embassy-net` 0.9 | IPv4 DHCP, TCP and ICMP echo replies via smoltcp. |
| `static_cell` 2.1 and `critical-section` 1.2 | Static network resources and a consistent UI status snapshot. |
| `heapless` 0.9 | Fixed-capacity formatting of the runtime IPv4 and RSSI values. |

`src/wifi.rs` owns the station and DHCP runner. Both yield while waiting for
network events. The display loop polls the buttons and reads a snapshot
independently of these waits. Association retries wait 1, 2, 4, 8, 16, then
at most 30 seconds between attempts. Obtaining a lease resets the backoff.
A lost link clears the address and RSSI. The stack continues renewing or
requesting a lease while associated. The HTTP task uses a separate TCP socket
on the same stack.

### Troubleshooting and board checks

- **Not configured** means credentials were absent at build time. Verify the
  local directory and rebuild with the locked dependencies.
- With repeated association failures, check the SSID, passphrase, 2.4 GHz
  coverage and WPA2-Personal availability. WPA3-only and enterprise networks
  are outside this configuration.
- If UART reports association and the hardware page has no IPv4 address, check the
  router's DHCP service and whether it has available leases.
- After deployment approval, verify DHCP and plausible RSSI, turn the test AP
  off and back on, and confirm that Wi-Fi recovers and the address reappears.
  During the outage, verify uptime and both display pages remain responsive
  and that the backlight and reserved button still behave as before.

## Local HTTP API

The read-only API listens on port 80 after DHCP supplies an IPv4 address. Use
it on a trusted local network. It is unauthenticated and unencrypted. The
firmware exposes no credentials, SSIDs or MAC addresses through the API.
Requests receive JSON with `Content-Type: application/json` and
`Cache-Control: no-store`. The server sends no CORS headers.

| Endpoint | HTTP 200 response |
|---|---|
| `GET /health` | `status` is `"ok"` when the HTTP service can reply. This carries no RF or boiler status. |
| `GET /status` | Includes the three battery fields described above.  `device_name` is the Cargo application name, `firmware_version` is the Cargo version, and `uptime_seconds` comes from the monotonic clock. `system_status` is `"ready"` while the firmware serves requests. `wifi_status` is the last station state (`not_configured`, `connecting`, `connected`, `disconnected` or `reconnecting`). `rf_module_status` is `"not_initialised"`. |
| `GET /diagnostics` | `hardware_model` is the configured board name. `ipv4_address` is the DHCP address as a string, and `rssi_dbm` is the last driver sample as an integer. Unavailable data is `null`. `heap_total_bytes`, `heap_used_bytes`, `heap_free_bytes` and `heap_peak_used_bytes` are allocator statistics in bytes, or `null` if unavailable. `wifi_reconnection_count` counts successful new associations that restored a lease after the first acquisition since boot. `display_backlight_on` is the current firmware-controlled output state as a boolean. |

The 72 KiB heap reservation serves the allocator. Reported usage covers that
allocator's managed regions and includes its bookkeeping. It excludes static
data and task stacks and does not measure total ESP32 RAM. Free bytes are
aggregate space, and the maximum usage is esp-alloc's estimate since boot.
Detailed statistics add bookkeeping to allocation and deallocation. The HTTP
task reads the counters on diagnostics requests without sampling them in the
display or Wi-Fi loops.

The server accepts HTTP/1.0 and HTTP/1.1, one connection and one request at
a time. It closes each connection after replying. A request may use up to
1,024 bytes of headers, including the request line and terminating CRLFs.
GET requests with bodies or transfer encoding are rejected. A malformed
request returns 400, an unknown GET path 404, an unsupported method 405 with
`Allow: GET`, and oversized headers 431. Error bodies contain an `error`
string. The listener gives a partial TCP handshake at most a 10-second
accept window. After accepting, it allows three seconds to receive headers
and two seconds to send and acknowledge the response. It releases abandoned
connections automatically. When the IPv4 configuration is lost, it drops the
socket and resumes listening once DHCP is available again.

The earlier configuration supported ARP and DHCP but omitted Embassy's
`auto-icmp-echo-reply` feature. The feature is now enabled, which allows
smoltcp to reply to IPv4 echo requests without an application ICMP socket.
The 18 December 2026 on-device check received all four echo replies from the Mac.

### HTTP acceptance checks after deployment

Replace the IP if the router assigned a different lease.

```sh
base=http://192.168.1.59
curl -i --max-time 5 "$base/health"
curl -i --max-time 5 "$base/status"
curl -i --max-time 5 "$base/diagnostics"
curl -i --max-time 5 "$base/unknown"
curl -i --max-time 5 -X POST "$base/status"
curl -i --max-time 5 -H "X-Test: $(printf '%01024d' 0)" "$base/health"
ping -c 3 192.168.1.59
```

Expect 200, 200, 200, 404, 405 and 431 from the curl commands. Toggle the
backlight and check `display_backlight_on` in diagnostics. With a test AP,
disconnect and restore Wi-Fi without rebooting the board, then repeat the
requests at the current IP. Check that the reconnection counter increased,
uptime continued and all buttons remained responsive.

## Development

The project selects the installed Espressif toolchain named `esp` locally via
`rust-toolchain.toml`. Verified compiler version is 1.100.0-nightly (860c29730).
Cargo builds `core` and `alloc` from the Rust sources included with the toolchain.
Cargo.lock records the resolved firmware dependencies. The first build can
require fetching crates. The diagnostic firmware operates locally with USB serial and the integrated LCD.

Run the following from the project directory.

```sh
source ~/export-esp.sh
cargo build --release --locked
cargo fmt --all -- --check
cargo clippy --release --locked -- -D warnings
rustc +stable --edition 2024 --test src/uptime.rs -o target/uptime-tests
./target/uptime-tests
rustc +stable --edition 2024 --test src/buttons.rs -o target/button-tests
./target/button-tests
rustc +stable --edition 2024 --test src/wifi_retry.rs -o target/wifi-retry-tests
./target/wifi-retry-tests
CARGO_PKG_NAME=heating-transmitter CARGO_PKG_VERSION=0.1.1 \
  rustc +stable --edition 2024 --test src/http_protocol.rs -o target/http-tests
./target/http-tests
```

The release ELF is `target/xtensa-esp32-none-elf/release/heating-transmitter`.
The host tests exercise uptime formatting, button debouncing and press edges,
the Wi-Fi backoff and reconnection count, battery decoding and recovery, HTTP parsing and JSON responses. Generate an ESP32
image from the linked ELF for an offline image check.

```sh
espflash save-image --chip esp32 --flash-size 16mb --merge \
  target/xtensa-esp32-none-elf/release/heating-transmitter \
  target/heating-transmitter-esp32-v0.1.1.bin
```

## Flash and monitor after review and explicit approval

With the release ELF built and flashing approved, flash and monitor at 115200 baud.

```sh
espflash flash --chip esp32 --flash-size 16mb \
  --port /dev/cu.usbserial-5B1E0353411 --monitor --monitor-baud 115200 \
  target/xtensa-esp32-none-elf/release/heating-transmitter
```

Attach to the serial output separately with the following command.

```sh
espflash monitor --port /dev/cu.usbserial-5B1E0353411 --monitor-baud 115200 \
  --elf target/xtensa-esp32-none-elf/release/heating-transmitter
```

The application prints startup and display diagnostics once per boot. If it
has already booted when monitoring starts, use the board's reset control
while the monitor is open. The success path emits the following lines.

```text
heating-transmitter v0.1.1 startup successful
Display: initialising ILI9342C (320x240, SPI mode 0 at 10 MHz)
Display: initialised, diagnostic screen drawn, backlight enabled
```

For a button regression check, verify the dashboard and both footers.
Hold A and B individually to check that each acts once, then release and press
again. With the backlight off, switch pages with B and press C to confirm its
reserved UART message. Turn the backlight on and verify that the selected page
and elapsed uptime are correct.
