# Heating Transmitter v0.1.0 development baseline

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
