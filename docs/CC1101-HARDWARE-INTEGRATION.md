# CC1101 hardware integration · v0.2.0 — RF Initialised, Idle


**Owner-reported Step 2B complete.** M146 fitted with antenna attached.
SW1 OFF ON OFF OFF and SW2 ON OFF OFF OFF ON OFF. The switch table below
matches GPIO15 CSN, GPIO35 GDO2 and GPIO13 GDO0. v0.1.1 booted after the change
and Wi-Fi, HTTP and battery monitoring worked. The owner approved supervised
development without a meter or scope. Reset-time CSN bias and waveforms remain
unverified. Successful startup cannot demonstrate uninterrupted deselection.
No further switch changes are requested. Step 2C boot identification was verified by the owner.

Step 2A audited v0.1.1 at 8f122b34547627b6a57d573550ed9bf6602f870f.
It assumes a single module and no other devices driving the expansion pins.

## Evidence and applicability

- [Basic K001-V27](https://docs.m5stack.com/en/core/Basic_v2.7), [Core v2.7 circuit](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/654/K001_V2.7_SCH.pdf), sheets 1–3. ESP32-D0WDQ6-V3, 16 MB flash, enabled 110 mAh base. Use the circuit for PSRAM, LCD and audio. Sheet 2 marks U5 IP5306_I2C.
- [M146](https://docs.m5stack.com/en/module/Module_CC1101), [product](https://shop.m5stack.com/products/m5stack-cc1101-module-855-925mhz), [Main V0.1 drawing dated 2024-12-30](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1188/SCH_Module_CC1101_SCH_Main_V0.1_20241230_2025_07_04_19_47_33.pdf), J1, U2, SW1, SW2, R1. U2 is E07-900M10S. Local 5 V to 3.3 V regulation, common ground, 3.3 V logic. Read the switch symbol and connector numbers together. The [Arduino example](https://docs.m5stack.com/en/arduino/projects/module/module_cc1101) uses RadioLib on CoreS3 with CS/GDO0/GDO2 = 5/7/10 and automatic SPI mapping. Its GPIOs and active radio examples do not apply to this Basic.
- [ESP32 datasheet](https://documentation.espressif.com/esp32_datasheet_en.pdf), pin descriptions, §3 straps and IO_MUX notes. [TI CC1101](https://www.ti.com/product/CC1101), [SWRS061I](https://www.ti.com/lit/ds/symlink/cc1101.pdf) §§10–11, 19.1.2, 22, 29.3 and revision history, [errata](https://www.ti.com/lit/er/swrz020e/swrz020e.pdf).
- These are the specified products. Physical PCB revisions, actual switch positions, pull strength and waveforms have not been observed. Check labels and continuity before relying on the drawing.

## ESP32 allocation (v0.1.1 baseline, updated roles above and below)

Numbers in parentheses are M-Bus contacts, not GPIO numbers. Evidence from
[src/display.rs](../src/display.rs) DisplayPins and run, [battery.rs](../src/battery.rs)
BusPins and monitor, [main.rs](../src/main.rs), [wifi.rs](../src/wifi.rs) and
[Cargo.toml](../Cargo.toml). Active means explicitly used by this application.
Reset defaults, ROM and physical loads still matter on unused pins.

| GPIO | Connection | v0.1.1 and constraints |
|---|---|---|
| 0 (24) | USB auto-download, 12 kΩ up | Boot strap, normal high. Reserve for programming. |
| 1 (14), 3 (13) | UART0 TX/RX to CH9102F | UART logging TX, RX reserved for loader. RTS/DTR affect EN and GPIO0. |
| 2 (19) | Expansion | Unused, boot strap down, keep low or floating for download. |
| 4 | TF/microSD CS | Actively held high, R14 pull-up. No card driver. |
| 5 (20) | Expansion, alternate GDO | Unused, pulled high at reset, SDIO slave timing strap. |
| 6–11 | Flash and shared internal memory signals | Reserved for memory, including SD-labelled nets. |
| 12 (21) | MTDI, optional audio bus | Unused, strap down. Pulling high risks 1.8 V flash supply selection. |
| 13 (22) | MTCK, optional audio WS | Unused, reserve for GDO0. No JTAG probe or audio bus. |
| 14 | LCD CS | Active low, starts high, MTMS. |
| 15 (23) | MTDO, optional audio data | Unused, strap up, candidate CSN. No JTAG. |
| 16 (15), 17 (16) | PSRAM select and clock | Reserve despite UART2 labels and internal-only heap. |
| 18 (11) | SPI3 SCK to LCD, SD and module via EXT_SCK | Active, R4 22 Ω to expansion, separate SD series resistor. |
| 19 (9) | SPI3 MISO, SD DO and radio SO/GDO1 | Active input, LCD MISO marked NC. |
| 21 (17), 22 (18) | I2C0 SDA/SCL, IP5306, Grove A and IMU footprint | Active with board pull-ups. IMU population depends on variant. |
| 23 (7) | SPI3 MOSI, SD DI, radio SI and LCD serial data | Active writes. LCD reads could drive this line. |
| 25 (8) | DAC1 speaker input | Unconfigured in v0.1.1 and 2C. Step 2D drives low. |
| 26 (10) | DAC2 expansion | Spare bidirectional if base wiring permits. |
| 27 | LCD D/C | Active output. |
| 32, 33 | LCD backlight and reset | Active high light, active low reset. |
| 34 (26), 36 (4) | Expansion inputs | Unused, check base accessories. |
| 35 (2) | Expansion ADC input | Unused, candidate GDO2. |
| 37, 38, 39 | C, B, A respectively | Active low inputs with external pull-ups. |

GPIO34–39 are input-only without internal pulls. GPIO20, 24 and 28–31 are absent.
M-Bus 1/3/5 are ground, 6 EN, 12 3V3, 25/27/29 HPWR, 28 5 V and 30 battery.
The side power/reset key is not an application GPIO. Check the base for additional
loads on exposed pins before calling them spare. Wi-Fi uses the integrated radio.
Use digital GPIO interrupts independently of ADC2, whose analogue use conflicts with Wi-Fi.

## Installed switch schedule

Identify the four-way SW1 and six-way SW2 on the component side. Find each bank's
own printed 1 and ON legend. Move toward its ON mark to close, away to open.
Do not mirror the bottom-view connector illustration or infer direction from
the antenna. The pairs below are package contacts, not header numbers.
Never join two GPIOs on one common or tie the two radio outputs together.

| Bank | Number | GPIO | Signal | Position | Reason |
|---|---|---|---|---|---|
| SW1 | 1 | 25 | CSN | OFF | Speaker |
| SW1 | 2 | 15 | CSN | ON | 2–7, output with default high strap |
| SW1 | 3 | 12 | CSN | OFF | Flash voltage strap |
| SW1 | 4 | 0 | CSN | OFF | Download strap and auto-reset |
| SW2 | 1 | 35 | GDO2 | ON | 1–12, interrupt input |
| SW2 | 2 | 13 | GDO2 | OFF | Keep separate from GDO0 |
| SW2 | 3 | 5 | GDO2 | OFF | Timing strap |
| SW2 | 4 | 35 | GDO0 | OFF | Input-only host cannot supply future serial TX data |
| SW2 | 5 | 13 | GDO0 | ON | 5–8, bidirectional option |
| SW2 | 6 | 5 | GDO0 | OFF | Timing strap |

- GPIO15 supports output and interrupts but use only as active-low select.
  Its reset pull-up agrees with UART boot printing and default SDIO slave timing.
  **R1 (10 kΩ) is on GPIO0 beyond SW1-4**, not the common CSN node.
  With all switches open CSN can float. With SW1-2 closed only the weak
  MTDO bias is evident. Firmware cannot guarantee deselection during reset.
  For later electrical qualification, check for an actual pull-up to regulated 3.3 V and scope cold start, warm reset,
  USB handover and download before accepting the design. If bias is inadequate,
  stop for separate approval of a dedicated CSN pull-up (e.g. 10 kΩ) and strap check.
  Never close SW1-4 as a way to borrow R1.
- GPIO35 accepts edges from GDO2 (default CHIP_RDYn), including future packet interrupts.
  No internal bias. Use a suitable external weak bias if disconnected or tri-stated
  and interrupts are needed. Mask interrupts until configured. GPIO13 supports
  edges and either direction, no strap. Keep high impedance with pulls disabled
  because GDO0 starts as oscillator/192. Avoid JTAG clock drive. Only drive after
  configuring the radio for serial data input and release before reset.
  Both support future FIFO events. Serial TX specifically needs GDO0 as input
  to the radio. Keep GPIO5 isolated from reset-time outputs. No switch change
  anticipated for RX or TX with these roles.

## Step 2C · identification only (v0.2.0)

GPIO18 is SCK, GPIO23 is MOSI and GPIO19 is MISO. The display task owns SPI3. It holds LCD14, SD4 and CSN15 high before bus
activity. GDO0/2 are inputs. One synchronous probe borrows the bus before
the LCD driver takes it permanently. No concurrent access, recurring radio
work, heap allocation for the driver or SPI lock across tasks. Only copying
the small status snapshot uses a critical section. A later runtime radio
driver would require new arbitration. Leave the microSD slot empty for now.

- TI §19.1.2: SCLK high, SI low, CSN low pulse (5 µs), high for at least
  45 µs. Return SCLK low while deselected and route SPI3 mode 0, MSB first.
  Flush, select 1 MHz, assert CSN and wait for SO low. Issue SRES (0x30),
  wait again for SO low, then deselect. Every selected operation checks SO
  before clocks. Each readiness wait has a 10 ms deadline, eight at most,
  no retries. Transfers clock one or two bytes under the local SPI master.
  The blocking HAL assumes a functioning ESP32 controller. No external slave
  clock or acknowledgement is required to finish shifting.
- GPIO19 has a weak pull-up. A low sample with selects high at entry or after
  a successful transaction suggests contention. Stop probing immediately.
  This is a heuristic, not proof of isolation. A disconnected SO can time out
  exactly like a slow device. No physical fault can be diagnosed from ID alone.
- Read status bytes with read and burst bits, discard the first response byte.
  Compare two PARTNUM/VERSION pairs (0xF0/0xF1). Accept 00/14 hex only.
  Historical 04 and other plausible revisions are unverified pending evidence.
  For supported hardware only, write IOCFG0 = 0x2F to stop the reset clock
  and leave IOCFG1 at its high-impedance default. Read MARCSTATE (0xF5),
  mask to five bits and require IDLE (1). No other mode strobes or RF setup.
- Flush before CS release, deselect and restore 10 MHz mode 0 on exit.
  Radio errors leave the write-only LCD path available. If the controller
  itself fails setup or restoration, skip display use rather than driving an
  unknown bus. UART and HTTP remain the diagnostic paths in that case.
- The UART logs one result. The dashboard shows the boot status. The hardware
  header shows model, result and available P/V/S bytes in hexadecimal.
  Neither page nor HTTP rechecks hardware. IDLE is the last verified state.

### Release acceptance · 30 December 2026

On the owner's Basic Core v2.7 the M146 returned PARTNUM 0x00, VERSION 0x14
and MARCSTATE 0x01 (IDLE), with no initialisation error. Boot handoff to the LCD
succeeded. Subsequent page changes and wake rendered correctly. This verifies
sequential sharing at startup. No deliberate receive or transmit mode was
entered. The cached IDLE report is a boot observation, not continuous RF sensing.
Reset-time CSN behaviour remains electrically unmeasured. See the
[physical results and deferred work](../DEVELOPMENT-BASELINE.md).

### Cached HTTP fields

GET /status retains rf_module_status. Before the probe it is not_initialised,
then idle or the error code. GET /diagnostics adds nullable decimal numbers
rf_partnum, rf_version and rf_marcstate (expected 0, 20 and 1) and nullable
rf_init_error. Missing or inconsistent data stays null. The error is null
on success. Health and system readiness remain independent of this result.

| Error | Interpretation |
|---|---|
| ready_timeout | SO remained high to deadline, including possible absent module |
| no_response | Both pairs all zeros or all ones |
| inconsistent_id | Repeated IDs differ |
| invalid_id | Unexpected part or invalid version byte |
| unverified | Unrecognised silicon revision, preserve ID for review |
| unexpected_state | State other than IDLE |
| bus_contention | SO low when deselected. Stop testing and inspect wiring and SD slot. |
| spi_error | Controller setup, configuration or transfer error |
| restore_failed | Final flush or LCD configuration failed |

### Supervised physical acceptance after manual flash

1. Leave the approved switches as installed, antenna attached and card slot empty.
   Check serial port, use the README flash command and watch for v0.2.0,
   one CC1101 report and successful display startup. Stop on contention or resets.
2. Confirm dashboard idle and hardware page CC1101 idle P00 V14 S01.
   Check model, version, processor, flash, network, battery and advancing uptime.
   Toggle A, repeatedly cycle B, verify C remains reserved. Look for corruption,
   stalls and extra probe messages during redraw.
3. Verify Wi-Fi and reconnect. GET /health, /status and /diagnostics.
   Check the values above, backlight, heap, uptime, RSSI and battery updates
   over several sampling periods. Repeat requests during page changes.
4. Repeat on warm reset and cold power-up (isolate battery and USB for full
   power removal). Expect one probe per boot and no uncommanded reboots.
   Record UART and API results. Stop on contention or unstable identity.
   Keep the CC1101 idle throughout. No packet, receive or transmit test.
   This checks behaviour, not reset waveforms or RF emissions.

## Speaker input · Step 2D

Sheet 3 shows GPIO25 through R303 (10 kΩ) and C40 (100 nF) to NS4150 U10 INP, with R304
marked DNP. CTRL has R34 to AMP_PWR and no dedicated MCU enable on the
drawing. With SW1-1 physically OFF and CSN routed via SW1-2 to GPIO15,
GPIO25 is isolated from CSN. Leave SW1-1 OFF and keep M-Bus pin 8 free
of external drivers. No other application peripheral uses this pad.

**Observed on Step 2C.** The tick tracks the one-second uptime refresh. Button A
turns off the backlight and suspends rendering together, so this observation
cannot distinguish SPI activity from backlight effects. The application previously
left GPIO25 unconfigured. Its actual impedance and the electrical cause are unknown.

**Step 2D hypothesis.** A low-impedance source may reduce pickup at the speaker
input. Immediately after HAL setup and pin distribution, main owns GPIO25 as
a push-pull output held low. Locked esp-hal 1.3.0 Output::new sets the latch
before enabling output. No periodic writes, DAC, PWM, audio task, CTRL changes
or rail changes. C40 blocks steady DC. The amplifier remains powered and a
reset or initial charging transient may still be audible. Firmware cannot set
the pad before application startup. Future audio should take over this one
binding and manage the DAC transition explicitly.

**Owner-verified Step 2D result.** The repetitive tick disappeared with GPIO25
held low. The tested firmware still refreshed the illuminated display. This
supports the quiet-input mitigation. The electrical cause remains uncertain.
The owner also verified CC1101 P00 V14 S01, Wi-Fi, HTTP and battery operation.
Step 2E physical testing confirmed 30-second expiry, false backlight diagnostics
and P00 V14 S01. The owner reported one accepted startup tick after flashing
and no repetitive ticking. Step 2E.1 retains GPIO25 low.
See the [display correction checklist](../README.md#step-2e1-physical-checks).

The owner accepted the v0.2.0 display and speaker results. Recurring ticking
was eliminated. Residual amplifier hiss was audible but acceptable. No
electrical root cause was established.
