# Salus iT500 · receive architecture

**Step 4A, investigation only.** Try **C alone** using fixed packets, exact
16-bit sync **9A D3**, 16 following bytes and two local status bytes. Its short
body, inner sum, outer CRC and three identical copies give a stronger first
test than a signal-strength peak. A simultaneous RTL-SDR decode is the reference.
This is a design for owner review. No reception on the M146 has been demonstrated.

**Boundary:** observe ordinary thermostat traffic only. No intentional radiation,
RF test source, replay, packet injection, pairing, gateway isolation, setpoint
change, heating operation or receiver intervention. No LCD page, HTTP control,
OTA, power work or firmware change. Step 4B needs approval. The first changed
physical RF build would be **v0.4.0**. Existing v0.3.x OTA work is parked.

## Evidence

[Release](../DEVELOPMENT-BASELINE.md): tag v0.2.0 and HEAD both 3704714c503609eee230d3d37b01de7978279b34.
All 50 host tests passed again. Basic Core v2.7, M146 with antenna fitted.
Owner observed PARTNUM 00, VERSION 14, MARCSTATE 01 (IDLE), hex. That tests
boot SPI only. Live sensitivity, reference error and RX compatibility are open.

The [original summary](../../ihd-heating/rf-investigation/PASSIVE-RF-INVESTIGATION-SUMMARY.md) and linked
evidence are in the sibling repository. Investigative step labels below refer
to that archive. Report measurements and **new read-only checks** are distinguished
from proposed settings. No historical capture or result was changed.

| Evidence | What it supports |
|---|---|
| [Initial](../../ihd-heating/rf-investigation/REPORT.md), [4B.2](../../ihd-heating/rf-investigation/REPORT-STEP-4B2.md), [4B.4/4C](../../ihd-heating/rf-investigation/REPORT-STEP-4B4-4C.md) | Nominal 1 MS/s CU8 at 868.300 MHz. Severe auto-gain clipping. Fixed 14.4 dB reference recovered clean tone plateaus, clocks and repeating groups. |
| [4D.4](../../ihd-heating/rf-investigation/REPORT-STEP-4D4.md) | At equal 7.7 dB gain B–E were ~14 dB stronger near the thermostat than at the receiver, ~25.5 dB stronger than near the gateway. Sequential, one group per position. Strong vicinity evidence, no proof of one radio. |
| [4E](../../ihd-heating/rf-investigation/REPORT-STEP-4E.md), [fixed checks](../../ihd-heating/rf-investigation/validate_frames.py) | Each B–E check passed 21/21 including nine proximity holdout copies. Fixed-length fits may admit equivalent seeds or coverage. |
| [4F.2](../../ihd-heating/rf-investigation/REPORT-STEP-4F2.md), [4F.4](../../ihd-heating/rf-investigation/REPORT-STEP-4F4.md) | Scheduled 18→19 °C change and natural demand-like reversal at unchanged 19 °C distinguish two fields. |
| [4G.1](../../ihd-heating/rf-investigation/REPORT-STEP-4G1.md), [4G.3](../../ihd-heating/rf-investigation/REPORT-STEP-4G3.md), [4G.5](../../ihd-heating/rf-investigation/REPORT-STEP-4G5.md) | With the gateway unpowered, second A detections fell from 307 to zero. B–E continued in both isolation runs. BC61/E16B and other nearby signals rule out attribution by energy alone. The 9B61 lead is not a confirmed reply. |
| [4H.2](../../ihd-heating/rf-investigation/REPORT-STEP-4H2.md), [4H.4](../../ihd-heating/rf-investigation/REPORT-STEP-4H4.md), [field dictionary](../../ihd-heating/rf-investigation/generated/step-4h4/protocol_field_dictionary.md) | During historical gateway-off start and natural stop, checked groups changed state at 20 °C. Heating worked independently of the gateway. No verified change at pump stop or the last reported adjustment. |

Strong installation-specific evidence for thermostat-side emissions. Unknown:
which packets or repeats the iT500RX uses, unique sender or recipient IDs,
pairing, acknowledgements and loss behaviour. Reception here establishes
over-the-air compatibility for observed frames only.

### Four two-tone families

4C fixed-gain medians for midpoint, deviation and recorded 99% width, plus
4B.2 envelope duration. NRZ-like two-tone FSK fits the fixed-gain traces.
Whole-stream Manchester fails. Gaussian shaping is unproven. Frequencies
are SDR-relative. A second fixed run measured ~868.247 MHz. D has the
least confident individual timing fit. One bit per cell, upper tone = 1,
earliest bit first and MSB first within octets in the archive.

| Family | Centre MHz | ±kHz | Width kHz | µs/cell · kBd | Duration ms | Recovered cells |
|---|---:|---:|---:|---|---|---|
| B | 868.24653 | 63.47 | 193 | 20.833 · 48.00 | 9.344–9.376 | 448–449 |
| C | 868.24651 | 31.72 | 117 | 41.494 · 24.10 | 7.360–7.392 | 176–177 |
| D | 868.24651 | 31.67 | 162 | ~13.02 · 76.8 | 1.376–1.408 | 104–105 |
| E | 868.24651 | 63.47 | 141 | ~416.94 · 2.398 | 57.280–57.312 | 137 |

### New offline check: a practical 16-bit boundary

I checked the [4C streams](../../ihd-heating/rf-investigation/generated/step-4c/bitstreams.json),
[4E catalogue](../../ihd-heating/rf-investigation/generated/step-4e/canonical_frames.csv) and subsequent
decoded_frames.csv and demodulation/bitstreams.json outputs. B–E rows:
4C 48, 4D.4 36, 4F.2/4F.4 48 each, 4G.3 powered/unpowered 12 each,
4G.5 12, 4H.2 24 and 4H.4 25. These are selected bursts, not a detection rate.

The [anchor](../../ihd-heating/rf-investigation/frame_catalogue.py) is the second of the first two equal
cells after alternation. B/C/D begin their anchored body with 14 bits.
Include the preceding two observed cells (10) to obtain 16 bits before data.
E already has 16. This **effective sync** was the first exact match in each
raw stream, always preceded by at least 24 alternating cells (AA AA AA).
This alignment is strongly supported. The original air-interface labels for
preamble versus sync are provisional. Do not use padded body hex as FIFO bytes.

| Family | Alternating cells before effective sync | Sync (hex) | Checked cells from original anchor | FIFO data + check (bytes) | Pass / distinct payloads |
|---|---|---|---:|---|---|
| B | 31–32 | 9A D3 | 414 | 49 + 1 XOR | 66/66 · 63 |
| C | 31–32 | 9A D3 | 142 | 14 + 2 CRC | 66/66 · 20 |
| D | 31–32 | 9A D3 | 70 | 5 + 2 CRC | 66/66 · 2 |
| E | 24 | 2D D4 | 112 | 11 + 1 sum | 67/67 · 21 |

The remaining zero or one edge cell is excluded. Independent recomputation
passed all 265 checks. XOR all B payload bytes. E uses the sum of its payload
modulo 256. C/D use CRC-16 poly 8005 hex, init FFFF, MSB first, no reflection,
no final XOR or extra zero bits, high check byte first. Compare over payload
only. C[13] also equals sum(C[0:13]) mod 256 in 66/66. Never assume leading
31, 11, FF or A7 hex is a CC1101 length byte. Repeats are correlated and
integrity does not authenticate a source.

### Corroboration and timing

Zero-based payload bytes, excluding sync and check. All 66 paired E[1:11]
match C bytes 1–6, 8, 10–12. B[12:14] reverses C/E[4:6], the measured field.
Family C uses unsigned little-endian hundredths of °C at C[4:6].
Target is strongly supported at B[18:20] and
C[9:11] big-endian, E[8:10] little-endian. B[36] mask 01 and C/E[3] mask 20
set for ON-like observations and clear for OFF-like ones. D[4] changes
0B ↔ 0D, semantics unresolved. B[1:4] = 56 34 12, C/E[1:3] = 78 56 and
D[0:4] = FF 00 00 00 are stable, not proven addresses. Use as corroboration
only. Never convert an observation to a heating command.

All 22 complete groups show **B C D E ×3**. C, D and E bytes repeat unchanged
within each group. B[8] advances by one each round. One extra E at 4H.4's
boundary is excluded from timing. Sample-relative start intervals across
66 rounds, in ms (min / median / max):

| B→C | C→D | D→E | C→next C within group (44 gaps) |
|---|---|---|---|
| 404.832 / 441.856 / 448.992 | 453.056 / 499.680 / 533.792 | 498.464 / 498.720 / 545.344 | 1999.808 / 2000.000 / 2034.112 |

A group spans ~5.5 s. Periodic starts near 600 s apart (600.003168 s in
4B.4) can be supplemented by off-phase groups. This is neither a guaranteed
schedule nor a loss timeout. Absolute log times carry startup uncertainty.

### C reference for a future host test

An independent fixed-clock pass on the 66 stored fixed-gain C CU8 clips
under generated/step-*/…/samples used successive complex products, rotated
by the negative per-clip tone midpoint offset from candidates.csv. Sum the
imaginary component over 22 samples about each cell centre at 1 MS/s and
24,100 Bd. Search −100 to +120 samples about detector onset for 32 alternating
bits and 9A D3, choose the central matching phase and extract the next 128 bits.
**66/66** agreed byte-for-byte with the archive and passed both checks.
This used known windows, tone estimates and symbol rate. It tests framing,
not noise search, CC1101 acquisition or live RF.

[4H.2 activation](../../ihd-heating/rf-investigation/generated/step-4h2/activation/decoded_frames.csv)
C-0658676288.cu8, 658.676288 s by sample index, and
[4H.4 deactivation](../../ihd-heating/rf-investigation/generated/step-4h4/deactivation/decoded_frames.csv)
C-0334262432.cu8, 334.262432 s. These **historical receiver test vectors**
exclude sync and hardware status. First 14 bytes are data, last two the CRC.

    11 78 56 20 72 07 DC 6C 05 07 D0 07 32 D5 EB A5
    11 78 56 00 02 08 DC 6C 05 07 D0 07 32 46 E6 4C

The inner sums are D5 and 46. Both have target 07 D0. The earlier frame
has the associated 20 bit set, the later one clear. Use these to qualify
the parser. For a new capture compare against contemporaneous bytes, not a
historic temperature or a copy from a different slot.

## Receive profiles to qualify

[T1 · TI CC1101 datasheet SWRS061I](https://www.ti.com/lit/ds/symlink/cc1101.pdf) §§4, 10–15, 17, 19, 23, 26–27
[T2 · Silicon errata SWRZ020E](https://www.ti.com/lit/er/swrz020e/swrz020e.pdf)
[T3 · DN005, frequency offset](https://www.ti.com/lit/an/swra122d/swra122d.pdf),
[T4 · SmartRF Studio](https://www.ti.com/tool/SMARTRFTM-STUDIO),
[M5Stack module](https://docs.m5stack.com/en/module/Module_CC1101),
[board drawing](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1188/SCH_Module_CC1101_SCH_Main_V0.1_20241230_2025_07_04_19_47_33.pdf) and its linked [E07 manual](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1188/E07-M_UserManual_CN_v1.0.pdf).
Use the datasheet's SPI, modem, packet, FIFO, GDO and register sections with
the errata. The module manual gives 26 MHz and 10 ppm. Confirm the installed
part and actual offset. One 10 ppm error is ~8.68 kHz here. Two opposing
10 ppm errors could mean ±17.37 kHz relative, an example budget only.

Let X=26 MHz. With CHANNR and FSCTRL0 zero, centre = X·FREQ/2^16.
Round 868.2465 MHz to **21 64 E3** (868.246307 MHz, step ~397 Hz).
868.300 is the recorder's tuning. Using that directly puts C's lower
tone ~85 kHz below it. The measured midpoints are more useful.

- Symbol rate = X·(256+M)·2^E / 2^28, E low nibble MDMCFG4, M MDMCFG3.
- Deviation magnitude = X·(8+M)·2^E / 2^17, E bits 6:4 and M bits 2:0 of
  DEVIATN. TI §15.1 uses this as an RX expectation too.
- Bandwidth = X / (8·(4+M)·2^E), E bits 7:6 and M bits 5:4 of MDMCFG4.
  h = 2Δf/R. Width estimate ≈2Δf+R. All register bytes hex.

| Family | MDMCFG4/3 | Actual Bd | DEVIATN / kHz | h | Rough width kHz | RX BW kHz | SYNC1/0 | PKTLEN | With status |
|---|---|---:|---|---:|---:|---:|---|---|---:|
| B | 6A E4 | 48,004.15 | 52 / 63.477 | 2.64 | 175 | 270.833 | 9A D3 | 32 | 52 B |
| **C** | **99 E6** | **24,101.26** | **42 / 31.738** | 2.63 | 87.5 | **162.500** | **9A D3** | **10** | **18 B** |
| D | 7B 83 | 76,766.97 | 42 / 31.738 | 0.82 | 140 | 232.143 | 9A D3 | 07 | 9 B |
| E | 86 83 | 2,398.97 | 52 / 63.477 | 52.9 | 129 | 203.125 | 2D D4 | 0C | 14 B |

C: allow 117 + 2×17.37 ≈ 152 kHz before skirts. Start at 162.5 kHz.
Try 89 E6 (203.125 kHz) if offset or acquisition is poor. A9 E6 (135.417 kHz)
leaves just ±9.2 kHz around the measured width. Wider filters also admit
more neighbours. B, D and E use wider trials than their observed widths
for the same reason. Width alone cannot qualify a demodulator.

### Candidate C settings, subject to readback and bench approval

| Address · register | Initial value | Reason |
|---|---|---|
| 00 IOCFG2 / 01 IOCFG1 / 02 IOCFG0 | 06 / 2E / 04 | GDO2 rises on sync, falls on packet end/discard/overflow. SO remains high impedance with CSN high. GDO0 flags FIFO overflow. |
| 03 FIFOTHR | 07 | 32-byte RX threshold, no threshold IRQ needed for complete fixed frames. Preserve reviewed upper bits when changing threshold. |
| 04–05 SYNC1:0 | 9A D3 | 16/16 match, not a doubled word. |
| 06 PKTLEN | 10 | 16 received bytes **including** both observed CRC bytes. |
| 07 PKTCTRL1 | 04 | Append RSSI and LQI, no CRC autoflush, no address check, PQT=0 initially. |
| 08 PKTCTRL0 | 00 | Standard FIFO, fixed length, no whitening, chip CRC off. |
| 09 ADDR / 0A CHANNR | 00 / 00 | No hardware address filter. Zero channel means no channel-spacing term. |
| 0B FSCTRL1 / 0C FSCTRL0 | 06 / 00 | Candidate 152.344 kHz IF and zero offset. Verify IF for this BW. |
| 0D–0F FREQ2:0 | 21 64 E3 | Same measured midpoint across families. |
| 10–11 MDMCFG4/3 | 99 E6 | C filter and clock above. |
| 12 MDMCFG2 | 02 | Binary FSK, digital DC blocking enabled, Manchester off, 16/16 sync, no carrier gate. |
| 13–14 MDMCFG1/0 | 22 F8 | FEC off. Four-byte preamble field is not an RX length requirement. Channel spacing irrelevant on channel zero. |
| 15 DEVIATN | 42 | C's observed tone separation is ~63.4 kHz peak to peak. |
| 16–18 MCSM2/1/0 | 07 30 18 | No finite search timeout in RX, RXOFF_MODE=IDLE and autocalibrate on IDLE→RX. No automatic transition to a transmit state. |

These are starting values, not a SmartRF Studio export. Review complete RX
presets for this revision before a build, especially IF, FOC, bit sync, AGC,
FREND1, FSCALx and TEST2/1/0. Verify static bits after configuration. No PA
settings. Recalibrate on profile changes. Strict 16/16 before experimenting
with quality gating. The CC1101's 30/32 repeats the same two bytes, unlike
the observed AA AA 9A D3. A uniform random bitstream gives ~0.37 strict
C matches/s at 24.1 kBd before checks. Actual noise is correlated. A noisy
site may warrant PKTCTRL1=24 (PQT 1) or 44 (2) or separately a carrier gate
(MDMCFG2=06). Re-evaluate lock loss before relaxing to 15/16.

**One modem profile at a time.** B shares its sync with C but has about
double the clock and deviation, weak XOR and runs up to 80 equal data/check
cells. D shares C's spacing but yields only 56 post-sync bits, up to 28 in
one run, and has less acquisition time. E has ~53 modulation index and little
alternation. Its slow rate does not guarantee slicer or timing lock. C peaks
at 15 equal cells and has two checks. One centre frequency can cover the
families, but there is only one filter, slicer, clock and packet engine.
Later try separate sessions or timed IDLE/reconfigure/recalibrate between
families. Even B→C leaves ~395 ms after B in this sample. Missed triggers,
new traffic or clock drift make timed changes lossy. Keep C fixed initially.

### Fallback order, separate supervised runs

1. If the SDR confirms C but FIFO is silent, check RX state, antenna, SO,
   interrupt edges, overload and oscillator. Compare 868.250 MHz (21 64 EC)
   and ±10 then ±20 kHz around the measured centre with a separate group per
   trial. Compare bandwidth, then inverse sync 65 2C (E: D2 2B) with complemented
   data and check bytes. GDO inversion alone never changes FIFO contents.
   Compare bit slips against simultaneous SDR. Do not search all rates at once.
2. Fixed mode keeps checks in software without consuming a length byte. In
   variable mode C's 11 hex would specify 17 following bytes where only 15
   exist. Infinite mode streams noise and requires threshold service and
   explicit framing. Neither is the default.
3. If sync fails, try synchronous serial PKTCTRL0=10, MDMCFG2=00, GDO2 clock
   0B and GDO0 data 0C. Sample on the rising edge, align in software. If chip
   clock recovery fails try asynchronous PKTCTRL0=30, MDMCFG2=00, GDO0 data
   0D, GDO2 carrier indication 0E. These bypass the normal FIFO/status path.
   Capture bounded durations with [ESP32 RMT](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/peripherals/rmt.html)
   after checking esp-hal 1.3.0 src/rmt.rs. For C try 1 µs ticks, 512 durations,
   12 ms limit, idle cutoff above 623 µs. Reject overflow. Use alternation
   and a fitted clock to sample cell centres. Check both polarities. Allow for
   8× time quantisation, ±⅛-cell jitter and narrow asynchronous glitches (T1 §27).
   No per-bit Wi-Fi executor polling. A common raw setting is unproven. Serial
   data is sliced logic without I/Q, independent wideband channels or packet LQI.

## Runtime SPI3 without losing display or reception

[Wiring](CC1101-HARDWARE-INTEGRATION.md): unchanged. SCLK 18, MOSI 23,
MISO 19, LCD CS 14, D/C 27, CSN 15, unused SD CS 4 high (empty slot).
SW1-2 and SW2-1/5 only ON. Keep GPIO15 strap high at reset. Successful
boots do not establish its reset waveform. SO must release high on the
existing bias. Keep GDO0/13 and GDO2/35 inputs, GPIO35 has no internal pull.
Mask edges during reset when GDO0 can output a clock. Do not drive GDO pins.

[Display](../src/display.rs) currently moves SPI3 into ExclusiveDevice after
[radio::initialise](../src/radio.rs) restores LCD settings. The boot guard
retains CSN and two unused inputs. The boot path assumes one or two transfer
bytes and allows a 10 ms SO wait. Neither suits runtime bursts.

**Proposed owner:** the display task retains one blocking SPI3, all selects
and an SO observation input after the probe. Lend a mode-aware SpiDevice
adapter to the LCD, borrowing the same owner only inside a complete transaction.
Use checked task-local borrows, no duplicate peripheral, global SPI critical
section or lock across await. The ISR never touches SPI. The owner services a
latched radio request before the next independent LCD write and on wake from
an edge signal or deadline, even in darkness. Avoid re-entry and service the
radio before LCD work at each loop iteration. If LCD setup fails, do not
arm a receiver without a service loop.

1. Mode 0, MSB first. Flush, deassert all selects, change speed. LCD 10 MHz,
   CC1101 1 MHz initially. No overlapping selects. Assert CSN and require SO
   low before clocks. Bound active ready wait to e.g. 100 µs. On delay release
   CSN and retry by timer within deadline. No long spin or permanent polling.
   Keep CSN low across header and data. Always flush, release, verify SO free
   and restore LCD configuration on exit, including errors. Bound HAL calls
   and watchdog faults. A blocking hang cannot be cancelled by an async timer.
   Fail closed on uncertain bus state. Preserve diagnostics and stop the test.
2. Inspect the locked mipidsi 0.10 src/interface/spi.rs: commands, arguments
   and 512-byte pixel chunks are separate writes. Preserve window and D/C.
   Interleave only after CS is high. Verify panel continuation or use complete
   addressed tiles. RGB565 at 10 MHz costs ≥122.88 ms per full screen, 62.464 ms
   per body clear, 409.6 µs per chunk. A 512-byte buffer does not yield the task
   between chunks. Check pending IRQ at device boundaries, bound CPU-only work
   and delay panel startup until before RX arming. A 256-byte tile costs
   204.8 µs wire time if required. A mutex around a whole redraw is inadequate.
3. GPIO35 both edges timestamp sync and end via IOCFG2=06. GPIO13 rising
   via IOCFG0=04 signals overflow. IRAM-safe ISR records monotonic µs,
   edge and sequence in a fixed ring, sets sticky loss/overflow and wakes
   the owner. Acknowledge edges, check levels after enabling, no SPI, logging
   or allocation there. A falling edge can be discard or overflow. Mask any
   noisy source, count, check state with a timer and re-enable cautiously.
4. PKTCTRL1 status adds two bytes in the 64-byte FIFO. All four lengths fit
   T2's ≤62 fixed data limit. Wait for the entire frame, RXOFF_MODE=IDLE.
   Now the FIFO stops growing. Late service costs listening time, not a forced
   read during reception. Target end edge to first read ≤2 ms and back in RX
   ≤10 ms, including calibration. A 1 MHz read with header takes 152 µs for C,
   424 µs for B. Count worst delay during page change, wake and HTTP activity.
   For comparison an unbounded stream fills 64 bytes in 10.67/21.24/6.67/213.4
   ms (B/C/D/E). At half-full D has just 3.33 ms. A 5 ms button poll is unsafe
   for stream draining. Future streaming needs a threshold IRQ, stable repeated
   counts and leaving at least one byte while filling per T2.
5. Preserve A/B/C presses and **30 s** dark timeout. Radio edges never renew
   it. Preserve partial LCD redraw, suspended dark rendering, Wi-Fi, HTTP,
   battery, speaker and boot diagnostics. Display/API idle is the historical
   probe result. Label this distinction in bench notes. UART alone reports
   live state. No new LCD page or control endpoint.

## Smallest useful supervised session

- Normal boot stays IDLE. Require explicit, bounded local bench activation.
  No auto-start from network or unlimited listening after reset. Require
  successful identity and bus release. Permit only reviewed RX register fields,
  status/FIFO reads and strobes SRES, SIDLE, SFRX, SCAL if needed, SRX and SNOP.
  Reject all other strobes, automatic post-packet active modes, PA access,
  FIFO writes and arbitrary UART commands. No direct serial input from host.
- In IDLE set and read back the reviewed profile. Verify RXOFF=IDLE. Flush
  empty RX FIFO, clear stale interrupts, enable capture then SRX. Check
  MARCSTATE low five bits 0D (RX) after calibration, initially within 5 ms.
  Capture both edges even before the first state check. Wake on edges with
  a one-shot completion timer or slow stuck-state check (~2 s when armed).
- Expect C ~5.31 ms high from sync to end. Proposed timeouts after sync:
  B/C/D/E 15/10/4/60 ms. Confirm normal IDLE, no overflow and exact FIFO
  count. For dynamic status require two consecutive agreeing reads under a
  deadline (e.g. up to four, timer-deferred, 1 ms). Status needs burst-read
  bit even for one byte: F5 MARCSTATE, FB RXBYTES (bit 7 overflow, low 7 count).
  Do not trust one header nibble. Read a bounded FIFO burst (FF read header,
  discard simultaneous chip status). Check empty, re-arm before parsing/logging.
- On bad length, stuck line, lost edge, timeout or overflow, discard. Check
  both IRQ and count even when state reports RX (T2). SIDLE, verify IDLE,
  SFRX only in IDLE or verified overflow, verify empty and re-arm. Deadline
  every transition. Limit to one reset/re-probe after repeated recovery failure.
  Stop on persistent fault, suspected contention or overload. No rapid retries.
  End session in verified IDLE, clear FIFO, restore quiet GDOs and mask IRQs.
  If the chip cannot be reached, report unknown and end the run.
- Separate appended RSSI and LQI from frame data. Approximate dBm =
  signed eight-bit RSSI / 2 − 74 (typical at 868 MHz, verify per profile).
  RSSI freezes at sync and is not SDR dBFS. LQI lower seven bits reflect
  demodulation error across the first 64 post-sync cells, lower usually better.
  Treat D cautiously with only 56. Ignore bit 7 CRC_OK with hardware CRC off.
  Retain raw values. Correlate FREQEST only on valid frames before re-arm if
  needed. Do not apply automatic tuning from arbitrary traffic.
- Fixed 64-byte workspace, eight event entries, eight ≤96-byte result records,
  bounded formatter. Validate counts before indexing. Recompute both C checks,
  keep repeated copies and compare spacing. On full queue drop newest and
  count losses. No payload-sized allocation. UART after re-arm, outside bus
  ownership, with backpressure/drop. At 115200 8N1, 160 bytes cost 13.9 ms.
  Log session/profile, sequence, sync/end µs, service lag, original bytes and
  both raw metrics, check flags and error counts. Cap at 36 valid records,
  eight invalid summaries (time, length, syndrome only), one counter line
  per minute and one final summary. Count false locks, lost edges, drops,
  timeouts, overflows, dead time and maximum latencies. Auto-end by 40 min.
  No unrelated payload archive or persistent logs.

## Supervised acceptance · later build only

1. **Reference.** Owner present, permission for passive observation, heating
   under its ordinary controls. Keep the installed antenna and empty SD slot.
   Stable supply, no shared antenna splitter. Place antennas near each other
   at a documented reference position with separation from the ESP32,
   thermostat and boiler receiver. Use 868 MHz antennas. No direct RF cable
   between radios. Do not alter any wiring, schedule or demand.
2. **Observe for 35 min** at one C profile, extend to the 40-minute limit
   if needed. Expect about three complete opportunities at ~600 s cadence.
   A short silent window is inconclusive. Use continuous RTL-SDR reference
   at 868.300 MHz, ~1 MS/s CU8, fixed 14.4 dB at the reference position.
   Check rails and headroom after moving. Reduce fixed gain if needed.
   Budget ~4.2 GB for 35 minutes. Use normal owner-approved local retention,
   keep IDs private, retain relevant extracts only. No other intentional RF
   stimulus. Historical gateway-off work is evidence, not a test to repeat.
3. **Match independently.** Log host UTC, board boot/arm/stop and SDR sample
   origin. On SDR recover upper-as-one bits and run the frozen checks without
   using UART data as input. From C onset allow ~48/24100 = 1.99 ms to sync
   and ~7.30 ms to the end of checked bits. Fit a single time offset with
   the first unique matched frame and check the later ~2 s gaps, repeats
   and later group against sample time. Allow for IRQ latency and measured
   clock drift. Do not refit time to every match. Look for matching adjacent
   B/D/E in SDR, local 11 78 56 and target if known. Neither a historical
   byte-for-byte match alone nor two copies alone identify a transmitter.
4. **Exercise LCD and services.** Include an untouched dark group and a lit
   group. If the SDR shows the phase, wake shortly before the next group.
   In another round switch pages during C, then allow timeout, check B/C
   dark and A wake. Keep ordinary Wi-Fi, GET /health, /status, /diagnostics,
   battery snapshots and clock operational. Confirm no LCD corruption, audio
   regression, unexpected resets, heating impact or backlight extension.
5. **Score.** Minimum proof: verified RX, one matching simultaneous complete
   C (all 14+2 bytes, both checks, timestamps and raw RSSI where available)
   plus plausible source/timing context. Prefer at least two matching repeats
   in a group. For a repeatable bench pass require ≥2/3 in each of two
   independent complete SDR-confirmed groups, one lit and one dark, no lost
   events or unexplained overflows, measured latency within targets and a clean
   return to IDLE. Record verified unique frames and repeats separately, misses
   per SDR opportunity, observable dead time and invalid counts. No reference
   frames means inconclusive. Matching only SDR energy or failing integrity
   means no protocol pass. Stop immediately on a heating anomaly, unsafe
   bus or unexpected radio state. Preserve counters for review.

## Decision points

- **4B**: owner review of C, board and bench conditions. Freeze reference
  vectors, complement, one-bit errors, truncated input, overflow, recovery
  and strobe allow-list tests. Check static profile with Studio and verify
  CS/SO and panel scheduling design before hardware access.
- **4C**: qualify the single bus owner, fault cleanup, GDO event path and
  acceptable display latency. Preserve 50 tests plus focused mocks. No active RF.
- **4D**: after separate approval, integrate bounded C-only RX diagnostics.
  First changed physical release v0.4.0. If an earlier physical test needs
  firmware, allocate v0.4.0 there and advance each changed build thereafter.
- **4E**: supervised SDR comparison, acceptance and stop. Try alternatives
  only on evidence. Later evaluate D/B/E individually and serial capture if
  necessary. The remaining roadmap and all active RF milestones need separate
  consent. Stop at Step 4A pending review.
