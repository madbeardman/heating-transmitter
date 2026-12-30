# Local OTA architecture · Heating Transmitter

**Step 3A · design for owner review.** Firmware remains v0.2.0. No OTA service,
new table, loader, installer or credentials have been deployed. The garage
installation depends on proving recovery while USB access is still convenient.

## Recommendation and release gates

**Decision in one sentence:** adopt local signed A/B updates only after bench
proof of hardware reset, bootloader rollback and confidential streaming.
Until then keep the accepted USB workflow. USB remains a disaster-recovery
path throughout the life of the installation.

[Evidence](#what-was-verified) · [Layout](#flash-plan-proposal-only) ·
[Rollback](#boot-selection-and-recovery-contract) ·
[Security](#security-model-and-choice-of-transport) ·
[Mac deployment](#future-mac-operator-experience) · [Failures](#failure-matrix) ·
[USB recovery](#one-time-usb-migration-and-emergency-return) ·
[Decisions](#decisions-needed-before-step-3b)

Keep the bare-metal Rust application and Embassy. Do **one supervised USB
migration** to a pinned rollback-capable ESP-IDF second stage with two equal
application slots. Use the local flash driver and a small audited metadata
layer. The Mac authorises a single local transfer and serves a signed, private
application image over authenticated TLS. The device downloads it into the
other slot, reads it back and requests one trial boot. The bootloader chooses
what runs. A hardware watchdog must reset a hung trial. The trial must prove local
health and authenticated management reachability before confirming.

Three separate gates precede installation:

1. Demonstrate the actual loader, running-slot detection, power-cut behaviour
   and watchdog recovery on a bench device. Merely changing the table is unsafe.
2. Demonstrate private, authenticated streaming on the locked Xtensa stack
   with enough RAM and acceptable radio/network latency during flash operations.
3. Prove both update directions, rollback, post-confirmation crash recovery
   and offline USB restoration. Retain accessible recovery wiring or a way
   to retrieve the unit. Do not rely on the garage network as the only rescue.

[Repository baseline](../DEVELOPMENT-BASELINE.md) · [Hardware](CC1101-HARDWARE-INTEGRATION.md)
· [Power observations](../BENCHMARKS.md) · [Version policy](../README.md#versioning-policy)

### Scope of the decision

Normal updates must need only the owner's Mac and the local network. The
proposed USB migration would commission a new board profile, keys, initial slot
and rollback loader. Version 0.2.0 can still be rescued by cable. Until that
migration there is no OTA-capable running image. Neither a second-stage binary
nor a partition map is part of an over-the-air release in this proposal.

## What was verified

Source and local artifact inspection at annotated tag v0.2.0, commit
`3704714c503609eee230d3d37b01de7978279b34`. No board flash read, serial
connection, eFuse inspection, loader rebuild or on-board OTA experiment.
“Current” below refers to this checkout and its generated image. Proposed
settings, budgets and limits are design targets.

| Evidence | Finding |
|---|---|
| [Cargo.toml](../Cargo.toml), [Cargo.lock](../Cargo.lock), [toolchain](../rust-toolchain.toml), [.cargo/config.toml](../.cargo/config.toml) | Rust 2024, esp override, xtensa-esp32-none-elf, build-std core/alloc, -nostartfiles, -Tlinkall.x, release opt-level s. Installed Mac aarch64 rustc 1.100.0-nightly (860c29730), Cargo 1.100.0-nightly (3acc79c0c), Xtensa GCC 16.1.0 / GNU ld 2.46, espflash 4.7.0. The alias alone does not pin a compiler. |
| Cargo lock and offline tree | esp-hal 1.3.0 with unstable, esp-bootloader-esp-idf 0.7.0 with ESP32 and default validation, esp-radio 1.0.0-rc.0, esp-rtos 0.5.0, embassy-net 0.9.1, esp-alloc 0.12.0. sha2 0.11.3 is transitive. No esp-idf-sys application, esp-storage, dedicated OTA framework or TLS stack in the lock. |
| Generated release build output under target/xtensa-esp32-none-elf/release/build/esp-bootloader-esp-idf/*/out | linkall.x includes HAL config, memory.x, alias.x, esp32.x, defaults and esp_idf_boot.x. IROM starts at 0x400D0020 with length 0x330000 − 0x20. DROM starts at 0x3F400020 with length 4 MiB − 0x20. These are virtual windows, not physical slot offsets. No project partition CSV or custom loader. Test physical mapping in both slots before relying on one binary. |
| [Startup](../src/main.rs), [application descriptor](https://docs.rs/crate/esp-bootloader-esp-idf/0.7.0/source/src/lib.rs) | No standard library or IDF application services. esp_app_desc! provides the IDF-format image descriptor. The crate name does not put esp_ota_begin, esp_ota_end or IDF's confirmation API in this binary. The HAL initialises hardware, reserves 72 KiB heap, starts the RTOS on TIMG0 and schedules Wi-Fi, HTTP, battery and display work. The panic handler prints and spins. |
| [Local API](../src/http.rs), [wire format](../src/http_protocol.rs), [Wi-Fi](../src/wifi.rs) | One read-only port 80 server with 512/768-byte socket buffers, fixed parser, 3 s read and 2 s send deadlines. StackResources<2> covers DHCP and that service. TCP is available. The stack has no commissioned update channel. Adding a large POST to the existing request buffer would block monitoring. |
| [Release metrics](../DEVELOPMENT-BASELINE.md) | 598,256 application bytes, 107,768 data bytes including the 73,728-byte allocator reservation, 57,180 instruction RAM bytes, 50 host tests. The owner reported 47,792 used, 25,936 free and peak 51,068 on Step 2E. These are planning figures, not measured TLS headroom. |

### Current flash evidence

Read-only parsing of the ignored 16,777,216-byte v0.2.0 merged binary found
three entries, a matching table MD5 and valid appended image hashes for loader
and app. Application header E9, five segments, DIO 40 MHz / 16 MiB, 598,224
bytes through checksum and alignment plus 32 digest bytes. Loader at 0x1000:
25,856 bytes including its digest, ending at 0x7500 exclusive. Its body
matches espflash 4.7.0's bundled esp32-bootloader.bin after accounting for
flash header and digest. A version marker is v6.1-829-g9a97f6c54ec. A string
does not establish a complete sdkconfig. The exact hardware contents and
security fuses require a later authorised read-only USB survey.

All ends are **exclusive**. Sizes below are hexadecimal bytes.

| Current range | Size | Meaning |
|---|---:|---|
| 000000–001000 | 001000 | Reserved before ESP32 second stage |
| 001000–008000 | 007000 | Bootloader envelope, including spare space |
| 008000–009000 | 001000 | Partition table and sector padding |
| 009000–00F000 | 006000 | nvs, data 01/02 |
| 00F000–010000 | 001000 | phy_init, data 01/01 |
| 010000–FB0000 | FA0000 | factory, app 00/00, 16,384,000 bytes |
| FB0000–1000000 | 050000 | Unallocated by this table |

The entry types are hexadecimal. The boot ROM resides on chip. The
[espflash image builder](https://docs.rs/crate/espflash/4.7.0/source/src/image_format/idf.rs)
caps the default factory size. The partition size is not the application
length. There is no otadata or second app, so v0.2.0 cannot safely self-migrate.
Neither the repository nor the generated binary proves the live flash layout.

### Driver and OTA choices

The local registry sources matching Cargo.lock and the installed CLI were
inspected directly. The links identify the corresponding published sources.

- [HAL flash/mod.rs](https://docs.rs/crate/esp-hal/1.3.0/source/src/flash/mod.rs)
  and [mmu.rs](https://docs.rs/crate/esp-hal/1.3.0/source/src/flash/mmu.rs):
  construct blocking Flash from the FLASH peripheral and Config. Check JEDEC
  capacity and actual high-address access. ROM-cached size can be smaller.
  The HAL provides word transfers and unsafe raw erase/write. It does not
  generally protect mapped firmware. Use a single owner, no raw caller
  offsets, no simultaneous drivers. Whether the installed flash chip and
  chosen loader supply the expected identification must be tested.
- [Table](https://docs.rs/crate/esp-bootloader-esp-idf/0.7.0/source/src/partitions/table.rs)
  and [region](https://docs.rs/crate/esp-bootloader-esp-idf/0.7.0/source/src/partitions/region.rs):
  FlashStorage aliases the blocking HAL driver. read_partition_table uses
  a 0xC00-byte scratch area at the configured table offset (default 0x8000).
  Default validation checks MD5. Also authenticate a pinned SHA-256 of the
  actual table sector and check every expected label, type, subtype, flag,
  size, address, alignment, overlap and capacity. MD5 is not an authority.
  The ESP32 implementation of booted_partition uses the first DROM MMU
  mapping. A missing mapping can return None and the region protection also
  relies on that mapping. Require an exact known slot and cross-check its
  descriptor, confirmed journal record and loader's two selection sectors.
  Test at both addresses, including fallback. Refuse unknown or conflicting
  identities. Never infer the running slot from VERSION or the highest counter.
- Use the partition entry's as_flash_region on the **other** validated
  plaintext app only. Reads and writes are partition-relative. Use checked
  subtraction and conversions before any addition, 4 KiB exclusive-end
  erases and four-byte aligned plaintext writes from internal DRAM. Erase
  explicitly. The [flash adapter](https://docs.rs/crate/esp-bootloader-esp-idf/0.7.0/source/src/flash/flash_access.rs)
  uses 64-word bounce buffers. Provide a narrow, tested capability for that
  one extent and separate private metadata capabilities. Reject encrypted
  devices until separately designed. No firmware update command accepts a
  flash address, table, bootloader or arbitrary label.
- [OtaUpdater](https://docs.rs/crate/esp-bootloader-esp-idf/0.7.0/source/src/ota_updater.rs)
  requires OTA data and at least two OTA apps. Its selected partition and
  the **booted** partition can differ after selection or fallback. It exposes
  a next-region API, activation and state setters. [ota.rs](https://docs.rs/crate/esp-bootloader-esp-idf/0.7.0/source/src/ota.rs)
  reads both entries, compares sequences and can reject a torn partner
  (see its corrupt-slot tests). That logic does not fully model IDF filtering
  of ABORTED/INVALID. The sequence setter preserves the target's previous
  state. The state setter erases and rewrites a sector separately. Activation
  then setting NEW risks a reboot selecting a non-trial image between calls.
  Do not blindly call these in succession, reset both sectors, or confirm
  whichever entry has the highest sequence. Qualify a single complete NEW
  record write and exact pending-entry confirmation against the chosen IDF
  loader. Prefer a proven upstream combined operation if available later.
- [Image helper](https://docs.rs/crate/esp-bootloader-esp-idf/0.7.0/source/src/partitions/image.rs):
  sha256 on an app with appended hash checks and returns the ESP validation
  digest. It is not the SHA-256 of all delivered bytes or the ELF. Independently
  verify the entire transferred artifact. The descriptor/partition library
  does not implement authenticated deployment.
- No local esp-storage installation or lock entry was found. The published
  [esp-storage 0.11.0 source](https://docs.rs/crate/esp-storage/0.11.0/source/src/lib.rs)
  declares deprecation in favour of HAL flash and warns against using both
  drivers together. Its optional HAL constraint is ~1.3.0. Do not add it.
  [esp-hal-ota 0.7.2](https://docs.rs/crate/esp-hal-ota/0.7.2/source/src/lib.rs)
  provides a generic storage writer and finish/rollback controls, but brings
  its own metadata logic and ESP32 PAC 0.41 dependency to review.
  [esp-ota-nostd 0.1.0](https://docs.rs/crate/esp-ota-nostd/0.1.0/source/src/lib.rs)
  includes application-side rollback handling that cannot rescue a pre-main
  crash by itself. [esp-ota 0.2.2](https://docs.rs/crate/esp-ota/0.2.2/source/src/lib.rs)
  depends on esp-idf-sys. These public archive sources were inspected in memory,
  not installed or compiled. Prefer locked drivers and a small audited policy
  layer. Porting the entire application to IDF would give IDF APIs but replace
  the existing scheduling, networking and build baseline.

## Flash plan (proposal only)

[ESP32 partition rules](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-guides/partition-tables.html)
require 64 KiB app starts and sector-aligned data. This proposal also rounds
app lengths to 64 KiB. Retain the ROM entry, default table address, original
NVS and PHY locations. Reserve early data first, then two contiguous slots.
The custom loader must fit below 0x8000, including any future padding. Stop
if it exceeds 0x7000 bytes. Moving the table is a new USB migration and needs
an explicit loader and crate offset change. Never silently truncate it.

```text
Physical ESP32 flash · HT-AB1 · 16 MiB · addresses in hex
000000  ROM-reserved flash prefix       001000   (ROM itself is on chip)
001000  rollback second stage          007000   max 28 KiB
008000  partition table + MD5          001000   one sector
009000  nvs              data/02       006000   preserve after review
00F000  phy_init         data/01       001000   preserve
010000  otadata          data/00       002000   copies at 010000 and 011000
012000  update_log       data/40       004000   redundant journal, raw
016000  provision        data/41       00A000   device identity, keysets, config
020000  ota_0            app/10        400000   A, 4 MiB
420000  ota_1            app/11        400000   B, 4 MiB
820000  unallocated                    7E0000   future use by USB migration only
1000000 end
```

Type and subtype bytes are hex. App type is 00, data 01. 40 and 41 are
project-private data subtypes subject to parser/loader round-trip checks.
Use a raw region format with independent redundant records, not an assumption
that there is a working NVS service. No secrets in the CSV. Verify whether the
installed NVS has any purpose before preserving it. Existing Wi-Fi provisioning
remains compiled in. Do not change how the application obtains Wi-Fi in 3A.

A 2 MiB slot leaves 1,498,896 bytes today. **4 MiB** leaves 3,596,048 bytes
per slot and space to reconsider recovery. A 7 MiB pair would leave only
0x1E0000 at the end without expanding IROM or DROM. Enforce slot size,
segment/window fit and actual loader constraints independently. A large slot
does not guarantee an ELF will link. A third factory image could rescue lost
selection data, but an old Wi-Fi-enabled rescue app adds keys and maintenance,
does not take part in ordinary trial rollback, and cannot fix a damaged loader.
Prefer two slots with confirmed fallback and USB rescue. A network-rescue
factory image requires a separate review and bench qualification if physical
retrieval is impractical.

The new metadata area overlaps the current factory allocation. Never write it
under the old map. The two new apps can use one linked image only after proving
64 KiB segment alignment and identical operation in A and B. Migration and
OTA must use the same table hash, flash mode, frequency and loader contract.

At 4 MiB per partition, a baseline-sized upload needs 147 sector erases
(ceil(598256/4096)), not 1,024. Check that the bootloader does not accept
unintended extra segments from an older, longer artifact. Verify any parsed
length and segment count independently of erased padding and signature.
The future erased-tail policy must also account for embedded credentials.

## Boot selection and recovery contract

**No supported automatic rollback in the release configuration.** The current
factory layout cannot do it. The installed crate's ota.rs explicitly notes
that espflash's prebuilt defaults omit application rollback. Treat that as
unsupported, not a readout of live configuration. A valid image that panics
can otherwise be selected again indefinitely. The IDF second stage can skip a
structurally bad image without knowing that syntactically good software hangs.

Build **only the second stage** separately using a pinned, compatible official
ESP-IDF source revision, Xtensa build environment and archived sdkconfig.
Enable CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE, retain boot validation, disable
fast paths skipping verification, keep table at 0x8000, and prove flash size,
chip revision, MMU mapping and descriptor compatibility with the Rust ELF.
Do not infer behaviour from the application descriptor's IDF string. Pin the
actual binary including flash header fixes. An unreviewed espflash default
flash can silently replace this loader and table. Reject it in every later
service procedure. App-only emulation of rollback fails before main can run.
A custom Rust second stage adds an unnecessary boot trust and maintenance burden.

### Updater prerequisites

The loader and the signed application's early boot path must agree on the
same slot and attempt ID even when a previous update was interrupted. For
example, with A confirmed at sequence 1, propose B at 2. After a failed B,
the retained A record at 1 still authorises A. B's old record at 2 might
still have a good CRC but be ABORTED. A future authorised B can use 4, not 3,
if 2 remains the historical high sequence. With B confirmed at 2 an update
of A normally uses 3. Reject overflow, exhausted or reserved counters.
Never install while trial or confirmation is unresolved. Maintain a journal
entry for each retained slot, not just a global last version.

The public updater's selected_partition, next_partition, activate_next_partition
and set_current_ota_state are useful reading for interoperability. The
recommended flow obtains a fresh booted_partition before each session,
never consumes the raw index from the network, and skips automatic selection
helpers where the loader's verdict differs. Preserve both sector snapshots
in RAM until activation, compare again before modifying either. For the
inactive application never bypass the partition region's checks on error.

### Selection protocol

Use the [ESP-IDF OTA contract](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/ota.html)
and compare the **exact pinned** loader to these reference sources:
[loader selection and fallback](https://github.com/espressif/esp-idf/blob/v5.5.2/components/bootloader_support/src/bootloader_utility.c)
and [record checks](https://github.com/espressif/esp-idf/blob/v5.5.2/components/bootloader_support/src/bootloader_common_loader.c).
These are reference semantics, not proof of the bundled build.

1. Two sectors hold independent 32-byte records. Sequence at byte 0,
   reserved label bytes 4–23, state at 24 and ESP CRC32 of the little-endian
   sequence at 28. Match the ROM seed and test against IDF vectors. CRC covers
   **only the sequence**, not state, firmware or signer. Decode into checked
   integers before interpreting enums. Ignore erased or invalid CRC records for
   boot selection per loader. Explicitly classify NEW=0, PENDING_VERIFY=1,
   VALID=2, INVALID=3, ABORTED=4 and UNDEFINED=0xffffffff. Unknown or divergent
   interpretations disable uploads. Take care: the stock loader can accept
   UNDEFINED; it does not imply a confirmed trial.
2. For two contiguous OTA apps the highest eligible sequence maps by
   (sequence − 1) mod 2. Reject zero, erased, ambiguous duplicates and wrap.
   Do not confuse a metadata copy number with a slot. At USB provisioning boot
   a tested A with known VALID metadata (e.g. sequence 1, B copy erased).
   Confirm that mapping and old hash before permitting any write. Blank
   metadata without factory can boot OTA0. Do not depend on a blank table
   being a validated known-good deployment.
3. Before selection, persist the signed candidate manifest, old slot/ID,
   attempt ID and new release counter using a two-bank append journal.
   Allocate two 8 KiB banks. Write generation, length, payload and digest,
   read back, then write a final commit marker. Keep the older complete bank
   until replacement verifies. Rotate compacted snapshots, bound writes, never
   log every chunk to flash. No destructive shared config migration during trial.
   Keep versioned configurations readable by the fallback and OTA keys usable
   by both. A corrupt journal disables new writes, never resets trust to zero.
4. With one confirmed fallback, choose the smallest legal greater sequence
   mapping to the other slot. Preserve the confirmed sector untouched. Erase
   only its partner, write a complete NEW entry with the correct CRC, read
   both sectors back and re-run selection. No separate sequence-then-state
   window. Require one stable result. If a previous candidate is ABORTED,
   preserve the lower VALID sector and replace the failed sector only after
   reconciling with the running app. Reject ambiguous layouts or torn metadata
   for new updates. An interrupted response after commit does not cancel a trial.
5. Loader changes NEW to PENDING_VERIFY before first execution. A reset
   while pending causes ABORTED and selection of the previous valid image.
   Confirm only the exact running, pending entry with expected build and
   journal, by replacing its sector with the same sequence and VALID, then
   reading back. Failure: stop feeding the independent watchdog or request
   reset, leaving the loader to abort pending. Do not require a successful
   INVALID write to escape a hang. Reconcile journal against actual boot
   after any interrupted confirmation. The old VALID sector survives.
6. **Power-cut caveat:** a sector rewrite is not atomic. Write state and all
   required fields first, then sequence and CRC with the sequence CRC last,
   subject to proven flash programming rules. A torn state, partial erase or
   loader-side transition can still fool a sequence-only CRC. IDF can search
   other bootable images after the chosen image fails, even with bad metadata.
   A malformed but bootable app must not bypass trial checks. Require each
   candidate's early guard to verify its own committed authorisation, image
   digest, mapping and legal trial state before normal services. Before staging,
   invalidate the spare image header first and finish the first sector by writing its header word last
   after payload checks. Do not depend on that alone to control fallback.
   Inject power loss through loader NEW→pending, confirmation and abort.
   If the stock configured loader can loop, execute an unapproved fallback
   or lose the known-good choice, **block field deployment**. Require a reviewed
   fail-closed loader extension with a persistent pre-jump attempt limit and
   journal-authorised fallback, or stay on USB. Never claim two copies solve
   every failure.

### Hung apps, verification and later crashes

[Boot watchdog](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/wdts.html)
and [loader compatibility](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-guides/bootloader.html)
are integration requirements. The installed [HAL init](https://docs.rs/crate/esp-hal/1.3.0/source/src/lib.rs)
disables RTC and timer group watchdogs. A panic spins in this application.
An Embassy timeout alone cannot reset a wedged executor. Prove continuous
hardware reset coverage from loader jump through Rust startup, including the
HAL disable window. Investigate loader watchdog handoff with
CONFIG_BOOTLOADER_WDT_DISABLE_IN_USER_CODE and HAL-compatible early retention
or an independent supervisor. Simply setting the IDF option is insufficient.
The [RTC watchdog](https://docs.rs/crate/esp-hal/1.3.0/source/src/rtc_cntl/mod.rs)
has stage actions, timeout and feed. Verify actual reset scope and maximum
period on classic ESP32. Do not steal the RTOS timer or let an unrelated ISR
feed a dead system.

Proposed thresholds, to fault-test:

- Use a roughly 10 s independent system-reset watchdog, fed only by verified
  progress of the main loop, scheduler and critical tasks. Arm before risky
  startup. Require scheduler, sane heap/stack, board identity, firmware identity,
  LCD init, input servicing even when dark, battery task progress, healthy
  boot probe (00/14/01, IDLE) and local network runner within 15 s.
  Preserve the previous app's diagnostics on failure. A working monitor
  returning Unknown is different from a stuck monitor. No packet experiment.
- Require multiple progress samples over at least 30 s. While the signed
  deployment is pending, verify DHCP, all three existing GETs and a separate
  authenticated postboot receipt from the Mac for this trial and digest.
  Allow up to 120 s from trial entry for association, DHCP and local reachability
  including backoff. A short AP outage keeps the app pending while local progress
  continues. On local failure or expiry reset once. If commissioning host or AP
  is absent, the old build returns even if the candidate was fine. Record
  “reachability unconfirmed”, not “bad Wi-Fi firmware”. Never poll the Mac in
  ordinary operation or make later confirmed boots depend on its presence.
- After confirmation, standard pending rollback no longer helps. Keep a
  boot-attempt journal with reset reason and a stable-uptime marker, not
  second-by-second writes. For example, after three watchdog/panic resets
  before 120 s stable, enter restricted recovery once and choose the verified
  previous build, provided its signed record, fallback permission and bytes
  survive. Do not bounce between images. Exclude ordinary USB power transitions
  and AP outages from this counter. If crashes occur before this logic, a
  loader-side attempt guard or independent supervisor is necessary. Validate
  that guard before promising automatic recovery of confirmed boot loops.
  Preserve the highest authorised release across recovery. A/B protects only
  the prior confirmed slot until the next update begins erasing it. If a
  post-confirmation fallback or its configuration is unusable, require USB.

## Security model and choice of transport

The Mac is the deployment computer. Use a dedicated
maintenance port and a fixed management IP for the Mac, never a MAC-address-only
check. The ESP32 is the TLS client. The existing HTTP API cannot start or
confirm a deployment. Require signed consent for the chosen release at the
time of each install. A signed file alone is insufficient to authorise erases.

References: [manifest information model](https://www.rfc-editor.org/rfc/rfc9124.html),
[Espressif RNG conditions](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/random.html),
[no_std TLS memory example](https://docs.rs/embedded-tls/latest/embedded_tls/).

Threat model: an untrusted local peer can observe, spoof DNS/ARP, replay requests,
supply malformed data, probe port 80, interrupt traffic or try to wear out
flash. An attacker may capture an old package. Assume a trusted bench, protected
Mac, correctly provisioned running firmware and restricted physical access.
A Wi-Fi password or an address on a garage subnet is not deployment authority.
A compromised signer, malicious running firmware, physical flash extraction,
radio jamming and loss of all power are outside a software-only guarantee.

| Option | Cost and decision |
|---|---|
| Plain HTTP, checksum or static bearer secret | Cheap, no protection from sniffing or malicious substitution. Reject. |
| Signed app over plain HTTP | Authenticity with a protected trust root, but discloses embedded Wi-Fi and allows unauthorised erase attempts unless separately gated. Reject. |
| Device HTTPS upload with mutual TLS | Conventional push, strong peer authentication with proper policy. Requires a TLS server, client validation, inbound handshake defence and persistent listening resources. Benchmark only if the preferred approach fails. |
| Authenticated local trigger plus device TLS **client** pulling a signed image from the Mac | Preferred. The Mac CLI initiates deployment. The board connects only for a valid one-use request and postboot status. One TLS client, no general URL fetcher, cloud service, cron or discovery. |
| Encrypted signed offline package | Can remove TLS record RAM, but requires reviewed standard envelope, chunk authentication, device decryption key, replay handling and independent authenticated status. Separate security review. Never improvise a cipher protocol or fall back to plaintext. |

### Trust and keys

- Keep existing GET /health, /status and /diagnostics unchanged. Never trust
  them as proof of identity. Bind maintenance to the station's local management
  subnet. Pin the operator Mac’s reserved LAN IP and TLS port by provisioning.
  Use a firewall allow-list, an isolated management VLAN where
  possible, no forwarding, WAN listener, DNS lookup, redirect or public relay.
  Allow a new narrow maintenance socket only in a future approved build.
  Proposed fixed-size challenge request and signed start message, separate
  from normal HTTP. No erase or outbound fetch until authenticated. Reject
  oversize and duplicate frames, rate limit unauthenticated requests in RAM,
  use a single-session lease and a cooldown, zero per-attempt flash writes
  before authentication. A flood can still deny service. Button-assisted
  pairing may be used at USB commissioning, not on every garage deployment.
- Provision device ID, board profile, layout generation, an offline release
  verification root, a distinct deployment public key, the Mac TLS public
  key pin and an individual device identity key during USB commissioning.
  Use reviewed no_std primitives, e.g. strict Ed25519 per [RFC 8032](https://www.rfc-editor.org/rfc/rfc8032.html)
  with SHA-256 for the artifact, subject to stack, constant-time and test-vector
  review. A P-256 implementation with strict canonical encoding is an alternative
  if it saves measured space. Separate protocol domains and key roles. A
  deployment key may authorise timing but cannot sign replacement code.
- Use a fresh 32-byte random device nonce per request and per boot, valid for
  30 seconds, bound to the exact device, operation, current confirmed hash,
  counter, signed manifest hash and fixed endpoint. Sign the challenge on the
  device and verify against the commissioned public key on the Mac. The Mac
  signs the matching start token. Consume exactly once before erasing, invalidate
  on disconnect, reset or timeout. Rate-limit even challenge signing.
  No trusted RTC assumption. Verify true entropy with active Wi-Fi and the
  [actual HAL RNG](https://docs.rs/crate/esp-hal/1.3.0/source/src/rng/mod.rs)
  against [ESP32 entropy requirements](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/random.html).
  A DHCP seed or uptime is insufficient. If entropy is uncertain, disable OTA.
- Require [TLS 1.3](https://www.rfc-editor.org/rfc/rfc8446.html) with ephemeral
  key agreement, AEAD, no early data, no insecure verifier and no opportunistic
  downgrade. Use exact pinned server public key plus proof of private-key
  possession. Authenticate the device before releasing the private bytes:
  use mutual TLS if feasible, otherwise a reviewed signature by its individual
  key over a fresh Mac challenge bound to the TLS session, release digest,
  device and operation. Verify channel binding support. Pinning must not
  silently skip handshake signatures. No unauthenticated clock synchronisation
  to bypass expiry. Use a reviewed pinned raw key profile or a validated chain
  with trustworthy time. Do not choose a library unless the complete profile
  works on both endpoints. The Mac must never serve configured images to just
  anyone who can open its temporary listener.
- Prefer a fixed-length, canonical, domain-separated signed binary manifest,
  at most 1 KiB with a fixed algorithm and key ID allow-list. Sign exact bytes
  including schema, product and board revision, module profile and device ID,
  chip ID/revision bounds, flash capacity, table hash, minimum approved loader
  and policy generation, allowed slot pair, firmware SemVer, monotonic u64
  build number, config schema and opaque provisioning ID, exact byte count and
  SHA-256 of the complete app-only file. Reject extra fields/trailing bytes,
  overflow, unsupported flags and unknown keys. Model identifiers describe a
  provisioned board, not a hardware attestation. Apply both signed compatibility
  checks and local ESP image checks. See [manifest guidance](https://www.rfc-editor.org/rfc/rfc9124.html).
- Advance the highest attempted counter in durable journal before staging a
  fully authorised transaction. Require a greater signed counter and higher
  numeric version than every accepted attempt, including failed attempts.
  A retry of identical bytes after an interrupted transfer requires a fresh
  challenge and an explicit same-digest *uncommitted* journal match. Never
  restage a failed trial automatically. A failed release gets a new version.
  Distinguish manifest counter, otadata sequence and SemVer. Authorise only
  the exact local previous good digest for automatic fallback, even if older.
  No remote force-downgrade. Reissue old code with a new version and signature
  after review. Journal loss fails closed for installs. Software counters
  cannot stop a physical flash replay.
- Store the offline signing key off-device, restricted deployment key in Mac
  Keychain and encrypted offline backup separately. Only verification keys
  travel in ordinary firmware. Separate device secret provisioning from the
  image, restrict raw provision writes to supervised USB, protect backups,
  avoid logging identification secrets, never expose a key-reading endpoint.
  Pre-provision a second recovery authority and test overlap in A and B before
  retiring a key. Use signed higher-generation trust records authorised by
  the offline root, never a remote unauthenticated pin change. If a deployment
  key is lost, use the offline recovery process or USB. If the root, Mac or
  board is compromised, isolate and recover via cable, rotate Wi-Fi, device
  keys and trust material, then recommission both slots.
- [build.rs](../build.rs) embeds local Wi-Fi values. Firmware, ELF, flash
  dumps, generated Rust, crash dumps and even stale slots can disclose them.
  Use private local directories, restrictive permissions, encrypted disks,
  no shell arguments with secrets, telemetry, public CI artifacts, Git blobs
  or shared caches. TLS protects transit. The device's raw provisioning area
  and flash remain physically readable without additional controls. Software
  signature checks by a trusted updater do not authenticate ROM-loader boot
  after malicious physical replacement. No eFuse changes, hardware anti-rollback,
  [Secure Boot](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/security/secure-boot-v2.html)
  or [flash encryption](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/security/flash-encryption.html).
  These need separate owner approval and a revised recovery plan. Physical
  threats or irreversible settings change the entire USB and key lifecycle.

### Resource and timing constraints

Keep port 80 separate. Budget at least one extra TCP socket for the trigger and
one for transfer or timed postboot receipt, e.g. four total including DHCP and
existing HTTP. Validate against the actual socket pool. Close the trigger
before downloading. Reuse temporary storage between update phases. A passive
listener waits for a connection. No periodic update requests or extra status
polling at rest. Prefer a minimum idle footprint and measure average consumption
at the wall including adapter against the **1.6 W** target. No optimisation
work here.

| Proposed additional allocation | Design allowance, not measured |
|---|---:|
| Receive and transmit TCP ring buffers | 2 KiB + 1 KiB |
| Aligned internal DRAM sector buffer reused for readback | 4 KiB |
| Table scratch, manifest and journal scratch | 3 KiB + 1 KiB + bounded record |
| TLS input/output | Budget at least 16 KiB each initially plus record overhead. Reduce only after proving bounded peer records and handshake fragmentation |
| Crypto workspace, RNG, socket entries, task futures, interrupt and stack margin | Measure separately. No assumption that these fit the allocator |

[embedded-tls](https://docs.rs/embedded-tls/latest/embedded_tls/) is a candidate
client for a no_std feasibility trial. Its examples use two 16 KiB buffers.
Check its embedded-io-async version against Embassy, record limits, pinned
authentication, mutual auth, handshake cancellation, RNG, AEAD, known advisories
and full interoperability on the Mac. Do not use an example NoVerify mode.
Two such buffers alone exceed the observed free allocator space. Static task
futures also cost DRAM even when dormant. Baseline ELF stack symbols span
0x3FFCA4F8 to 0x3FFE0000 (88,840 bytes), not a promise of free heap. Add a
linker map, largest-block, minimum-free, executor and stack watermark checks
under Wi-Fi reconnection, concurrent GETs, TLS and LCD refresh. Start with a
provisional 16 KiB free-heap floor and stack margin measured under fault load.
Prefer one reusable internal static arena. Do not assume PSRAM can hold
cache-off code, keys, DMA or buffers. If it doesn't fit, redesign and review
before field use. Never remove authentication to make a build fit.

The HAL's with_guard parks the other core as needed, masks local interrupts
and suspends flash caches during ROM work. Default AutoPark can wait forever
for an unresponsive second core. No flash operation in a critical section,
network callback, interrupt, locked Wi-Fi snapshot or shared SPI transaction.
Do not bypass parking. Keep the driver, constants required during cache-off
and aligned transient data in IRAM/DRAM. The LCD uses SPI3 whereas boot flash
uses SPI0/1. Separate pins do not prevent processor stalls. The HAL's ESP32
path skips mapped-page invalidation for writes and erases. Never map the
target. Use explicit readback and reboot before executing it. See
[Espressif concurrency background](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/peripherals/spi_flash/spi_flash_concurrency.html).
The IDF scheduler guarantees are not inherited here.

Handle one 4 KiB erase, then small bounded program/read operations (start at
256–1,024 bytes), yielding to Embassy between calls. Never request a whole
partition erase: the HAL can combine large spans into slower 64 KiB block
erases. Preallocate and reuse. TCP backpressure must limit unconsumed bytes.
A synchronous ROM call cannot be interrupted by an async timeout. Instrument
worst-case stalls, scheduler jitter, watchdog margin, Wi-Fi retries, HTTP latency,
battery poll errors, button responsiveness and dark-time deadline on real flash.
Set an initial target of sub-100 ms individual stalls, then qualify actual chip
maxima. Never feed the watchdog in an unbounded wait. A lost update must not
silently hang the unit. Keep current display/button semantics and the mandatory
30 s timeout. No redraw while dark or update-induced light renewal. Preserve
GPIO25 low, Wi-Fi reconnect, battery polling, existing status routes and the
CC1101 boot-only IDLE sequence. No RX, TX, heating integration, PMIC writes or
standby optimisation.

## Proposed deployment and transaction

### Provenance and artifact contract

The [v0.2.0 release notes](../DEVELOPMENT-BASELINE.md) report a different
checksum for an older local merged file. Recompiling unchanged source in that
environment reproduced the new ELF and merged image. The old bytes were not
retained for a controlled diff. No readback proves byte identity with the
physically tested firmware. The current app descriptor reports 0.2.0.
The bootloader crate's [build script](https://docs.rs/crate/esp-bootloader-esp-idf/0.7.0/source/build.rs)
uses SOURCE_DATE_EPOCH or the build time. The descriptor, generated Wi-Fi
input, link paths, build flags, compiler, lock, partition/bootloader defaults,
header patching and merged padding can all influence output. The local
bootloader payload match and changed header byte 3 show why raw boot file and
final configured bytes can differ. **No cause was established for the old
checksum discrepancy.**

For each future delivery record a private signed release inventory:

1. Require clean committed source, project, exact Git commit/tree, pinned
   toolchain including Xtensa compiler and linker, host architecture, espflash
   binary/version, IDF loader commit/sdkconfig and final hash, lockfile hash,
   Cargo features, target, flags, environment allow-list, linker script hashes
   and approved hardware revision. Record a controlled UTC SOURCE_DATE_EPOCH
   (commit time), normalise paths and isolate the build directory. Capture
   Cargo metadata and release size checks without dumping generated credentials.
2. Allocate **v0.3.0** for the first new bench firmware. Increment every changed
   physical build (v0.3.1, v0.3.2, …), including credential, loader or layout
   variants. Never deliver different firmware under one number. Compare Cargo
   metadata, application descriptor, display, UART and status response. No
   firmware version change for documentation alone.
3. Give each provisioning/config set a random opaque identity in a protected
   inventory. Never record SSID, password, private keys, raw secret hashes or
   unsalted credential checksums. Record the non-secret configuration profile
   and generation, chip/revision, table sector SHA-256, slot count/capacity,
   loader hash, signing key ID, operator, timestamp, byte length, full artifact
   SHA-256 and ELF and merged hashes separately. Keep per-device artifacts
   private. Do not publish hashes of configured builds unnecessarily.
4. Repeat builds in isolated clean targets. Compare full bytes first. If
   different, privately compare ELF sections and segments, descriptor time,
   ELF hash, validation hash, bootloader, table, application and padding. Never
   dump rodata or embed credentials in troubleshooting. Archive the exact
   delivered application encrypted and compare its digest against readback.
   Stop on unexplained differences. Never regenerate a package under an
   already delivered number.

The existing README merge command emits a 16 MiB address-zero **USB image**.
It can destroy both apps and all state. Never upload it. The [espflash save
implementation](https://docs.rs/crate/espflash/4.7.0/source/src/cli/mod.rs)
writes the data of a single OTA segment when merge is absent. Inspect the
actual output count and binary layout. For the current format the reference
slice is [0x10000, 0xA20F0) of the local merged file. Test that
non-merged output agrees with the exact app segment for the same build settings,
and test both target labels. Never trim trailing FF by pattern. ELF, bootloader,
table, otadata, whole-flash backups and padded merged files are invalid OTA inputs.

Provisional Mac steps **for later implementation**, not a script:

- From the local repository use the documented export-esp environment and
  cargo build --release --locked --offline. Confirm dependency and version
  identity. The proposed espflash 4.7.0 save-image invocation uses --chip esp32,
  --flash-size 16mb, reviewed flash mode/frequency, --partition-table pointing
  at the approved CSV, --partition-table-offset 0x8000 and --target-app-partition
  ota_0 or ota_1 with the ELF and a private output filename. **Omit --merge.**
  Verify the CLI syntax and resulting bytes against the pinned tool before use.
  A custom loader must accompany the USB kit even if omitted from app transport.
- Parse ESP headers (magic 0xE9, ESP32 chip ID zero, revision bounds, flash
  geometry, segment count, checked offsets, entry point and allowed load
  addresses, MMU alignment, checksum, padding, appended SHA, no trailing data).
  Check the first data segment's app descriptor at image +0x20, magic
  0xABCD5432, package and version. Inspect the future signed layout/build
  descriptor as well. The current header's full revision fields are 300–399;
  verify actual silicon. Sign only the **final app bytes** via the detached
  manifest after all header and ELF digest changes. No native signed-image
  sector assumed. Compare [Espressif image format](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/app_image_format.html).

### Future Mac operator experience

The proposed **./scripts/deploy-ota.sh** would orchestrate audited local
tools. It does not exist yet. Require a named device, an approved signed
release and a usable local interface. Restrict temporary serving to that
interface for the duration of the job. Resolve the board via a DHCP reservation
or owner-supplied address. Validate its identity cryptographically even on the
expected lease. A stale lease or wrong board never gets the firmware.

```text
Mac                                   Transmitter                      Loader
build → inspect → sign → verify
discover → authenticated challenge ↔ device ID, running hash, layout, power
signed one-use start ----------------> admit under local policy
temporary private TLS server <------- pinned connection + device proof
manifest and exact image -----------> validate → erase/write only spare
report progress <-------------------- readback → verify → stage journal
authenticated staged receipt <------- write NEW → re-read → reboot
                                                                     NEW → pending
health and receipt exchange <-------- pending self-tests <------------ trial
                                 pass → VALID + durable result
                                 fail → reset ----------------------> abort → old VALID
authenticated final query <---------- actual slot, digest, state, reason
```

Use a separate authenticated management response for boot ID, release ID,
running slot, trial/confirmed state, digest, layout ID and final outcome. Never
change existing JSON fields to imply a flash guarantee. Normal endpoints stay
read-only. The device only connects back to the commissioned Mac. Print
phase, bytes **durably written**, total, elapsed, throughput and retry guidance.
On the Mac distinguish authorisation rejected, pre-commit interruption,
selected/rebooting, confirmed, rolled back, and indeterminate. Zero exit only
for authenticated expected device, new boot, exact expected build hash and
VALID read back with compatible /status. An HTTP 200 or a dropped TCP connection
does not prove success. Wait e.g. 180 s for trial plus recovery, then report
unknown with last confirmed phase. Reconnect to query rather than resending
an install. Avoid printing tokens, full request bodies, private paths or keys.

### Running firmware transaction

1. **Preflight.** Require approved layout, verified capacity 0x1000000,
   known loader, no unconfirmed trial, prior confirmed image verified,
   usable journal, compatible target and trusted reachable Mac. Compare
   table and boot evidence before giving the writer a capability. Validate
   the signed request, canonical manifest, release counter, image length
   (strictly positive, within approved slot and parser limit), time budgets
   and provisioning profile before any erase. Authenticate the host before
   serving challenge-bound private status. Return busy to concurrent jobs.
2. **Power.** Require reliable USB mains, never initiate from battery. With
   [the current PMIC snapshot](../src/battery.rs) propose at least three
   consecutive fresh 5 s samples reporting external supply, gauge ≥75% and
   plausible charging or confirmed full, last sample ≤7 s old. Add private
   sample age tracking later. Refuse null, disabled charger, missing pack,
   indeterminate or conflicting evidence. The board lacks definitive cable
   and cell-presence sensing. Require owner-confirmed enabled, charged pack,
   sole USB supply and stable adapter in addition to telemetry. Do not call
   this uninterrupted power. Recheck throughout, before selection and before
   restart. Never write the PMIC. A transition can reset before software reacts.
3. **Receive.** Keep one transfer, one outstanding data block. The pinned Mac
   serves only the admitted manifest digest and content, one exact-length
   application/octet-stream entity or equivalently bounded binary stream.
   Limit metadata to 1 KiB and any transfer headers to 1 KiB. Reject conflicting
   lengths, redirects, encodings, compression, multipart, chunked bodies,
   partial ranges, unsolicited URLs, extra data and EOF before exact length.
   Authorise every reconnect anew. Start with a 5 s trigger window per
   connection, 15 s TLS deadline, 10 s without authenticated progress,
   5 min total transaction including readback and a 60 s verification sublimit.
   Enforce absolute and idle limits using monotonic time, not per-byte restarts.
   Refuse impractical throughput before committing. No resumption initially.
4. **Write.** Buffer the first sector and check ESP header and descriptor
   before erasing anything in the other slot. Keep its first sector invalid
   while streaming the remainder. With only one sector buffer, retain the
   first **header word** separately and write the rest of sector zero after
   erasure, leaving that word erased. Stream the rest in order. Hash original
   bytes including the saved word exactly once. No full-image RAM or staging
   filesystem. Erase each required sector just before use, program subchunks,
   flush and check each result, yield and recheck power. Keep the old slot,
   selection and shared data safe. For the first implementation require a
   word-aligned app, no padding outside the signed length except erased tail.
   Verify the complete stream against the manifest before writing the saved
   word. The spare can become bootable at this point. Abort never changes
   selection. If stopped after the header write but before selection, treat
   it as an unselected image, not authorised to run.
5. **Verify flash.** Re-read actual bytes from zero through signed length into
   the reusable buffer, independently stream SHA-256 and compare with manifest.
   Verify segment checksums, appended ESP validation digest, descriptor and
   version again. Keep authenticated results private. Require a matching signed
   policy, unchanged current slot, power and clean flash status before commit.
   Fail closed after any write uncertainty. No automatic metadata repair or
   repeated erase after a radio, TLS, power or timing error.
6. **Select, restart, decide.** Follow the selection protocol above. When
   writing NEW begins, stop accepting cancellations. Flush a bounded reply,
   release sockets and reset through a tested HAL/ROM full-system reset path.
   The trial reports its measured identity to the waiting Mac, performs the
   bounded checks and confirms itself. The Mac then checks the journal-backed
   final outcome. Never automatically confirm from a network request alone.

### Progress, restart and discovery

A future proposed CLI interaction, **not executable in this checkout**, is
`./scripts/deploy-ota.sh --device garage --release v0.3.1`. A known v0.3.0
bridge must already be commissioned. Verify the old hash and advertised slot
before asking to install. Example phase names are discover, authorise, receive,
readback, reboot, trial, confirmed, rolled-back and unknown. A read-only
authenticated query after a Mac restart uses a fresh challenge, never a replay
of the update trigger. The old and new apps must support the same management
protocol across at least the last confirmed release. Keep previous status and
error in a bounded journal for later diagnosis if the Mac loses contact.

## Failure matrix

| Fault or interruption | Device action and recovery | Operator evidence |
|---|---|---|
| Unknown sender, stale nonce, invalid manifest signature, replay, downgrade | Refuse before flash activity. Expire the session, throttle requests. | Authentication or policy failure. Do not disclose validation internals to strangers. |
| Wrong chip, hardware, profile, layout, wrong loader, size overflow, ELF or merged USB image | Reject before erase, independently check on both ends. No remote map change. | Compare signed inventory and board profile via authenticated inspection. |
| Missing module, battery not known good, on battery, supply fluctuates | Refuse start. In progress stop at next safe boundary. No selection. | Restore stable USB and commissioned hardware first. |
| Truncated request, hung Mac, TCP loss, station deassociation or DHCP change | Deadline, close, abandon spare, release RAM and keep normal reconnect tasks. No writes to active app. | New session from byte zero. No automatic retry. |
| USB pulled or battery exhausted during upload | Reset or stop immediately. Previous confirmed app remains selected before commit. No reliance on the battery for atomicity. | Reconnect stable power, inspect running slot and journal. |
| Malformed firmware, invalid hash/signature, corrupt readback, flash error | No NEW record. Quarantine spare, prevent execution via startup guard. Repeated verify failures require bench inspection. | Compare private artifact, flash identity and failure offset only. |
| Interrupt staging journal or otadata writes, reset before receipt | Keep last durable journal and prior VALID. Re-evaluate CRC, state, sequence, actual slot and transaction. If NEW committed, trial may run. Unknown selection blocks more updates. | Query after reset. Never blindly repeat commit or erase both records. |
| Unbootable or wrong descriptor, early crash, blocked initialisation, panic or hung executor | Loader validates and falls back on bad image. Independent watchdog resets failed pending app. Loader aborts pending on reset. | Identify previous confirmed build and reset cause, mark attempt failed. |
| Essential tasks dead, LCD failure, invalid SPI identity or boot state | Decline confirmation, reset within trial deadline. Existing confirmed firmware still serves independent diagnostics on a radio fault. | Check previous build and underlying board. No RF activity. |
| Wi-Fi absent or Mac unreachable during trial | Local checks continue to bounded deadline, then conservative fallback. Old build resumes normal reconnect without rebooting on network absence. | If neither can be reached, outcome unknown. Restore LAN and inspect. |
| Repeated confirmed crashes, failed fallback, lost provisioning, both slots damaged or table/loader corruption | Boot guard chooses a single allowed verified fallback if available. Otherwise cease automatic attempts, avoid uncontrolled operation, require serial rescue. | Do not infer rollback merely from silence. Use the recovery kit. |
| Flash stalls, memory exhaustion or power failure during trial/confirmation | Watchdog and last confirmed sector are independent defences. Enter maintenance lockout for unexplained states. Confirmation may already be durable. | Check actual version, previous hash, trial state and measured margins on USB. |

## One-time USB migration and emergency return

**Proposed future bench procedure only.** The unit's 16 MiB configuration
is corroborated by project settings, not a new interrogation. No physical
operation took place. For future bench work, check antenna seating, leave the
card slot empty and retain the existing switch configuration. No switch or rail
changes are proposed.

1. Obtain approval for a **destructive whole-device migration** and downtime.
   Keep the device out of the garage. Verify the serial port by unplug/replug,
   stable USB power, pack enabled, board identity, flash JEDEC and capacity,
   chip revision and security state including download access. Record current
   boot logs and table. Stop if protections or layout differ. Do not burn fuses.
2. Using the pinned CLI's read-flash facility, read 0 through 0x1000000 twice
   in serial download mode and compare privately. Save encrypted off-repo
   copies, a verified private v0.2.0 rescue set, board specifics and wiring,
   trust material and the steps to return to the original table. Check the
   diagnostic ports and USB serial driver on a second Mac if available.
   Do not assume an old generic dump belongs to the unit.
3. Build and archive a migration kit with USB loader, table binary/MD5, initial
   boot-selection records, provision and signed journal bootstrap, known-good
   OTA-capable A and checksums. Check actual header after espflash settings.
   Run the IDF partition generator and espflash partition-table round trip and
   compare binary sectors. Include a known-good candidate B only when separately
   versioned and qualified. Start with erased B. No v0.2.0 updater exists.
4. Hold ROM download mode during **all** writes. Under controlled power, erase
   reviewed ranges or use a deliberate complete re-provision after backup.
   Account for old factory bytes across the new otadata, journal, both slots
   and reserved tail. Restore only understood compatible data. Use pinned
   espflash write-bin / erase-region with explicit non-overlapping offsets
   and no reset between operations, or a verified merged USB migration image
   including **all** initial data records. A normal espflash merge with a CSV
   and ELF does not by itself provision journal, keys or VALID metadata.
   Never assume factory is a valid target under HT-AB1. Confirm readback of
   loader 0x1000, table 0x8000, metadata 0x10000, provision and A 0x20000.
   Verify B is erased. Reset only after complete verification. A power cut
   during this operation can require ROM recovery. There is no A/B protection
   for the loader or table itself.
5. Confirm UART handoff, exact booted A MMU and VALID selection, independently
   compare flashed app digest, Flash capacity, reset reason, watchdog, HTTP,
   battery and UI. Prove B by an approved bench trial and A again by another
   distinct later build. Test the new loader with high offsets, power removal,
   fallback, stack stress and crypto before leaving USB access.
6. **USB rescue:** disconnect any conflicting monitor, power safely, use the
   board's UART0 auto-download circuit or documented EN/GPIO0 strap procedure
   to enter ROM download mode. Inspect rather than relying on either app.
   Verify correct MAC/identity, chip and security posture. Use the private
   known-good HT-AB1 kit to restore coherent loader/table/apps/selection and
   matching keys and journal, verify by readback, then supervised reset and
   re-test. If abandoning OTA, restore the original device's entire verified
   v0.2.0 backup at zero by USB under the same security conditions. This
   reinstates the old factory-only arrangement and old credentials. Rotate if
   needed. Never expose a serial service remotely. A physically failed chip,
   locked download path or mismatched security scheme needs specialist repair
   or replacement, not repeated blind writes.

## Delivery sequence and owner review

The first network transport is deliberately deferred until independent
serial rollback works. For 3C use a trial that must roll back under outage
and a positive supervised bench validation with a local witness. Do not ship
a test-only unconditional confirm. The initial A is the physically commissioned
VALID baseline. B is a separate changed build. The finished network path must
meet the full local and Mac checks before installation.

### Suggested application boundaries for review

- **Boot supervisor** owns reset history, watchdog, bounded trial, health
  evidence and the single confirmation decision. Feed on forward progress
  during hashing and startup. Existing main currently awaits the display loop
  indefinitely, so independent task progress must be observable before that
  await. The Wi-Fi and HTTP tasks, local button handling, diagnostic snapshot
  and power monitor keep their ordinary responsibilities.
- **Flash owner** holds the unique peripheral, region rights, sequence
  decoder and journal. One issuer, no public erase or confirm method. Model
  transactions on host byte arrays before touching flash.
- **Maintenance service** admits one authenticated session and moves a small
  buffer between the network and writer. It cannot choose boot addresses or
  sign a manifest. Existing port 80 remains read-only. Report private status
  over the new authenticated protocol, not a credential-bearing debug page.
- **Mac controller** authorises, packages, hosts transiently and validates
  postboot identity. The offline signing key is distinct from the session key.
  Preserve a manual bench procedure if the Mac tool is lost.

Documentation only here. The existing [roadmap](../README.md#roadmap) places
authenticated local OTA, validation, rollback and recovery before any active
RF work. These are recommended work packages, not authorisation to proceed.

| Step | Scope and exit evidence |
|---|---|
| 3B | Resolve owner decisions, inventory the actual board by approved read-only USB, select a pinned loader and HAL-compatible watchdog strategy. Build host table/metadata test vectors and inspect IDF boot order. Review exact map, RAM budget, key custody and rescue plan. No erase until a separate migration review. |
| 3C | First changed v0.3.0 bench firmware: watchdog and slot identity, offline journal, pinned rollback loader and reviewed USB provisioning on a spare or retrievable unit. Prove A boots, B boots as a separate version and panic/hang fallback works with network disabled. Do not enable an upload listener yet. |
| 3D | Validate locally signed app-only packaging, manifests, parser boundaries, journal replay rules, inactive aligned flash and interrupted readback under full Wi-Fi load. Run a RAM/entropy/TLS feasibility spike before funding the rest. No unauthorised install path, even for development. |
| 3E | Implement the authenticated local client, private Mac deployment workflow, throttling, power gate and bounded streaming. Negative tests for impersonation, replay and loss. Still use a bench installation. |
| 3F | Integrate trial health, authenticated receipts and recovery. Exercise the full matrix below. Review flash wear, compatibility, visibility and measured power. Resolve blockers and approve garage installation separately. |

A label such as 3C is a work step, not permission to reuse a patch number.
If feasibility in 3B requires delivering any new firmware, its first number
is 0.3.0 and subsequent physical builds must advance from there.

### Physical qualification before garage installation

- Start with model tests for partition math, every boundary and integer
  overflow, exact ESP parsing, signature vectors, TLS identity and every CRC
  and state combination, including erased, duplicate, single invalid, legacy,
  maximum and wrap. Compare both directions to pinned IDF fixtures. Corrupt
  only test media. Preserve all existing tests and release gates.
- Rehearse USB restore, then perform at least ten alternating A/B installs.
  Include first erased B, normal confirm, invalid headers, incompatible board,
  bad signature, wrong device, untrusted TLS, stale nonce, downgrade, wrong
  size, slow peer, interrupted HTTP response, forged plain success and no
  concurrent second transaction. Show rejected sessions do not erase a slot.
  Record hashes of the running slot before and after staging. Do not log secrets.
- Inject resets during each sector phase, journal rotation, NEW, pending,
  confirmation and rollback using expendable hardware with a verified recovery
  path. USB removal alone is not a full power cut with the pack attached.
  Test actual brownout and cold loss using a supervised fixture. Require one
  known-good recoverable build after interruption. Include pre-main hang,
  panic loop, watchdog loss, heap exhaustion, dead display, MCU-only reset with
  radio powered, temporary and prolonged AP outages, DHCP failures and Mac loss.
  Confirm reset cause and no repeated unconfirmed boot. Trial failures must
  restore remote management without a cable under healthy power and LAN.
- During transfer time every blocking flash section, RAM peak, missed callbacks,
  uptime progression and HTTP latency. Exercise A/B/C on both pages and wake
  while dark. Check diagnostics backlight transitions after 30 s, page and
  battery formatting, speaker, DHCP retry, all three GETs and idle P00 V14 S01
  after reset. Repeat under weak garage Wi-Fi. Verify no new CC1101 activity.
- Run a long soak on the chosen power supply including reconnections, owner
  recovery rehearsal and final mains measurements. Record exact build hashes,
  reset events, watchdog cause, boot slot and heap privately. Reject missed
  acceptance gates and retain USB access until explicitly accepted.

### Decisions needed before Step 3B

1. Accept the single USB repartition and independent rollback bootloader
   build, HT-AB1, no factory rescue, physical retrieval plan and spare-board
   budget? Is a bootloader extension acceptable if fault testing demands it?
2. Approve a Mac-initiated, device-pull architecture, local management subnet
   and stable address for the Mac? Confirm the garage has LAN coverage,
   the commissioning host can remain online until confirmation and the
   120-second trial policy is acceptable during an AP outage.
3. Choose key custodian, backup and rotation arrangements, signed manifests,
   device-specific credentials and software-only physical threat boundary.
   Retain embedded Wi-Fi for the first migration or separately scope migration
   to device-specific persistent storage? No irreversible security settings.
4. Approve strict external-power and battery gates, watchdog ownership,
   fallback and garage go/no-go criteria. Confirm whether failure of an
   optional diagnostic such as an absent idle module should block validation.
5. Confirm patch numbering, private artifact retention and the owner available
   for supervised USB commissioning and recovery tests.

**Stop here for review.** No Step 3B changes, toolchain updates or board
operations are part of this investigation.

## Evidence and limits for the next review

The published references below are cross-checks, not a new dependency list.
Use the locked local sources for exact feature behaviour. Record new loader
and transport revisions with their own acceptance results. The ESP-IDF
references describe loader contracts and silicon constraints. They do not
authorise calling C application services in this firmware.

| Question | Evidence and follow-up |
|---|---|
| Flash map and boot headers | [Espressif table guide](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-guides/partition-tables.html), [ESP application image](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/app_image_format.html), [espflash 4.7.0 source](https://docs.rs/crate/espflash/4.7.0/source/src/cli/mod.rs). Compare map against readback and matching build artifacts, not the serial device name. |
| Boot states and selection | [OTA reference](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/ota.html), [bootloader](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-guides/bootloader.html), [installed Rust library](https://docs.rs/crate/esp-bootloader-esp-idf/0.7.0/source/src/ota.rs). Qualification must pin the actual compiled bootloader, including its config, ROM calls and CRC convention. |
| Signature and transport | [Firmware update architecture RFC 9019](https://www.rfc-editor.org/rfc/rfc9019.html), [TLS 1.3](https://www.rfc-editor.org/rfc/rfc8446.html), [EdDSA](https://www.rfc-editor.org/rfc/rfc8032.html). Require maintained implementations with independent test vectors. No accepted crypto library or proof of timing on this board yet. |
| Chip security | [Flash encryption](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/security/flash-encryption.html) and [Secure Boot V2](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/security/secure-boot-v2.html). Classic ESP32 V2 support depends on silicon revision. Inspect protection state before migration and stop if the planned plaintext recovery path is not appropriate. |

### What “verified” must mean in 3B

- Freeze a loader revision, configuration, partition generator and parser tests.
  For each virtual-to-physical mapping compare the IDF boot log and MMU-derived
  address with the table, journal and running binary. Explicitly block v0.2.0
  factory-only, unknown flash capacity, missing mapping, table checksum failure
  and old bootloader. Do not treat the loader hash in a remote request as
  evidence. Measure the local bootloader and partition sector against the USB
  commissioning record. Match both before any erase.
- Check the ESP32 flash probes with erased spare media, not the only working
  image. The HAL's default protected operation can stall the other core. Measure
  interrupt and net stack gaps alongside CRC, version and recovery tests.
  A scratch test and power-cut tests require separate permission and expendable
  storage. A watchdog feeding demonstration must include a deliberately frozen
  main executor while other tasks remain live.
- Test uninitialised selection from blank flash, one corrupt sector and two
  invalid records against the actual IDF build. Read both sectors independently
  using a reviewed decoder. Avoid interpreting arbitrary on-flash bits as a Rust
  enum. Treat a valid record with an unrecognised state as ambiguous. Keep
  update commands disabled for older v0.2.0 deployments, unverified table or
  unrecognised record variants.
- The trust root for this proposal is the USB-installed application and its
  confirmed fallback. Use signed release checks in every updater and require
  unmodified service tools. Neither the IDF image checksum nor a booted app's
  self-report can establish security against a compromised loader. With physical
  access the owner must be able to recover without an online account.
