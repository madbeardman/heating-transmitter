# Heating Transmitter development baseline

See [v0.1.1 — No RF](BENCHMARKS.md) for physical results, limitations and planned work. The historical v0.1.0 sections below describe the original configuration.

## v0.1.0 development baseline

Phase 5A software foundation completed on 18 December 2026. Hardware under
test was the M5Stack Basic Core v2.7 with ESP32.

## Completed milestones

| Step | Milestone |
|---|---|
| 5A.8 | Standalone Rust and esp-hal firmware with UART startup diagnostics |
| 5A.9 | Initial firmware deployment and recovery preparation, including a backup of the original 16 MB factory firmware |
| 5A.10 | Integrated 320 × 240 LCD, backlight and uptime |
| 5A.11 | Three debounced buttons and a hardware information page |
| 5A.12 | 2.4 GHz Wi-Fi, DHCP and automatic reconnection, with IPv4 and RSSI on the hardware information page |
| 5A.13 | Read-only local HTTP health, status and diagnostics, allocator statistics and IPv4 ICMP echo replies |

## Physical verification on 18 December 2026

- Successfully deployed firmware to the ESP32. Verified the integrated LCD,
  backlight and physical buttons.
- Verified Wi-Fi association, DHCP and automatic reconnection without manual
  intervention. After the device was unblocked in UniFi, HTTP recovered in
  approximately 15 seconds and the reconnection counter incremented from 0 to 1.
- Verified all three HTTP endpoints and the 404, 405 and 431 responses.
  Diagnostics reported the backlight state correctly.
- Repeated HTTP requests showed no persistent growth in allocator usage during
  the test. Heap usage was unchanged after reconnection.
- ICMP echo testing sent four packets and received four replies, with 0% loss.
  Round-trip times were 9.375 ms minimum, 119.214 ms average and 334.134 ms
  maximum. These figures describe that four-packet sample.

## Build and memory baseline

| Metric | Recorded value |
|---|---:|
| Firmware version | 0.1.0 |
| Application image | 573,488 bytes |
| Static data RAM, including reserved heap | 106,872 bytes |
| Instruction RAM, including vectors | 57,124 bytes |
| Allocator heap reservation | 73,728 bytes |
| Current allocator heap used | 47,792 bytes |
| Current allocator heap free | 25,936 bytes |
| Highest observed allocator peak | 56,292 bytes |
| Automated host tests passing | 16 |

Image size is the application payload reported by espflash. Static data and
instruction RAM figures come from the release ELF. Runtime figures describe
esp-alloc's managed heap. They do not account for total ESP32 RAM or stack
usage, and the peak is the allocator's estimate.

## Planned extended stability test

**19–20 December 2026.** Leave the board running the deployed v0.1.0 firmware
on its normal local Wi-Fi over the weekend. At the start, record local time,
uptime, the reconnection counter and the current and peak heap figures. From a
local host, sample `/health`, `/status` and `/diagnostics` every five minutes.
Record timestamps, HTTP results and latency, uptime, current heap use, peak
heap use and reconnection count. Retain failed samples so outages and their
recovery can be timed. Use the DHCP address reported by the board if it changes.

At the end, check for unexpected reboots, unrecovered outages and sustained
growth in current heap use under comparable request load. Check that the LCD
and buttons still respond. Review any faults alongside local network events.
Record the actual start and end times, gaps and observations in a separate test
result. The extended run is planned and has no recorded outcome yet.

## Outstanding limits

- The HTTP API is read-only, unauthenticated and unencrypted. It is intended
  for trusted local networks.
- Wi-Fi credentials are embedded in configured build artifacts. Keep local
  credentials, configured artifacts, generated configuration and factory
  backups outside Git and protect access to them.
- No CC1101 integration, RF transmission or heating control has been verified.
  The software foundation includes no implementation of those functions.

## v0.1.1 battery monitoring review

The original v0.1.0 figures above remain the comparison point. The owner
reported nearly eleven days of combined stability testing, with the battery
isolation switch subsequently found at 0. The pack has since been enabled.
The earlier run establishes mains stability under that configuration.
Battery-backed operation requires the handover test below.

| Metric | v0.1.0 | v0.1.1 | Change |
| --- | ---: | ---: | ---: |
| ESP32 application bytes | 573,488 | 590,816 | +17,328 (+3.02%) |
| Static data RAM including reserved heap, bytes | 106,872 | 107,568 | +696 |
| Instruction RAM including vectors, bytes | 57,124 | 57,180 | +56 |
| Heap reservation, bytes | 73,728 | 73,728 | 0 |
| Automated host tests | 16 | 23 | +7 |

The merged 16 MiB image includes padding. The application occupies 3.61% of
the 16,384,000-byte application partition. Static data counts .data,
.data.wifi, .bss and .noinit. Instruction RAM sums .rwtext, .rwtext.wifi
and .vectors. Use the release ELF and xtensa-esp32-elf-size -A to repeat
the comparison. The baseline v0.1.0 ELF and espflash output agreed with the
recorded figures before the change. The new monitor allocates its task
statically. Measure live heap, task stack headroom and wall power on the
board after review. The v0.1.0 runtime heap readings apply only to that build.

Validation used the existing ESP Rust toolchain, locked release build, Cargo
format check, release Clippy with warnings denied, all four host test binaries,
git diff --check and espflash save-image offline. The HTTP host binary includes
the pure battery module, including simulated read failures at all five steps.
The release image contains local credentials. Keep both ELF and image private.

## Physical acceptance procedure for repeat testing

1. With the board shut down, check that the internal battery isolation switch
   is enabled. Leave all CC1101 switches off. Connect USB-C, boot and check
   the v0.1.1 startup line. Allow the charger to settle before interpreting full.
2. Check the existing dashboard, uptime, button A light toggle, B page change
   and C reserved behaviour. Confirm the RF field stays uninitialised.
3. Press B for hardware information. After at least five seconds check all
   battery labels, version, model, clock, IP and signal. Check for overlap,
   stale digits, flicker and redraws with an unchanged charge band.
4. From a second machine on the LAN, use the README curl checks against the
   DHCP address. Record /health, /status and /diagnostics, including uptime,
   reconnections, heap and backlight. Check that the charge fields agree with
   the screen. A full pack on USB should report fully_charged and false after
   settling. Record repeated unknowns or contradictory readings for review.
5. Switch off the backlight with A. Confirm the diagnostics flag is false.
   Poll /status with timestamps from the LAN every five seconds throughout.
6. Disconnect USB-C while the transmitter runs with the pack enabled. The
   serial port will disappear. Keep observing over Wi-Fi. Verify that HTTP
   and ping remain available and uptime advances by roughly the elapsed time.
   Within one or two samples check discharging and true for a supported
   non-empty gauge. Record any unknown, reboot or gap. Turn the backlight on
   briefly to compare the hardware page, then switch it off again.
7. Reconnect USB-C without resetting or reopening the serial port. Verify
   continuous uptime and HTTP service. Expect false with charging or fully
   charged after settling. Repeat the mains/battery transition with a partly
   discharged battery, check for recovery, and confirm that Wi-Fi reconnects
   automatically after a separate access-point outage.
8. For the endurance run log elapsed time, level steps, status, source and
   request gaps. Treat unknown near depletion conservatively. Reconnect before
   an intentional deep discharge. Watch the coarse levels rise and compare
   the full indication against the board’s own indicators.
9. With the pack charged and stable, compare mains power to the reported
   0.6–0.8 W using the same meter, USB supply, access point, request rate and
   backlight-off state. Separate charging power from idle consumption. Record
   elapsed energy and average watts along with the isolation switch position.
   The historical switch-off result is a reference with a different battery load.

If a bus-fault test is available, use a controlled test fixture to simulate
a missing PMIC response. Check that the next sample becomes unknown, the UI,
buttons and network stay responsive, and readings return on a successful poll.
A powered device without a pack can still indicate charge activity. Verify
this limitation separately after a safe shutdown if the pack is disconnected.
