# Heating Transmitter benchmarks

The same Basic Core v2.7 carried the CC1101 in both tests. “No RF” refers to
the sub-GHz module. Wi-Fi was active. See the [roadmap](README.md#roadmap)
and [release measurements](DEVELOPMENT-BASELINE.md).

## v0.1.1 — No RF

Owner-reported physical tests on an M5Stack Basic Core v2.7, ESP32, 16 MB flash,
110 mAh internal battery enabled. The M5Stack CC1101 was fitted but never
initialised. No CC1101 reception or transmission. Wi-Fi and the HTTP status
and diagnostics API were operational. The display was normally off. An external
USB-C mains adapter supplied power except during discharge.

## Battery endurance · 29 December 2026

Starting at 100%, confirmed runtime was **2,830 seconds (47m 10s)** with HTTP polling about
every 30 seconds. No unexpected restart was observed during discharge.

| GMT | Observation |
|---|---|
| 18:45:47 | Last available gauge reading, 25% |
| 18:46:17 | Last successful HTTP response. Battery percentage and running-on-battery flag were null, status was unknown. |
| 18:46:47 | First connection timeout |

Telemetry became unavailable before connectivity was lost. Restoring USB-C
after exhaustion brought the device back up with automatic Wi-Fi and HTTP recovery.

The original log was unavailable for inclusion. The reported log has a roughly
17-minute gap. Polling adds load and the coarse gauge steps cannot establish
remaining usable capacity precisely. The timeout does not establish shutdown
time. Use the confirmed runtime as a conservative benchmark.

## Overnight stability · 30 December 2026, approximately 14:15 GMT

| Checkpoint | Observation |
|---|---|
| Firmware and uptime | 0.1.1, 69,928 seconds (19h 25m 28s) |
| System and CC1101 | Ready, RF module not initialised |
| Wi-Fi | Connected, −69 dBm, 0 reconnections |
| Battery | 100%, fully charged, running on battery false |
| Backlight | Off |
| Total heap | 73,728 bytes |
| Current and previous steady-state usage | 47,744 bytes each |
| Available heap | 25,984 bytes |
| Peak usage | 54,696 bytes |

No persistent heap growth or unexpected restart was observed over this run.
These checkpoints cannot rule out memory leaks.

## Mains power and release comparisons

A Shelly Plus Plug measured the complete unit including its USB-C adapter.
The overnight range is a visual estimate from the Home Assistant history graph.
Low-load accuracy and intermittent zero readings introduce uncertainty.
The representative 0.65 W estimate projects to 5.69 kWh/year at constant load
and leaves an estimated 0.95 W below the 1.6 W operational design target.
No cumulative energy average was calculated.

| Configuration | Mains power | Battery endurance |
|---|---|---|
| v0.1.1 — No RF | Approximately 0.6–0.7 W | 47m 10s |
| v0.2.0 — RF Initialised, Idle | Deferred | 48m 11s |
| RF receive only | Pending | Pending |
| RF receive and transmit | Pending | Pending |
| Fully operational | Pending | Pending |
| Fully operational — optimised | Pending | Pending |

## v0.2.0 — RF Initialised, Idle · 30 December 2026

The owner tested the accepted Step 2E.1 build with the 30-second display timeout
enabled. The CC1101 was identified at boot and left idle. HTTP polling was
approximately every 30 seconds. All successful status samples reported firmware
0.2.0, system ready, connected Wi-Fi and the cached idle result.

Both local logs were reviewed for the values below. The source files remain
outside Git. Times in the tables are device uptime in seconds, not wall-clock
differences between HTTP requests.

### Discharge

The discharge log (heating-transmitter-v0.2.0-battery-test.log) has 97 successful
responses. The initial USB reading showed full charge at uptime 185 s. Removing
USB caused a reboot. Uptime then increased throughout the 96 battery-run
responses with no further restart observed.

| First observed indication | Uptime (s) |
|---|---:|
| 100% — first battery sample | 27 |
| 75% | 479 |
| 50% | 1,052 |
| 25% | 2,289 |
| Unknown — final successful response | 2,891 |

The final response at 16:55:50 had an unknown level and source. The first HTTP
timeout was at 16:56:20. Confirmed endurance was **2,891 s (48m 11s)**.
The last response establishes a lower bound. Loss of HTTP does not give the
exact shutdown time.

### Recharge

The recharge log (heating-transmitter-v0.2.0-battery-recharge.log) contains
93 successful samples. The system remained operational throughout the reported
charge and uptime advanced without unexpected resets.

| First observed indication | Uptime (s) |
|---|---:|
| 25% — first sample | 30 |
| 50% | 91 |
| 75% | 965 |
| 100%, still charging | 2,201 |
| Fully charged | 2,804 |

Charge completion took approximately **46m 44s from boot**. The validated full
indication came **603 s (10m 03s)** after the gauge first showed 100%.

### Comparison and limits

| Firmware | Date | Module | Confirmed uptime | Application bytes | Host tests |
|---|---|---|---:|---:|---:|
| v0.1.1 | 29 December 2026 | Fitted, uninitialised | 2,830 s | 590,816 | 23 |
| v0.2.0 | 30 December 2026 | Initialised, idle | 2,891 s | 598,256 | 50 |

The observed difference was **+61 seconds (+2.16%)** relative to v0.1.1.
Treat the results as broadly equivalent. The PMIC reports coarse indicator
bands. Polling adds unquantified load, the display policies differed and the
older log has a gap. The comparison cannot establish improved efficiency or
isolate radio consumption. Neither test measures active sub-GHz operation.

Overnight stability on v0.2.0, final steady-state mains draw and outstanding
restart and reconnection checks remain deferred. The earlier mains estimate
belongs to v0.1.1 alone. Reset-time electrical behaviour, including CSN bias,
has not been instrumentally verified.
