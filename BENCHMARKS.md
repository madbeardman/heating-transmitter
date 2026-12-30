# v0.1.1 — No RF

Owner-reported physical tests on an M5Stack Basic Core v2.7, ESP32, 16 MB flash,
110 mAh internal battery enabled. The M5Stack CC1101 was fitted but never
initialised. No CC1101 reception or transmission. Wi-Fi and the HTTP status
and diagnostics API were operational. The display was normally off. An external
USB-C mains adapter supplied power except during discharge.

## Battery endurance · 29 December 2026

Starting at 100%, confirmed runtime was **47m 10s** with HTTP polling about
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
| RF initialised — idle | Pending | Pending |
| RF receive only | Pending | Pending |
| RF receive and transmit | Pending | Pending |
| Fully operational | Pending | Pending |
| Fully operational — optimised | Pending | Pending |

## Observed limitations

Disconnecting USB-C causes a reboot on transfer to battery. Reconnecting while
on battery has worked without rebooting. Power changes can turn the backlight
on. The speaker ticks in sync with the uptime refresh and stops when the
display is off. The electrical cause is unconfirmed. CC1101 communication and
RF operation remain unimplemented, so endurance with active RF is unknown.

## Planned v0.2.0 scope

- Verify GPIO assignments and DIP switches against authoritative hardware documentation and existing firmware.
- Establish CC1101 SPI communication and read and validate identification registers.
- Investigate and resolve the speaker tick.
- Enforce a 30-second automatic display timeout covering manual activation and power changes.
- Preserve existing behaviour and repeat functional, mains power and battery endurance tests.

## Later roadmap

- Receive and decode RF, investigate receiver reachability and a non-actuating ping, and survey signal strength and placement.
- Introduce controlled transmission and test receiver acceptance and communication-loss fail-safe behaviour.
- Add authenticated local OTA updates with rollback and integrate Heating Core.
- Run extended reliability tests. Defer power optimisation until all required functionality is implemented and reliable. Preserve functionality and reliability during optimisation.
