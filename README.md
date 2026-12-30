**v0.4.4 — RF session UART logging, pending physical acceptance**
The installed M146 shares SPI3 with the LCD at runtime. The boot probe
confirmed PARTNUM 0x00, VERSION 0x14 and MARCSTATE 0x01 (IDLE) without error.
The CC1101 boots in IDLE. Button C starts or stops passive reception. Wi-Fi and
the read-only HTTP service remain active. No heating control is enabled.

The owner verified the 30-second timeout, manual wake, clean rendering after
wake and page changes, and the revised battery and power-source labels. Holding GPIO25 low eliminated the recurring
tick. Leave SW1-1 OFF. Residual hiss was acceptable. The electrical cause
remains unknown.

- [Battery, recharge and mains benchmarks](BENCHMARKS.md)
- [Physical acceptance and build comparison](DEVELOPMENT-BASELINE.md)
- [Switch settings, SPI sequencing and reset limitations](docs/CC1101-HARDWARE-INTEGRATION.md)

## Roadmap

| Version | Milestone |
|---|---|
| v0.2.0 | Released: CC1101 initialisation in IDLE and display improvements |
| v0.3.x | Parked — authenticated local OTA updates, firmware validation, rollback and recovery |
| v0.4.x | RF reception and Salus packet decoding |
| v0.5.x | RF diagnostics and range testing |
| v0.6.x | RF transmission and receiver control |
| v0.7.x | Operational reliability and fail-safe testing |
| v0.8.x | Heating Core integration |
| v0.9.x | Power optimisation and household trials |
| v1.0.0 | Production release |

[Step 4A — Passive Salus reception](docs/RF-RECEPTION-ARCHITECTURE.md) is approved.
Steps 4B–4C passed physical acceptance. Step 4D awaits an on-air comparison.
[Step 3A — Local OTA architecture](docs/OTA-ARCHITECTURE.md) is parked.
Use manual USB flashing for the current release.

## Versioning policy

Assign each changed firmware build a unique version before delivering it for
physical testing. Increment the patch for incremental builds and fixes. Start a
new functional milestone by incrementing the minor version and resetting the
patch to zero. Never reuse a version for different firmware. Keep Cargo package
metadata and its lockfile entry, the LCD, UART and HTTP firmware_version in
sync. The firmware uses CARGO_PKG_VERSION for these surfaces. Documentation-only
changes require no version bump.

Steps 2C through 2E.1 shared the development number 0.2.0 before this policy.
Only the physically accepted Step 2E.1 firmware is the v0.2.0 release baseline.

## v0.1.1 · Battery and power monitoring

Press **B** for the hardware page. It shows battery state and power source. Wait
five seconds for the first reading. Button A still controls the backlight and
monitoring continues in the dark. See the
[build comparison and physical checklist](DEVELOPMENT-BASELINE.md#v011-battery-monitoring-review).

### Board and register evidence

M5Stack specifies the **custom I²C IP5306** for the Basic v2.7. The schematic
identifies U5 as IP5306_I2C, with GPIO21 as SDA and GPIO22 as SCL on the bus
shared with Port A. The seven-bit address is **0x75** (wire bytes 0xEA/0xEB).
These two pins were free in the transmitter. I2C0 uses them at 100 kHz. Leave
the external bus free of address conflicts. The LCD, SD select, button and
backlight pins retain their assignments. See the hardware guide for the
installed M146 switch settings.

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
current measurement or voltage ADC. The schematic provides no dedicated ESP32
battery-voltage input. The level is an indicator band, so the top band can still
accompany charging. A missing pack can mimic an installed cell on USB. An
attached, enabled pack and the normal board power path are assumptions for
interpreting the indications. A known disconnected pack invalidates the gauge
and charge interpretation even when the chip responds. No voltage field is
available.

Sources inspected for this release:

- [M5Stack Basic v2.7 pin map and coarse level table](https://docs.m5stack.com/en/core/Basic_v2.7)
  and [Basic v2.7 schematic, sheets 1 and 2](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/654/K001_V2.7_SCH.pdf#page=2).
- [Injoinic IP5306 I²C register manual, sections 1–3](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/IIC_IP5306_REG_V1.4_cn.pdf)
  and [M5Stack’s register manual](https://github.com/m5stack/M5-Schematic/blob/master/Core/IIC_IP5306_REG_V1.4.pdf).
-
  [M5Stack Power.cpp, level mapping](https://github.com/m5stack/M5Stack/blob/e4e05109297c/src/utility/Power.cpp#L303-L322),
  [M5Unified IP5306 driver](https://github.com/m5stack/M5Unified/blob/9aac9ffe76ad/src/utility/power/IP5306_Class.inl#L48-L95)
  and
  [M5Unified charge-state interpretation and presence limitation](https://github.com/m5stack/M5Unified/blob/9aac9ffe76ad/src/utility/Power_Class.inl#L4401-L4415).

### Sampling and error handling

A separate Embassy task owns I2C0. Every five seconds it reads 0x00, 0x70, 0x71,
0x78 and 0x70 in that order. Each transfer selects a single register and uses a
repeated START for its one-byte read. There are no register data writes, scans,
charger setup or key-flag clears. The two effective flags must agree. Embassy
limits the whole asynchronous poll to 25 ms. The ESP HAL can add bounded
synchronous bus cleanup on cancellation or bus faults. A failed transfer,
timeout, all-high response byte or invalid zero control byte discards the
sample. The next tick retries. Setup failure leaves the initial unknown snapshot
until reboot.

A short critical section publishes a single consistent copy. The HTTP and LCD
paths read that copy without performing bus operations. The hardware page draws
all fields on entry and then refreshes only changed battery values. The hardware
page keeps the 10 × 20 font, board, firmware, CC1101 identification and uptime.
The processor row starts at y=62. The two battery rows at y=92 and 112 leave 10
pixels above and below the group. IPv4 and signal start at y=142 and 162. Values
begin at x=166 after labels at x=16. All four values use 15 opaque cells through
x=315, including padding to erase stale suffixes.

| LCD label | Value from the existing /status reading |
|---|---|
| Battery state | Fully charged only for validated fully_charged. Otherwise 100%, 75%, 50%, 25% or Unknown. |
| Running on | USB for false, Battery for true, Unknown for null. USB-C is assumed to be the only external supply. |

A full gauge can still show 100% during charging. Unsupported bands never imply
0%. The LCD mapping leaves sampling, PMIC decoding and JSON unchanged.

### Battery fields on GET /status

| Field | JSON values | Meaning |
| --- | --- | --- |
| `battery_level_percent` | 25, 50, 75, 100 or null | Coarse indication. An empty, unrecognised or unavailable gauge is null. |
| `battery_status` | `charging`, `fully_charged`, `discharging`, `unknown` | Effective charger plus full and level flags, subject to the checks below. |
| `running_on_battery` | true, false or null | Inferred supply on this board with its internal pack and USB-C as the only external input. |

When charging is configured and effective, the source is external (false). With
a recognised level, the status is charging until the completion flag and top
level agree. A full indication at a lower level leaves status unknown. For
battery operation (true), the configured charger **and** boost must be enabled,
the effective charger flag must be clear across the sample and the gauge must
show a recognised non-empty band. This follows the manufacturer’s
configured/effective distinction with extra checks. A full flag alone can remain
after unplugging. If charging is disabled or the evidence is insufficient,
source is null and status is unknown. An independently powered 5 V bus or
unusual supply arrangement would invalidate the source inference. The PMIC does
not measure the direction of cell current or provide a USB cable detector.

Before the first successful poll, or after a failed poll, the three additional
fields read `null`, `"unknown"` and `null`. Both LCD values then show Unknown.
Existing clients can continue using the original status keys. Health and
diagnostics retain their existing formats.

## Phase 5A software foundation

Version 0.1.0 completed all six software milestones, Steps 5A.8 through 5A.13.
Physical verification on 18 December 2026 covered deployment, the LCD and
buttons, Wi-Fi and DHCP, automatic reconnection, the read-only HTTP API and IPv4
ping. Sixteen host tests passed. The
[development baseline](DEVELOPMENT-BASELINE.md) records the measurements, test
limitations and the planned 19–20 December stability run.

## Integrated LCD

Version 0.1.0 initializes the M5Stack Basic Core v2.7 (K001-V27) ILI9342C IPS
panel in its native 320 × 240 landscape orientation. The dark diagnostic screen
shows the application version, system and display readiness, Wi-Fi status, IPv4
address and signal strength, RF module status, and uptime.

`src/main.rs` initializes the ESP32, prints the existing UART0 startup line and
starts the ESP32 scheduler, and runs the display loop in `src/display.rs`. The
display module owns the board pins, panel initialization and drawing. It holds
the backlight off until the first draw succeeds and reports initialization or
drawing errors over UART0. `src/uptime.rs` formats uptime from the HAL's
monotonic clock as HH:MM:SS, with hours wrapping at 100. Startup clears the
entire LCD once. Page switches and wakes clear only the 320 × 122 body (y=60
through 181) and replace the header and button text in opaque fixed cells.
Common uptime and button chrome remain in place. During ordinary illuminated
operation the display writes only changed fields. The eight opaque, fixed-width
clock glyphs update once per elapsed second. The dashboard updates the Wi-Fi
status field only when its value changes. The hardware information page updates
the IPv4 and signal fields independently. Dynamic fields use opaque, fixed-width
text and leave the rest of the screen intact.

| Signal | ESP32 GPIO | Use |
|---|---:|---|
| LCD serial data / SPI MOSI | 23 | LCD writes on the panel's shared serial data line |
| SPI MISO | 19 | Shared return line for microSD and CC1101 SO |
| SPI SCLK | 18 | SPI3 (VSPI), mode 0, 10 MHz |
| LCD CS | 14 | Active low, managed per SPI device transaction |
| LCD D/C | 27 | Command/data select |
| LCD reset | 33 | Active-low hardware reset |
| LCD backlight | 32 | Active high |
| microSD CS | 4 | Held high while the LCD owns the bus |

The [official v2.7 pin map](https://docs.m5stack.com/en/core/Basic_v2.7)
identifies the panel and pins. The
[M5GFX board setup](https://github.com/m5stack/M5GFX/blob/master/src/M5GFX.cpp)
and
[panel configuration](https://github.com/m5stack/M5GFX/blob/master/src/lgfx/v1/panel/Panel_Device.hpp)
inform the native orientation, BGR order and IPS inversion. Firmware uses
write-only LCD transactions at a conservative initial 10 MHz. Configure and
check brightness, orientation and colours when verifying future display changes.

Display dependencies are `mipidsi` for the ILI9342C, `embedded-graphics` for
text and shapes, `embedded-hal-bus` for device transactions and `embedded-hal`
for the delay trait. Display transactions use a 512-byte scratch buffer. A small
delay adapter uses the stable esp-hal monotonic timer.

The display task owns SPI3. It serves a 1 MHz CC1101 MARCSTATE read after
startup and before page changes or wake redraws, then restores 10 MHz for the LCD.
GPIO15 and GPIO14 select one device at a time. GPIO13 and 35 remain inputs.
GPIO4 stays high. Keep the microSD slot empty during validation.

### Supervised Family C session (v0.4.4)

With antenna fitted and UART at 115200, confirm the boot IDLE check, then
press and release **C** once. Press C again to stop or wait 40 minutes.
Expect these UART lines alongside the existing diagnostics:

```text
Button C pressed: requesting RF reception
RF reception started: RX verified

Button C pressed: requesting RF stop
RF reception stopped: IDLE verified
```

Automatic expiry instead prints:

```text
RF reception stopped: 40-minute session limit reached
RF module: IDLE verified
```

A request does not confirm a state change. Check any failure line and the
separate cleanup result in the technical summary.

Only the front button starts reception. Reset returns to the idle boot path.

v0.4.3 passed physical checks for corrected measured temperature decoding and
stale thermostat data handling.

v0.4.1 received 15 valid frames in five complete groups in 40 minutes with
zero lost events, timeouts, overflows, recoveries or drops. Maximum service
latency was 2.371 ms (2 ms target), maximum rearm 4.795 ms. Automatic IDLE
passed. Independent RTL-SDR comparison remains outstanding.

UART adds the candidate identifier (bytes 1–2 in wire order), demand (byte 3
mask 0x20), and temperatures in unsigned hundredths of a degree Celsius.
UART and `/thermostat` share the same zero-based decoder. Measured bytes 4–5
are little-endian (`43 07` = 18.59 °C). Target bytes 9–10 are big-endian
(`07 D0` = 20.00 °C). Only frames passing both checks refresh the single cached reading,
including after the UART limit.

Observe ordinary thermostat traffic for 35–40 minutes alongside the independent
SDR. Compare the 16 bytes and relative sync/end times (boot µs) of `C #` lines.
RSSI uses a nominal 74 dB offset. LQI masks the unused hardware CRC flag.
UART limits each run to 36 valid records, eight invalid summaries, minute
counters and final totals. Check page switches, timeout, dark reception, wake,
battery, Wi-Fi and HTTP. See the [acceptance criteria](docs/RF-RECEPTION-ARCHITECTURE.md).

## Front buttons

| Button | ESP32 GPIO | Short press |
|---|---:|---|
| A | 39 | Off immediately when lit, wake for 30 seconds when dark |
| B | 38 | Select the other page even in darkness. Restart the timer only when lit. |
| C | 37 | Toggle the Family C session. Restart the timer only when lit. |

The [Basic v2.7 pin map](https://docs.m5stack.com/en/core/Basic_v2.7) and
[board schematic](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/static/pdf/static/en/core/Basic_v2.7.pdf#page=6)
show active-low switches with board pull-ups. `src/buttons.rs` uses GPIO inputs
with internal pulls disabled and an independent 25 ms stability window for each
press and release. The main display loop polls nominally every 5 ms when it is
not drawing. It uses elapsed-time comparisons to debounce, without a wait on a
button edge. A held button fires once per debounced press. A button held during
initialization must be released before it can fire.

### Mandatory inactivity timeout

Startup illumination begins after the first successful draw. The existing poll
loop checks a 30,000 ms monotonic deadline on either page. At expiry the next
poll drives GPIO32 low. Scheduling, drawing and debouncing can affect observed
timing. B and C at the deadline cannot wake the screen. A at expiry starts a
fresh interval. Holding a key produces just one edge. No permanent-on setting.
Time, network, battery and HTTP activity never renew this deadline.

When dark, buttons still work without LCD transactions. B changes the selected
page in memory and C toggles reception. A refreshes the selected page and uptime from
current snapshots before raising the backlight. Partial updates resume while
visible. The Wi-Fi, HTTP and battery tasks continue. Reception continues in darkness.

### USB and battery transitions

Only the display loop owns active-high GPIO32. The battery monitor reads the
PMIC and does not write its configuration or control the light. A power-source
change during continuous execution cannot reset the software deadline. A restart
runs the ordinary timed startup again. USB removal has previously rebooted this
board. The owner also saw illumination on power changes, but its specific cause
was not captured. Check the UART startup line and /status uptime_seconds
alongside /diagnostics display_backlight_on. That boolean tracks the command to
the output. It cannot measure emitted light, pad levels during reset or a
hardware override. Record any mismatch with uptime and power direction.

### Step 2E.1 physical checks

The owner accepted this display revision. Keep these checks for regression testing.

1. Check startup and CC1101 idle P00 V14 S01. With Wi-Fi connected and
   “Initialised” visible, press **B** repeatedly. Inspect both directions,
   including the gaps, IP and signal rows and the Dashboard's bottom two blank
   rows. Check header, processor, firmware, page hint and uptime.
2. On Hardware compare **Battery state:** and **Running on:** with /status. Look
   for clean changes from Fully charged to a percentage and Battery to USB as
   readings become available. Check full IPv4 and label spacing.
3. Allow both pages to time out (~30 seconds). Check /diagnostics shows
   display_backlight_on false. Use A for same-page wake and manual off. Press B
   while dark, then A to wake on the other page. Confirm fresh fields, no
   remnants and true diagnostics. C toggles RX and renews the timer only
   when lit. Check for silence during clock updates.
4. Confirm Wi-Fi and reconnect, battery updates, /health, /status and
   /diagnostics while dark. Check USB-C removal and reconnection with the pack
   enabled. Compare uptime and UART for a reboot and allow 30 seconds after any
   new startup. Verify neither power direction leaves the light on.

The hardware page labels the model, processor description and flash capacity as
configured board information. Firmware version comes from Cargo metadata. The
active CPU frequency comes from the HAL at runtime when the page is drawn, and
uptime comes from the monotonic timer.

## Wi-Fi station

The firmware can join a 2.4 GHz WPA2-Personal network and lease an IPv4 address
by DHCP. With no credentials, it starts with Wi-Fi **Not configured** and leaves
the Wi-Fi station uninitialised. With credentials, the dashboard shows
**Connecting** on the first attempt, **Connected** once it has a DHCP lease,
**Disconnected** between attempts, and **Reconnecting** on subsequent attempts.
The hardware information page shows the assigned IPv4 address and AP RSSI in
dBm. A dash indicates an unavailable value. The IPv4 field updates only when the
address changes. While the page is visible, changed RSSI values are drawn at
most once every five seconds. Opening the page or re-enabling the backlight
shows the latest values immediately. The Wi-Fi task still samples RSSI about
once per second.

### Local credentials

From the project directory, copy the tracked placeholder example into a private
directory and replace the contents of both files in a local editor.

```sh
(umask 077; mkdir -p wifi.local; cp -n wifi.example/ssid wifi.example/password wifi.local/)
chmod 700 wifi.local
chmod 600 wifi.local/ssid wifi.local/password
```

Put the SSID in `wifi.local/ssid` (1–32 UTF-8 bytes) and the WPA2 passphrase in
`wifi.local/password` (8–63 printable ASCII bytes). Each file contains one
value, with an optional final newline. The build rejects the example
placeholders and reports invalid configuration without including credential
values.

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
independently of these waits. Association retries wait 1, 2, 4, 8, 16, then at
most 30 seconds between attempts. Obtaining a lease resets the backoff. A lost
link clears the address and RSSI. The stack continues renewing or requesting a
lease while associated. The HTTP task uses a separate TCP socket on the same
stack.

### Troubleshooting and board checks

- **Not configured** means credentials were absent at build time. Verify the
  local directory and rebuild with the locked dependencies.
- With repeated association failures, check the SSID, passphrase, 2.4 GHz
  coverage and WPA2-Personal availability. WPA3-only and enterprise networks are
  outside this configuration.
- If UART reports association and the hardware page has no IPv4 address, check
  the router's DHCP service and whether it has available leases.
- After deployment approval, verify DHCP and plausible RSSI, turn the test AP
  off and back on, and confirm that Wi-Fi recovers and the address reappears.
  During the outage, verify uptime and both display pages remain responsive and
  that the backlight and C button still behave as before.

## Local HTTP API

The read-only API listens on port 80 after DHCP supplies an IPv4 address. Use it
on a trusted local network. It is unauthenticated and unencrypted. The firmware
exposes no credentials, SSIDs or MAC addresses through the API. Requests receive
JSON with `Content-Type: application/json` and `Cache-Control: no-store`. The
server sends no CORS headers.

| Endpoint | HTTP 200 response |
|---|---|
| `GET /health` | `status` is `"ok"` when the HTTP service can reply. This carries no RF or boiler status. |
| `GET /status` | Includes the three battery fields described above.  `device_name` is the Cargo application name, `firmware_version` is the Cargo version, and `uptime_seconds` comes from the monotonic clock. `system_status` is `"ready"` while the firmware serves requests. `wifi_status` is the last station state (`not_configured`, `connecting`, `connected`, `disconnected` or `reconnecting`). `rf_module_status` is `not_initialised`, `idle`, `receiving` or `error` based on verified hardware state and faults. |
| `GET /diagnostics` | `hardware_model` is the configured board name. `ipv4_address` is the DHCP address as a string, and `rssi_dbm` is the last driver sample as an integer. Unavailable data is `null`. `heap_total_bytes`, `heap_used_bytes`, `heap_free_bytes` and `heap_peak_used_bytes` are allocator statistics in bytes, or `null` if unavailable. `wifi_reconnection_count` counts successful new associations that restored a lease after the first acquisition since boot. `display_backlight_on` is the current firmware-controlled output state as a boolean. `rf_marcstate` is the last verified hardware value (1 IDLE, 13 RX, null before verification), including during recovery and shutdown. `rf_init_error` retains the boot fault. HTTP never queries SPI. |
| `GET /thermostat` | `availability` is `unavailable` before the first valid frame, `current` during verified RX for less than 720 seconds after a valid frame in this session, otherwise `stale`. The 12-minute limit allows two minutes beyond the observed ten-minute cadence. Only current readings set `available:true` and a boolean `heating_demand`. Otherwise demand is null. `age_seconds` counts whole seconds since frame end. `candidate_id` (four hex digits), `measured_temperature_c` and `target_temperature_c` remain as last observations when stale. These fields and age are null before reception. |

The 72 KiB heap reservation serves the allocator. Reported usage covers that
allocator's managed regions and includes its bookkeeping. It excludes static
data and task stacks and does not measure total ESP32 RAM. Free bytes are
aggregate space, and the maximum usage is esp-alloc's estimate since boot.
Detailed statistics add bookkeeping to allocation and deallocation. The HTTP
task reads the counters on diagnostics requests without sampling them in the
display or Wi-Fi loops.

The server accepts HTTP/1.0 and HTTP/1.1, one connection and one request at a
time. It closes each connection after replying. A request may use up to 1,024
bytes of headers, including the request line and terminating CRLFs. GET requests
with bodies or transfer encoding are rejected. A malformed request returns 400,
an unknown GET path 404, an unsupported method 405 with `Allow: GET`, and
oversized headers 431. Error bodies contain an `error` string. The listener
gives a partial TCP handshake at most a 10-second accept window. After
accepting, it allows three seconds to receive headers and two seconds to send
and acknowledge the response. It releases abandoned connections automatically.
When the IPv4 configuration is lost, it drops the socket and resumes listening
once DHCP is available again.

The earlier configuration supported ARP and DHCP but omitted Embassy's
`auto-icmp-echo-reply` feature. The feature is now enabled, which allows smoltcp
to reply to IPv4 echo requests without an application ICMP socket. The 18
December 2026 on-device check received all four echo replies from the Mac.

### HTTP acceptance checks after deployment

Replace the IP if the router assigned a different lease.

```sh
base=http://192.168.1.59
curl -i --max-time 5 "$base/health"
curl -i --max-time 5 "$base/status"
curl -i --max-time 5 "$base/diagnostics"
curl -i --max-time 5 "$base/thermostat"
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
Cargo builds `core` and `alloc` from the Rust sources included with the
toolchain. Cargo.lock records the resolved firmware dependencies. The first
build can require fetching crates. The diagnostic firmware operates locally with
USB serial and the integrated LCD.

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
rustc +stable --edition 2024 --test src/display_text.rs -o target/display_text-tests
./target/display_text-tests
rustc +stable --edition 2024 --test src/wifi_retry.rs -o target/wifi-retry-tests
./target/wifi-retry-tests
CARGO_PKG_NAME=heating-transmitter CARGO_PKG_VERSION=0.4.4 \
  rustc +stable --edition 2024 --test src/http_protocol.rs -o target/http-tests
./target/http-tests
```

The release ELF is `target/xtensa-esp32-none-elf/release/heating-transmitter`.
The host tests exercise uptime formatting, button debouncing, page selection and
inactivity deadlines, the Wi-Fi backoff and reconnection count, battery decoding
and recovery, LCD labels and padding, HTTP parsing and JSON responses. Generate
an ESP32 image from the linked ELF for an offline image check.

```sh
espflash save-image --chip esp32 --flash-size 16mb --merge \
  target/xtensa-esp32-none-elf/release/heating-transmitter \
  target/heating-transmitter-esp32-v0.4.4.bin
```

## Flash and monitor after review and explicit approval

With the release ELF built and flashing approved, flash and monitor at 115200
baud.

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

The application prints startup and display diagnostics once per boot. If it has
already booted when monitoring starts, use the board's reset control while the
monitor is open. Example successful startup (interleaved task messages omitted):

```text
heating-transmitter v0.4.4 startup successful
Display: initialising ILI9342C (320x240, SPI mode 0 at 10 MHz)
CC1101: idle Report { part: Some(0), version: Some(20), state: Some(1), error: None }
Display: initialised, diagnostic screen drawn, backlight enabled
```

For a button regression check, verify the dashboard and both footers. Hold A and
B individually to check that each acts once, then release and press again. With
the backlight off, switch pages with B and press C to check the RX start message, then C again to stop. Turn the backlight on and verify that the selected page and elapsed
uptime are correct.
