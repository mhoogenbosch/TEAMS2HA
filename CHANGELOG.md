# Changelog

All notable changes to this fork ([mhoogenbosch/TEAMS2HA](https://github.com/mhoogenbosch/TEAMS2HA)) are documented here.
The format is loosely based on [Keep a Changelog](https://keepachangelog.com/). Original app by [jimmyeao](https://github.com/jimmyeao/TEAMS2HA).

## [Unreleased — v1.5.35]
### Fixed
- **Teams status no longer shows "Unknown" after the app restarts** (for example after an auto-update)
  while your status has not changed. Teams only writes your status to its log when it changes, so the
  current log often has none; the app now takes it from the newest of up to ten older Teams logs.
  Ported from upstream jimmyeao/TEAMS2HA#186. (NL: na een herstart van de app toont de Teams-status
  niet meer "Unknown" tot je status verandert; de app leest hem dan uit een ouder Teams-log.)
### Changed
- **A release that moves Tauri to a new minor version is now published as a pre-release** and is not
  offered by the auto-updater until it has been started on one machine: closing the "Start test" issue
  as completed promotes it. Tauri minors are the updates that change behaviour most often. (NL: een
  release met een nieuwe Tauri-minor komt eerst als pre-release; na een geslaagde starttest gaat hij
  naar iedereen.)
- **Security fixes Dependabot does not see are now picked up automatically.** A nightly lock sync
  updates crates with a RustSec advisory as far as their version requirements allow, and keeps the npm
  and Rust sides of Tauri on the same minor version, so neither blocks a release any more.

## [v1.5.34] — 2026-12-07 (dependency updates, now bundled)
### Changed
- **Dependency updates now ship as one bundled release every four weeks** instead of one release per
  Dependabot group, which gave five releases in two weeks (v1.5.29 to v1.5.33). Security updates are
  still released right away. Every release is a new unsigned binary that Microsoft Defender can quarantine
  as a false positive, and on a laptop without admin rights the user cannot restore it, so fewer releases
  means fewer chances of that. (NL: dependency-updates komen nu gebundeld, eens per vier weken;
  beveiligingsupdates blijven direct.)
### Dependencies
- Bump the cargo-minor-patch group across 1 directory with 2 updates (#100)
- Bump the tauri crates to 2.13 in /tauri/src-tauri (#105)
- Bump cookie, serde_json and url in /tauri/src-tauri (#104)
- Bump cross-spawn from 7.0.6 to 7.1.2 in /tauri (#103)
- Bump the npm-minor-patch group in /tauri with 6 updates (#102)
- Bump vite in /tauri in the npm-minor-patch group (#99)

## [v1.5.33] — 2026-11-23 (dependency updates)
### Dependencies
- Bump the npm-minor-patch group in /tauri with 3 updates (#95)

## [v1.5.32] — 2026-11-16 (dependency updates)
### Dependencies
- Bump the cargo-minor-patch group (#93)

## [v1.5.31] — 2026-11-16 (dependency updates)
### Dependencies
- Bump the npm-minor-patch group in /tauri with 3 updates (#92)

## [v1.5.30] — 2026-11-09 (dependency updates)
### Dependencies
- Bump the npm-minor-patch group in /tauri with 4 updates (#90)

## [v1.5.29] — 2026-11-09 (dependency updates)
### Dependencies
- Bump log in /tauri/src-tauri in the cargo-minor-patch group (#91)

## [v1.5.28] — 2026-11-05 (call detection without the registry, and a Dutch Teams UI)
### Fixed
- **A call is now detected from Teams' microphone use, also when the app starts in the middle of one.**
  Windows' privacy registry flag, the mic-in-use signal so far, can go dead: on Windows 11 26H2 (build 26300)
  Windows wrote no microphone or camera usage for any app after 2026-08-07, which left Teams' log as the
  only start signal. The app now also reads whether one of Teams' capture sessions is active, and either
  source counts. Measured over a day of real calls: active within 3 s of joining, inactive within 3 s of
  hanging up, still active while muted, inactive between calls. It is a live reading, so a call that is
  already running when the app (re)starts is picked up too. Today an auto-update restarted the app mid-call
  and `isinmeeting` stayed off for the last five minutes of it. (NL: de app ziet een call nu ook aan het
  microfoongebruik van Teams, ook als hij midden in een call opstart.)
  - Ending is unchanged: the meeting ends on the log's end line, or when the microphone is released while
    the log has no call open.
  - Teams sometimes captures shortly before the call is joined (once 39 s, most likely the pre-join
    screen's level meter), so the meeting can start that much earlier.
- **Mute and camera state now work with a Dutch Teams UI.** The mic and camera buttons are found by their
  AutomationId (`microphone-button`, `video-button`), which is the same in every language, instead of by
  an English name. Their names are recognised in English and Dutch: `Microfoon dempen` /
  `Microfoon niet meer dempen`, `Camera uitschakelen` / `Camera inschakelen`. With a Dutch UI neither
  reading had ever worked, so `ismuted` did not follow Teams' own mute button and `isvideoon` had not
  been on since July. Finding the buttons by id also keeps the notification button "Deze meldingen dempen"
  (AutomationId `mute_button`) from being read as the mic button. A button name that is not recognised is
  logged once, so another language can be added from that log line. (NL: dempen en camera werken nu ook
  met Teams in het Nederlands.)

## [v1.5.27] — 2026-11-05 (a meeting join Teams loses track of is now still a meeting)
### Fixed
- **A meeting you join is now a meeting even when Teams loses the call on the outgoing side.** Joining a
  meeting logged `requestStartCall` for one call id and then `ReportOutgoingCallConnected` for a different
  id that Teams' own coordinator did not know (`<ERR> reportOutgoingCallConnected called, call does not
  exist, unexpected callId`). No `NotifyCallActive` followed, so `isinmeeting` stayed off for the whole
  meeting and the office speaker was never turned down. `ReportOutgoingCallConnected` is now a call-active
  marker alongside `NotifyCallActive`, `reportCallActive` and `reportCallAccepted`. (NL: join je een
  meeting en raakt Teams die intern kwijt, dan ziet de app het nu alsnog als meeting.)
  - Same class as v1.5.6, which covered the incoming side (`reportCallAccepted`). Observed 2026-11-05; the
    call ended half an hour later with `reportCallEnded` for the connected id, which already counts as an
    end-line.
  - Safe as a start marker: in 47 Teams logs (2026-10-07 to 2026-11-05) every other
    `ReportOutgoingCallConnected` was followed by `NotifyCallActive` for the same id, so on a healthy join it
    starts the meeting a moment earlier and the active line becomes a no-op.
  - `requestStartCall` is deliberately not a marker: that id is not the one that connected, and it never
    ends (Teams puts it on hold when the next call starts). Two tests with the verbatim lines pin both cases.

## [v1.5.26] — 2026-11-02 (dependency updates)
### Dependencies
- Bump the cargo-minor-patch group across 1 directory with 4 updates (#86)

## [v1.5.25] — 2026-11-02 (security + dependency updates)
### Security
- **rustls-webpki 0.103.15 → 0.103.16** and **webpki-root-certs 1.0.9 → 1.0.11** (RUSTSEC-2026-0382,
  -0383): certificate paths through the distrusted emSign intermediates, whose private keys are public,
  are now rejected and the emSign ECC root is gone from the bundled roots. This covers MQTT over TLS/WSS
  and the updater's HTTPS. The old rustls-webpki 0.102.8 copy that rumqttc pins is only used for its
  error type, so `cargo audit` ignores RUSTSEC-2026-0382 for that copy.
- **tauri-plugin-updater 2.14.0 → 2.14.1**, which moves zip from 4.6.1 to 9.2.2 (RUSTSEC-2026-0429 and
  GHSA-m665-v7pm-7grj, plus the earlier RUSTSEC-2026-0367/0368/0369, which are no longer ignored). The
  updater checks an update's signature before it unpacks anything, so none of these was reachable
  without our signing key.

## [v1.5.24] — 2026-11-02 (dependency updates)
### Dependencies
- Bump @tauri-apps/plugin-updater (#81)

## [v1.5.23] — 2026-10-26 (dependency updates)
### Dependencies
- Bump the npm-minor-patch group in /tauri with 3 updates (#78)

## [v1.5.22] — 2026-10-19 (security + dependency updates)
### Security
- **rustls 0.23.45 → 0.23.46** (RUSTSEC-2026-0346, -0347, -0348, -0349: TLS secrets in `Debug` output,
  data sent after an ECH rejection, unbounded Brotli certificate decompression, and a ServerHello
  downgrade to classical key exchange). rustls is used for MQTT over TLS/WSS and the updater's HTTPS.
- `cargo audit` now ignores RUSTSEC-2026-0367/0368/0369 (zip 4.6.1 via tauri-plugin-updater): Unix-only
  extraction issues that do not apply to this Windows build, which only unpacks its own signed updates.
### Dependencies
- Bump the cargo-minor-patch group across 1 directory with 7 updates (#73)

## [v1.5.21] — 2026-10-19 (dependency updates) — not released
### Dependencies
- Bump the npm-minor-patch group in /tauri with 6 updates (#72)

The build failed: #72 moved `@tauri-apps/plugin-updater` to 2.14.0 while the matching Rust crate
(`tauri-plugin-updater`, in #73) was still on 2.13.2, and Tauri refuses mismatched minor versions.
#73 was held back by the rustls/zip advisories above. These changes ship in v1.5.22.

## [v1.5.20] — 2026-10-12 (dependency updates)
### Dependencies
- Bump the cargo-minor-patch group (#69)

## [v1.5.19] — 2026-10-11 (dependency updates)
### Dependencies
- Bump source-map-js from 1.2.1 to 1.2.2 in /tauri (#66)
- Bump brace-expansion from 5.0.7 to 5.0.12 in /tauri (#62)

## [v1.5.18] — 2026-10-08 (process priority)
### Fixed
- **The app could run at below-normal priority and stall under load.** Task Scheduler starts
  tasks at priority 7 (`BELOW_NORMAL_PRIORITY_CLASS`) unless told otherwise, and that class is
  inherited: the watchdog task launched the app via wscript -> powershell -> teams2ha, and the
  NSIS auto-update relaunch inherited it again. On a memory-starved laptop (16 GB, ~1 GB free,
  the process mostly paged out) the app was not scheduled for ~60 s during a Teams call: no MQTT
  keepalive went out, the broker published the Last Will and Home Assistant saw every entity
  `unavailable` for 22 s mid-meeting — enough to trip "laptop off" automations. The app now
  raises its own priority class to `NORMAL_PRIORITY_CLASS` at startup when it finds itself at
  below-normal or idle (logged at info); a higher class is left alone. Also set `<Priority>4</Priority>`
  on the watchdog task if you use one.

## [v1.5.17] — 2026-10-07 (MQTT over WSS)
### Fixed
- **MQTT over WebSockets + TLS (WSS) could not connect.** The WSS path in rumqttc only accepts a
  rustls-backed `TlsConfiguration`, but the app passed it the native-tls one (or the native-tls
  permissive config with "Ignore certificate errors"). WSS now gets a rustls config — the platform
  default, or a no-verify verifier when certificate errors are ignored (logged as a warning) — and
  the ring crypto provider is installed if none is set. With WebSockets on, the broker address is
  normalised to `ws[s]://host:port/mqtt` (scheme, port and path added when missing; a pasted
  `user@`/scheme prefix is stripped). Plain TCP and TLS-over-TCP are unchanged. Port of upstream
  [jimmyeao#132](https://github.com/jimmyeao/TEAMS2HA/pull/132), including its unit tests.

## [v1.5.16] — 2026-10-05 (dependency updates)
### Dependencies
- Bump the cargo-minor-patch group (#60)

## [v1.5.15] — 2026-10-05 (dependency updates)
### Dependencies
- Bump the npm-minor-patch group in /tauri with 7 updates (#59)

## [v1.5.14] — 2026-09-28 (dependency updates)
### Dependencies
- Bump the cargo-minor-patch group (#56)

## [v1.5.13] — 2026-09-28 (dependency updates)
### Dependencies
- Bump the npm-minor-patch group in /tauri with 4 updates (#55)

## [v1.5.12] — 2026-09-14 (dependency updates)
### Dependencies
- Bump the npm-minor-patch group in /tauri with 4 updates (#52)

## [v1.5.12] — 2026-09-22 (security: rustls)
### Security
- **rustls 0.23.41 → 0.23.45** (with rustls-webpki and aws-lc-rs/-sys bumps): fixes
  [RUSTSEC-2026-0285](https://rustsec.org/advisories/RUSTSEC-2026-0285) — TLS 1.3 handshake messages
  incorrectly accepted across encryption level boundaries (severity 5.3, medium). Relevant here because
  the MQTT-over-WSS connection runs on rustls. Lockfile-only change; flagged by the scheduled Rust
  Security Audit on 2026-09-21.

## [v1.5.11] — 2026-09-07 (dependency updates)
### Dependencies
- Bump the npm-minor-patch group in /tauri with 4 updates (#48)
- Bump the cargo-minor-patch group (#49)

## [v1.5.10] — 2026-09-01 (one tray icon after an auto-update)
### Fixed
- **Duplicate tray icons after an auto-update.** On Windows the updater exits the app and the NSIS
  installer relaunches it by itself; our `relaunch()` after `downloadAndInstall()` raced a second
  instance — two processes, two tray icons. The app now registers a **single-instance guard** (a second
  launch exits silently, deliberately without surfacing the window) and only calls `relaunch()` on
  non-Windows. (NL: dubbele tray-iconen na een update; tweede instantie stopt nu stil vanzelf.)

## [v1.5.9] — 2026-08-31 (an available update surfaces the window once, not every hour)
### Fixed
- **The window kept popping to the foreground while an update was pending.** The hourly update check —
  and its catch-up tick right after a resume from standby — called `show()`/`setFocus()` on *every* check
  that found an update, so closing the window with X only helped until the next check or wake. The window
  is now surfaced at most **once per offered version**; the update stays visible in the updater card and
  the check keeps running, it just stops demanding attention. A newer version notifies once again. (NL: het
  venster sprong bij elke uurlijkse check en elke standby-wake naar de voorgrond zolang er een update
  klaarstond; nu nog één keer per aangeboden versie.)

## [v1.5.8] — 2026-08-31 (dependency updates)
### Dependencies
- Bump log in /tauri/src-tauri in the cargo-minor-patch group (#43)

## [v1.5.7] — 2026-08-31 (dependency updates)
### Dependencies
- Bump eslint in /tauri in the npm-minor-patch group (#42)

## [v1.5.6] — 2026-08-25 (a call Teams loses track of is now still a meeting)
### Fixed
- **A call that Teams loses inside its own VoIP coordinator now registers as a meeting.** Teams can drop a
  call from its own call tracker and then never write the `NotifyCall*` pair for it at all — which is the
  only pair `log_watcher` watched, so such a call produced no meeting at all: `isinmeeting` stayed off for
  its whole duration, and everything downstream (turning the office speaker down) never fired.
  `reportCallAccepted` is now trusted as a call-active marker alongside `NotifyCallActive` and
  `reportCallActive`. (NL: neemt Teams een gesprek aan maar raakt het intern kwijt, dan ziet de app het nu
  alsnog als meeting.)
  - Observed 2026-08-25 with two calls ringing at once. The accepted call logged `reportCallAccepted`, then
    `reportCallEnded` six minutes later, each followed by Teams' own
    `<ERR> … call does not exist, unexpected callId` — and no `reportIncomingCall`, no `NotifyCallActive`,
    no `NotifyCallEnded`. Teams appears to lose the second of two concurrent calls while the first one's
    incoming-report is still in flight.
  - Safe against the declined-call regression that motivated id tracking in v1.4.3: over a full day of
    calls, `reportCallAccepted` appears for every accepted call and never for the declined one, so a
    declined call still cannot start a meeting or end a running one. Three tests pin exactly that.
  - Where Teams is behaving, `reportCallAccepted` arrives just before `NotifyCallActive` for the same id.
    That makes the meeting start about a second earlier and turns the `NotifyCallActive` line into a no-op.
  - No change needed on the end side: `reportCallEnded` already matches on the `CallEnded` substring.

## [v1.5.5] — 2026-08-24 (camera state now comes from Teams itself)
### Changed
- **The camera sensor now reads Teams' own camera button instead of trusting the registry alone.**
  `isvideoon` came solely from the Windows Privacy Consent Store, which tracks *physical* camera use: a
  virtual-camera passthrough (OBS, NVIDIA Broadcast) sitting between the webcam and Teams does not
  reliably route through the Frame Server capability check that feeds the store, so `LastUsedTimeStop`
  can sit stuck while video is genuinely on. `uia_monitor` now reads the meeting toolbar's camera button
  (`Turn camera off` / `Turn camera on`) alongside the mute button it already read, and that reading wins
  whenever it is available; the registry stays as the fallback for before a meeting window exists. Ported
  from upstream ([jimmyeao/TEAMS2HA#115](https://github.com/jimmyeao/TEAMS2HA/pull/115) by
  @broadcasttechie), with one deliberate difference — see below. (NL: de camerasensor leest nu de
  cameraknop van Teams zelf; de registersleutel blijft alleen nog vangnet.)
  - Both buttons are searched in one tree walk and cached separately, so adding the camera costs no extra
    UIA traversal per poll.
  - A missing camera button reports "no reading" rather than "camera off", so the registry fallback takes
    over instead of the sensor dropping to off the moment the window disappears.
  - **Unlike upstream, a camera reading does not start a meeting.** Upstream sets `is_in_meeting` on the
    first camera event because macOS has no other start signal; on Windows the pre-join screen carries a
    camera button too, and nothing retracts that — both paths that clear `is_in_meeting` need a signal
    that never arrives for a call that was never joined. Given this app's history with a stuck
    `is_in_meeting`, the camera stays a state reading only; the mic key and the log watcher remain the
    two start signals.
  - Name-based, like mute: a Teams rename or a non-English UI simply yields no reading, and the registry
    fallback carries on as before.

## [v1.5.4] — 2026-08-24 (dependency updates)
### Dependencies
- Bump the npm-minor-patch group in /tauri with 2 updates (#38)

## [v1.5.3] — 2026-08-17 (fixes the startup crash in v1.5.0–v1.5.2)
### Fixed
- **The app starts again.** v1.5.0 introduced the day counters with their one-minute ticker built in Tauri's
  `setup` hook — which is synchronous, and `tokio::time::interval` panics when it is constructed outside a
  runtime: `there is no reactor running, must be called from the context of a Tokio 1.x runtime`. Every start
  of v1.5.0, v1.5.1 and v1.5.2 died there, and on a machine with the resume-watchdog installed that became a
  restart loop every three minutes. The ticker is now created inside the spawned task, where the runtime
  exists, and it no longer fires one tick per minute slept after a wake from suspend
  (`MissedTickBehavior::Delay`, as the other monitors already did). Found on hardware within the hour, since
  nothing about it is visible to `cargo check`, `cargo test` or clippy — the panic only happens at runtime.
  (NL: v1.5.0 t/m v1.5.2 startten niet; de meetingteller-ticker werd op de verkeerde plek aangemaakt.)

## [v1.5.2] — 2026-08-17 (dependency updates)
### Dependencies
- Bump tauri-apps/tauri-action from 0 to 1
- Bump actions/checkout from 4 to 7
- Bump actions/stale from 5 to 11 (#29)
- Bump actions/setup-node from 4 to 7 (#30)

## [v1.5.1] — 2026-08-17 (dependency updates)
### Dependencies
- Bump the npm-minor-patch group in /tauri with 6 updates (#26)

## [v1.5.0] — 2026-08-17 (meeting time also counts away from home)
### Added
- **Meeting time and meeting count are now accumulated in the app, so a day at the office counts too.**
  Home gating pauses MQTT off the home network, which means an office day published nothing at all: a
  Home Assistant helper measuring how long `isinmeeting` was `on` read that day as zero, while the OS
  monitors had known about every call all along. `meeting_stats.rs` keeps per-day totals in
  `meeting_stats.json` next to `settings.json` and publishes three new sensors — **Meeting Time Today**
  (`meetingtimetoday`, hours), **Meetings Today** (`meetingstoday`) and **Meeting Time This Week**
  (`meetingtimeweek`, hours, week starting Monday). Whatever was collected away from home is delivered
  on the next connection from home, backfilling the day. (NL: de meetingteller loopt nu ook door op
  kantoor; de bijgehouden tijd wordt bijgeschreven zodra de laptop weer op het thuisnetwerk zit.)
  - Time is credited between observations — every monitor event plus a 60-second tick — and a single step
    is capped at two ticks, so sleep, hibernate and "the process was not scheduled" cannot invent meeting
    time out of a gap. A meeting across midnight is split over both days.
  - The three counters are published **without** an `availability_topic`, deliberately unlike every other
    entity: those must go unavailable while the app is away (that is what stops a state from sticking on
    forever), but a counter has to hold its last value off the home network, or the dashboard reads
    "unknown" for the entire office day.
  - Totals survive restarts; the meeting state and the observation clock deliberately do not, since the
    gap between two runs of the app is not meeting time. 21 days are retained, "this week" needs 7.

### Fixed
- **A meeting no longer stays "on" for days because Teams rotated its log.** Teams writes 2 MB log files,
  which during a call means a new file every ~3½ minutes (35 rotations between 06:19 and 08:29 on 17-08),
  and the watcher seeked to the *end* of every file it opened — including a freshly rotated one. Rotation is
  noticed at the 5-second rescan, about 4 seconds after Teams creates the file, so at ~10 KB/s roughly 40 KB
  of log went unread each time. A `NotifyCallEnded` landing in that window is never seen and the call id
  stays active; because Teams survives hibernation (one process here ran from 07-08 to 17-08), nothing
  cleared it. `is_in_meeting` was pinned from 15-08 until Teams finally exited on 17-08 at 08:30, and Home
  Assistant's `history_stats` helpers counted the pin as meeting time: 8.5 hours of "meetings" measured at
  08:29 that morning. A rotated file is now read from byte 0, with the previous handle drained first; only
  the first file of a run still tails from the end, since that one predates the app and would otherwise be
  replayed as if it were happening now. (NL: door een gemiste end-regel bij logrotatie bleef de
  meeting-sensor dagen aan staan, en liep de meetingteller de hele nacht door.)
  - Two floors under that fix, not the fix itself: active calls are dropped on resume from suspend (a call
    does not survive a sleep, so whatever is still "active" is stale — the same clock-gap signal
    `registry_monitor` already uses), and a call still active after 12 hours without an end-line is dropped
    as stale with a warning in the log.
  - This is a third, independent cause of a stuck `is_in_meeting`, next to the missing `availability_topic`
    (fixed in v1.3.x) and the declined-incoming-call bug (v1.4.3/v1.4.4). It matters most for the counters
    above: they measure the same meeting state, so a pinned call would have inflated them just as badly.

## [v1.4.4] — 2026-07-30 (call-tracking field-test fix)
### Fixed
- **Duplicate `NotifyCallActive` lines no longer arm legacy mode.** The v1.4.3 field test showed Teams writes
  *three* NotifyCallActive lines per activation, and only the Hfp one carries the call id; the two id-less
  `CallInfo:` variants flipped the watcher into its legacy any-end-closes-the-call fallback, which would have
  re-opened the declined-incoming-call hole v1.4.3 was built to close. Id-less active-lines are now ignored
  while id-tracked calls exist (mirroring the end-side noise guard), and an id-bearing line supersedes a
  legacy arm from the same activation batch. (NL: de duplicaat-logregels van Teams zetten de fix niet
  langer buitenspel — gevonden bij de testcall na installatie van v1.4.3.)

## [v1.4.3] — 2026-07-30 (concurrent-call tracking)
### Fixed
- **A declined incoming call no longer ends the running meeting.** Teams runs calls concurrently: when someone
  calls you during a meeting, that ring is a second call, and declining (or missing) it writes `NotifyCallEnded`
  to the Teams log — which the log watcher treated as "the meeting is over", flipping `is_in_meeting` off and
  (via HA automations) restoring speaker volume mid-meeting. The watcher now tracks **call ids**: only a call
  that was actually seen active can end the call state, and only when the *last* active call is gone. Ends of
  never-active calls (declined/missed rings) and Teams' duplicate end-lines per call are ignored. If Teams'
  log format ever drops the ids, the watcher falls back to the old any-end-closes-the-call behaviour and
  logs a warning (EN: incident 2026-07-30 / NL: een geweigerde inkomende oproep tijdens een vergadering
  zette het volume niet meer terug — nu opgelost met callId-tracking).
- **Teams exiting mid-call clears the call state.** A crash or quit never writes end-lines for running calls;
  a stale call id would have pinned `is_in_meeting` on forever. The log watcher now watches the Teams process
  state and drops all tracked calls (publishing meeting-off) when Teams stops.

## [v1.4.2] — 2026-07-27 (upstream v1.3.4 sync)
Port of everything worthwhile from upstream v1.3.4 + master (jimmyeao). Upstream's release largely consists of
this fork's own PRs (#95–#99); the commits below are the genuinely new parts, cherry-picked with attribution.
### Fixed
- **Teams mute detection works again** (upstream `072fa14` + `758ecc9`). Fork v1.3.8's "no reading is not the
  same as muted" fix accidentally removed the only working mute signal: Teams' in-app mute is not observable as
  an audio flag — Teams *releasing its capture session* is precisely how mute is detected, so that inference is
  load-bearing and has been restored. On top of that, mute is now also read directly from the Teams window via
  **UI Automation** (`uia_monitor.rs`); the two sources are combined such that a merely-missing capture session
  can no longer override an explicit UIA reading. The fork's PID→process-name cache (perf fix from the v1.4.0
  review) moved to the shared `teams_proc` module so both monitors benefit.
- **Home detection now survives VPNs and docks** (upstream `ce7fa2e`). All `0.0.0.0/0` default-route gateways are
  enumerated instead of resolving the best route to a public IP — a Tailscale exit node or VPN installs `/1`
  split routes that hijacked "best route" and broke home detection on multi-homed machines.
### Changed
- **"Ignore Cert Errors" is back — and this time it actually works** (upstream `2a20369` + fork UI restore).
  The backend builds a permissive native-tls connector: self-signed/mismatched broker certificates are accepted
  *within* an encrypted TLS connection, which never downgrades to plaintext. The toggle reappears in the UI,
  only while TLS is enabled. (v1.4.0 had removed the toggle because the flag was a no-op at the time.)
- **The app finally shows the real Teams2HA icon** (upstream `3613b91`) — window, tray and executable carried
  the stock Tauri template icon since the Tauri port.
- Dependency locks synced with upstream: tokio 1.53, serde 1.0.229, serde_json 1.0.151, anyhow 1.0.104, vite 8.1.5.
### Not ported (deliberate)
- Upstream's window-layout rework and min-size (fork has its own v1.4.1 UI), the restored stock updater
  (fork has its own Updates card), the "unread messages" latch fix (fork removed that sensor entirely) and
  upstream's DPAPI implementation (fork shipped its own in v1.4.0).

## [v1.4.1] — 2026-07-20
### Changed
- **The header bar now shows only the technical preconditions; the observed Teams signals moved to the sensor strip.** Header: `MQTT: <status>` and `Teams: Running / Not running` (red when Teams is down — without it there is nothing to observe). Sensor strip: new `Meeting` and `Status` (presence) pills joined Mic / Camera / Mic (system). The presence pill is coloured after the Teams bullets: green Available, red Busy/DoNotDisturb, orange Away/BeRightBack.

## [v1.4.0] — 2026-07-19
### Breaking
- **`ismuted` and `isvideoon` are now binary sensors instead of switches.** Their command path died when Microsoft retired the Teams local API — in HA the toggles silently bounced back without doing anything. The old retained switch discovery configs and states are cleaned up automatically on the first connect, which removes the old `switch.…` entities from Home Assistant. **Action required:** update automations/dashboards that referenced `switch.…_is_muted` / `switch.…_is_video_on` to the new `binary_sensor` entities. The system-mic switch (`micsystemmuted`) is unaffected and remains genuinely controllable.
### Fixed
- **First-run migration could delete the app's own uninstall entry.** The ClickOnce cleanup matched any HKCU uninstall entry whose display name contains "teams2ha" — on a machine without an old ClickOnce install, the first match was the NSIS entry this very installer had just created, removing Teams2HA from Add/Remove Programs. The cleanup now only matches genuine ClickOnce entries (dfshim.dll uninstall command).
- **The app could freeze entirely while the broker was unreachable on the home network.** State publishes went into a bounded MQTT request queue that is not drained during the 5-second reconnect-retry sleep; once full, the awaited publish blocked the central event loop and, cascading, every monitor thread. All state/discovery publishes now use the non-blocking `try_publish`/`try_subscribe` (with a larger queue), so events keep flowing and a failed delivery is simply retried.
- **A failed state publish was cached as delivered.** `publish_state` logged individual publish errors but always reported success, so the "only cache after a successful publish" retry mechanism never actually retried — a mute/meeting flank could be lost for good if the broker hiccuped at the wrong moment. Publish failures now propagate and the state is re-sent on the next event or reconnect.
- **Presence transition lines could report the old status.** Log lines that name two statuses ("from Busy to Available") matched the first keyword in a fixed list instead of the most recent one. The parser now takes the status closest to the end of the line, with word-boundary matching (e.g. "Available" no longer matches inside "Unavailable").
### Security
- **The MQTT password is now encrypted at rest with Windows DPAPI** (user scope, `dpapi:<hex>` in settings.json) instead of stored in plain text. An existing plaintext password keeps working and is migrated automatically on the next settings save. The WPF app had this protection; it was lost in the Tauri rewrite.
- **The Run-at-boot registry value now quotes the executable path.** An unquoted path with spaces is the classic unquoted-path problem: broken autostart at best, binary planting at worst.
- **The "Ignore Cert Errors" toggle is removed from the UI.** The backend has ignored it since v1.3.8 (when it stopped silently downgrading TLS to plain TCP), so the toggle only suggested a capability that does not exist. TLS connections always verify the certificate.
- **A Content Security Policy is now set** for the app window (previously `null`). Defence in depth: broker-supplied strings end up in the UI, and a strict CSP limits what any future injection could do.
- **Toast payloads from MQTT are capped at 1 KB** before being handed to the Windows notification pipeline.
### Changed
- **Less idle CPU.** The Teams log *directory* is rescanned every 5 s instead of 4×/s (tailing the open log file stays at 250 ms), and the audio monitor caches PID→process-name lookups (flushed every minute) instead of calling OpenProcess/QueryFullProcessImageName for every audio session four times a second.
- **The window's MQTT status can no longer lie.** `get_mqtt_status` used to report "Connected" whenever a service object existed — also while the connection was down and retrying. Status now comes from a single store fed by the same events the UI receives (Connected / Disconnected / Paused (not home)).
- A settings save no longer triggers a gateway-ARP lookup in the home poller unless the configured home MAC actually changed (with auto-save, every theme flip used to).
- The gateway-MAC check during a settings save now has the same 10 s timeout the poller has; a hung SendARP (typical right after resume) no longer stalls saving.
- Internal: single `rebuild_mqtt` path shared by settings-save and home-arrival (was duplicated); the dead classic-Teams log fallback (`logs.txt`, retired 2024) is gone.

## [v1.3.14] — 2026-07-19
### Fixed
- **v1.3.13 rendered a blank window.** The auto-save code used `useRef` without importing it — a runtime `ReferenceError` that the vite build does not catch, crashing the entire UI on load (the MQTT bridge kept running). v1.3.13 installs must update to this version manually: the in-app updater lives in the UI that fails to render. ESLint (`no-undef`) now runs in CI so this class of error fails the build instead of shipping.
### Added
- The window title shows the running version ("Teams2HA v1.3.14").

## [v1.3.13] — 2026-07-19
### Changed
- **Settings auto-save.** The Save button is gone; changes persist automatically 1.5 s after the last edit, with a small "✓ Saved" indicator. The MQTT connection is only rebuilt when a connection-relevant field actually changed (address, port, credentials, prefix, TLS/WebSocket flags) — switching the theme no longer drops the broker session.

## [v1.3.12] — 2026-07-19
### Added
- **Controllable system-mic mute switch** (`Mic Muted (System)`): mutes the default communications microphone at the Windows level via the audio endpoint API, so it genuinely works from Home Assistant — unlike the Teams-session switches, which lost their command path when Microsoft retired the Teams local API. State is polled and stays in sync when you mute via Windows itself.
- **Session Locked binary sensor**: Windows lock/unlock events (WTS session notifications) as an at-desk signal for automations.
- **Toast notifications from Home Assistant**: a `notify` entity (MQTT discovery) per machine; `notify.send_message` shows the message as a Windows toast. Payload can be plain text or JSON with `title`/`message`.
- **Tray icon status dot**: red while in a meeting, orange while muted (system-wide, or Teams-muted during a call), with a matching tooltip.
- The sensor strip shows the system microphone state as a fourth pill.
### Changed
- Release notes are now composed automatically: the release body starts with the tag's section from this changelog, followed by the install instructions (moved to `.github/RELEASE_TEMPLATE.md`).

## [v1.3.11] — 2026-07-19
### Added
- **"System" theme option.** The light/dark toggle is now a three-way choice (System / Light / Dark). "System" follows the Windows app theme live — switching Windows between light and dark mode restyles the app immediately.

## [v1.3.10] — 2026-07-19
### Added
- **Sensor strip** below the status bar showing the individual signals the app publishes: microphone (on/muted), camera (on/off) and whether Teams is running — with the same colour coding as the status bar.
- **Release Notes button** in the Updates card. Opens the GitHub release page for the offered update (or, when up to date, the installed version) in the default browser, where the notes render properly — instead of the raw markdown the old `window.confirm()` prompt used to show.
### Fixed
- A scrollbar could still appear around the window itself (e.g. when the Updates card grows or wraps); window-level scrolling is now disabled entirely — the content area remains the only (invisible) scroller, and the updater row wraps cleanly now that it holds two buttons.

## [v1.3.9] — 2026-07-19
### Added
- **In-app Updates card** at the top of the window: shows the installed version and update status, with an explicit *Check for Updates* / *Install & Restart* button and a download progress bar. Replaces the `window.confirm()` prompt entirely.
- The update check now also runs **every hour**, not only at startup. When a background check finds an update, the window is brought up so it gets noticed.
### Fixed
- Applied review feedback from upstream PRs [#97](https://github.com/jimmyeao/TEAMS2HA/pull/97)/[#99](https://github.com/jimmyeao/TEAMS2HA/pull/99): single read-lock in `publish()`, and the mute-state cache is cleared when no Teams capture session exists so a new call's first reading always produces an event.
### Changed
- The main window no longer shows a scrollbar (content still scrolls); default window height increased to 780 px so everything fits.
- The legacy .NET/WPF app was removed from the repository (dormant, relied on the deprecated Teams local API; still available in git history and upstream).

## [v1.3.8] — 2026-07-19
### Fixed
- **Repaired the v1.3.7 regression.** v1.3.7 was accidentally built from a base without the fork features (home-network gating, availability/LWT, Modern Standby resume, close-to-tray, panic logging, `sw_version`). `master` is now synced with upstream (which merged those features via [PR #93](https://github.com/jimmyeao/TEAMS2HA/pull/93)) and carries the remaining fork commits, so this is the first release with **both** the auto-updater and all features. v1.3.7 is marked as a pre-release with a do-not-install warning.
- TLS transport selection: "Use TLS" combined with "ignore certificate errors" silently connected over **plain TCP**, and TLS + websockets produced `ws://` instead of `wss://`. TLS now always yields an encrypted transport; the unsupported cert-skip flag logs a warning.
- Updater prompt was fired in a hidden window (the app starts minimized to the tray), so an available update could never be confirmed. The window is now shown and focused first.
- Home detection: a crashed gateway-MAC lookup counted as "home" while a timed-out one counted as "not home"; both now resolve to "not home" (debounced as before).
- Mute detection: audio-API (COM) failures and "no Teams capture session" were both reported as *muted*, so a transient hiccup mid-call could produce a false mute flank. No reading now keeps the last known state.
### Changed
- State is published to MQTT only when it actually changed (a fresh connection still pushes the full state); the per-publish log line moved to debug level. Keeps `teams2ha.log` and the broker a lot quieter.
### Removed
- The `hasunreadmessages` binary sensor. Its heuristic matched practically every Teams log line, making the sensor meaningless; there is no reliable unread signal in the Teams logs. The retained discovery config is cleaned up automatically, removing the stale entity from Home Assistant.

## [v1.3.7] — 2026-07-19
### Added
- **Signed auto-updater.** The app now checks GitHub on startup for a newer signed release and can download, install and relaunch itself. Implemented with `tauri-plugin-updater` + `tauri-plugin-process`, a `plugins.updater` endpoint pointing at the release `latest.json`, an embedded minisign public key, and `createUpdaterArtifacts` in the build. Releases are signed in CI and now ship `latest.json` + `.sig` alongside the installers.
- Bilingual (EN + NL) release notes as the default release body.
### Fixed
- Correct updater capability `process:allow-restart` (an earlier attempt used the non-existent `process:allow-relaunch`, which failed the build).
### Changed
- Removed the Checkmarx workflow (it ran on a Windows runner but is a Linux-only container action, so it failed on every PR).
### Note
- Existing installs (which predate the updater) must install v1.3.7 manually once; every release after this updates automatically.

## [v1.3.6] — 2026-07-14
### Fixed
- Clear `is_in_meeting` on the log "call ended" signal, no longer gated on presence.

## [v1.3.5] — 2026-07-14
### Added
- Log panics to a file (the windowless app otherwise loses stderr), next to `settings.json`.

## [v1.3.4] — 2026-07-13
### Added
- Report `sw_version` in the MQTT discovery device block (previously showed a stale version from the old .NET install).

## [v1.3.3] — 2026-07-13
### Changed
- The window close button hides to the tray instead of quitting, keeping the MQTT bridge alive.

## [v1.3.2] — 2026-07-13
### Fixed
- Reconnect and refresh state after Modern Standby / sleep (resume detection via a clock gap in the gating poller); ARP lookup timeout hardened; presence defaults to "Unknown" to override stale retained state.

## [v1.3.1] — 2026-07-10
### Fixed
- Review follow-ups: run the ARP lookup off the async runtime (`spawn_blocking`); use a watch channel for settings instead of reloading per poll.

## [v1.3.0] — 2026-07-10
### Added
- First Rust/Tauri release of the fork.
- **Home-network gating** — connect to MQTT only when the default-gateway MAC matches the configured home network.
- **Availability / LWT** — every entity gets a retained Last Will availability topic, so entities go `unavailable` when the app is away/asleep/closed. This is the structural fix for a "sticky" `is_in_meeting` that would otherwise stay `on` forever.

---

### Earlier versions (1.0.x – 1.2.x)
These were the legacy **.NET / WPF** builds of Teams2HA (upstream). They relied on the Microsoft Teams local API, which Microsoft has since deprecated — the reason for the Rust/Tauri rewrite from v1.3.0 onward. The .NET source was removed from this fork after v1.3.7 (still available in the git history and upstream).

[v1.5.34]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.34
[v1.5.33]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.33
[v1.5.32]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.32
[v1.5.31]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.31
[v1.5.30]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.30
[v1.5.29]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.29
[v1.5.28]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.28
[v1.5.27]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.27
[v1.5.26]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.26
[v1.5.25]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.25
[v1.5.24]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.24
[v1.5.23]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.23
[v1.5.22]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.22
[v1.5.21]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.21
[v1.5.20]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.20
[v1.5.19]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.19
[v1.5.18]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.18
[v1.5.17]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.17
[v1.5.16]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.16
[v1.5.15]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.15
[v1.5.14]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.14
[v1.5.13]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.13
[v1.5.12]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.12
[v1.5.10]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.10
[v1.5.11]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.11
[v1.5.9]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.9
[v1.5.8]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.8
[v1.5.7]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.7
[v1.5.6]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.6
[v1.5.5]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.5
[v1.5.4]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.4
[v1.5.3]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.3
[v1.5.2]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.2
[v1.5.1]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.1
[v1.5.0]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.5.0
[v1.4.4]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.4.4
[v1.4.3]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.4.3
[v1.4.2]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.4.2
[v1.4.1]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.4.1
[v1.4.0]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.4.0
[v1.3.14]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.3.14
[v1.3.13]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.3.13
[v1.3.12]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.3.12
[v1.3.11]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.3.11
[v1.3.10]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.3.10
[v1.3.9]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.3.9
[v1.3.8]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.3.8
[v1.3.7]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.3.7
[v1.3.6]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.3.6
[v1.3.5]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.3.5
[v1.3.4]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.3.4
[v1.3.3]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.3.3
[v1.3.2]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.3.2
[v1.3.1]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.3.1
[v1.3.0]: https://github.com/mhoogenbosch/TEAMS2HA/releases/tag/v1.3.0
