use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, watch};
use tokio::time::{interval, MissedTickBehavior};

#[derive(Debug, Clone)]
// The shared "Changed" postfix is deliberate: it matches the other monitors'
// event enums and lib.rs match arms; renaming buys nothing but churn.
#[allow(clippy::enum_variant_names)]
pub enum LogEvent {
    MuteChanged(bool),
    MeetingChanged(bool),
    PresenceChanged(String),
}

/// Call-lifecycle bookkeeping keyed on Teams' own call ids.
///
/// Teams runs calls concurrently: an incoming call that rings during a meeting
/// is a second call, and declining (or missing) it logs `reportIncomingCall` +
/// `NotifyCallEnded` for that id — without ever logging `NotifyCallActive`.
/// The old boolean treated *any* end-line as "the meeting is over", so a
/// declined call ended the running meeting in HA (incident 2026-07-30).
/// Only ids that were seen active may close the call state, and only when the
/// last one is gone.
///
/// # Why `reportCallAccepted` counts as active
///
/// Teams can lose a call inside its own VoIP coordinator and then never write
/// the `NotifyCall*` pair for it at all. Observed 2026-08-25, when two calls
/// rang at once: the accepted one logged
///
/// ```text
/// reportCallAccepted for callId: a9ffc76c…
/// <ERR> reportCallAccepted called, call does not exist, unexpected callId: a9ffc76c…
/// ```
///
/// and, six minutes later, `reportCallEnded` with the same "call does not
/// exist" error — no `reportIncomingCall`, no `NotifyCallActive`, no
/// `NotifyCallEnded`. The meeting therefore never registered here, and nothing
/// downstream (in that case: turning the office speaker down) ever fired.
///
/// `reportCallAccepted` closes that gap and is safe as a start marker for the
/// reason the declined-call fix needs: across a full day of calls it appears
/// for every *accepted* call and never for the declined one. Where Teams is
/// behaving it arrives just before `NotifyCallActive`, which makes the start a
/// second earlier and the second line a no-op. The end side needs no change:
/// `reportCallEnded` already matches on the `CallEnded` substring.
///
/// # Why `ReportOutgoingCallConnected` counts as active
///
/// The same loss happens on the outgoing side, where joining a meeting
/// produces no `reportCallAccepted`. Observed 2026-11-05: the join logged
/// `requestStartCall` for one id and then
///
/// ```text
/// ReportOutgoingCallConnected for callId: 36086b28…
/// <ERR> reportOutgoingCallConnected called, call does not exist, unexpected callId: 36086b28…
/// ```
///
/// for a *different* id, which Teams' coordinator did not know. No
/// `NotifyCallActive` followed. Half an hour later the call ended with
/// `reportCallEnded` for that same id. In the 47 Teams logs from 2026-10-07 to
/// 2026-11-05, every other `ReportOutgoingCallConnected` was followed by
/// `NotifyCallActive` for the same id. "Connected" only ever means a call that
/// is up, so it is as safe a start marker as `reportCallAccepted`. The match is
/// on `OutgoingCallConnected` so that both the INFO line and the ERR line
/// (lower-case `report…`) count; they carry the same id. `requestStartCall` is
/// deliberately *not* a marker: that id is not the one that connected, and it
/// never ends (Teams puts it on hold when the next call starts).
#[derive(Default)]
struct CallState {
    /// Ids seen in a `NotifyCallActive` line, with the moment they were seen —
    /// the timestamp exists so `expire` can drop a call whose end-line never
    /// arrived (see `STALE_CALL`).
    active: HashMap<String, Instant>,
    /// Set when a `NotifyCallActive` line carried no parseable id (format
    /// drift): fall back to the pre-id semantics where any end-line closes the
    /// call. Carries the same timestamp, for the same reason.
    legacy: Option<Instant>,
}

impl CallState {
    fn in_call(&self) -> bool {
        self.legacy.is_some() || !self.active.is_empty()
    }

    fn clear(&mut self) {
        self.active.clear();
        self.legacy = None;
    }

    /// Feed one log line through the call state machine. Returns the new
    /// in-call value when the line *transitions* it, None otherwise (either
    /// not a call line, or a call line that doesn't change the outcome).
    fn apply(&mut self, line: &str) -> Option<bool> {
        self.apply_at(line, Instant::now())
    }

    fn apply_at(&mut self, line: &str, now: Instant) -> Option<bool> {
        let was = self.in_call();
        if line.contains("NotifyCallActive")
            || line.contains("reportCallActive")
            || line.contains("reportCallAccepted")
            || line.contains("OutgoingCallConnected")
        {
            match extract_call_id(line) {
                Some(id) => {
                    log::info!("LogWatcher: call active ({id})");
                    self.active.insert(id, now);
                    // An id-bearing line supersedes any id-less line from the
                    // same activation batch (Teams writes both, order varies).
                    self.legacy = None;
                }
                None => {
                    if self.active.is_empty() {
                        log::warn!(
                            "LogWatcher: call active without parseable id — legacy mode"
                        );
                        self.legacy = Some(now);
                    } else {
                        // Teams logs several NotifyCallActive lines per
                        // activation and only the Hfp one carries the call id
                        // ("CallInfo: NotifyCallActive causeId: …", "CallInfo:
                        // CallTracker: Calling NotifyCallActive without
                        // deviceId…"). While id'd calls are tracked these are
                        // duplicates, not a format change.
                        log::debug!("LogWatcher: ignoring id-less active-line while tracking ids");
                    }
                }
            }
        } else if line.contains("CallEnded") || line.contains("NotifyCallEnded") {
            match extract_call_id(line) {
                Some(id) => {
                    if self.active.remove(&id).is_some() {
                        log::info!("LogWatcher: call ended ({id})");
                    } else if self.active.is_empty() && self.legacy.is_some() {
                        // An id-less active call is closed by whichever
                        // end-line arrives first.
                        log::info!("LogWatcher: call ended (legacy, {id})");
                        self.legacy = None;
                    } else {
                        // End of a call that never went active here: a
                        // declined/missed incoming call, or one of the
                        // duplicate end-lines Teams writes per call. Must
                        // not touch the running meeting.
                        log::debug!("LogWatcher: ignoring end of inactive call {id}");
                    }
                }
                None => {
                    if self.active.is_empty() {
                        if self.legacy.is_some() {
                            log::info!("LogWatcher: call ended (no id)");
                        }
                        self.legacy = None;
                    } else {
                        // We are tracking id'd calls; an end-line without an
                        // id is log noise, not one of ours.
                        log::debug!("LogWatcher: ignoring id-less end-line");
                    }
                }
            }
        } else {
            return None;
        }
        let in_call = self.in_call();
        (in_call != was).then_some(in_call)
    }

    /// Drop calls that have been active longer than `max_age`, and report the
    /// new in-call value when that ends the meeting.
    ///
    /// The floor under the rotation fix below: a `NotifyCallEnded` that never
    /// reaches us pins `is_in_meeting` on until Teams exits, and Teams survives
    /// hibernation, so "until Teams exits" was 10 days in the 2026-08-17
    /// incident. A Teams call does not run for half a day; a pinned state does.
    fn expire(&mut self, max_age: Duration) -> Option<bool> {
        self.expire_at(Instant::now(), max_age)
    }

    fn expire_at(&mut self, now: Instant, max_age: Duration) -> Option<bool> {
        let was = self.in_call();
        self.active.retain(|id, seen| {
            let keep = now.duration_since(*seen) <= max_age;
            if !keep {
                log::warn!("LogWatcher: dropping call {id} — active for over {max_age:?} with no end-line");
            }
            keep
        });
        if self
            .legacy
            .is_some_and(|seen| now.duration_since(seen) > max_age)
        {
            log::warn!("LogWatcher: dropping id-less call — active for over {max_age:?}");
            self.legacy = None;
        }
        let in_call = self.in_call();
        (in_call != was).then_some(in_call)
    }
}

/// Pull the 36-char GUID following a `callId: ` (HfpVoipCallCoordinatorImpl
/// lines) or `fired: ` (TeamsCallTracker lines) marker. The GUID is often
/// glued straight onto the next field (`…fa77causeId: …`), so take exactly
/// the GUID shape rather than splitting on whitespace. None on format drift —
/// callers then fall back to the legacy any-end-closes-the-call semantics.
fn extract_call_id(line: &str) -> Option<String> {
    let start = ["callId: ", "fired: "]
        .iter()
        .find_map(|m| line.find(m).map(|i| i + m.len()))?;
    let id: String = line.get(start..)?.chars().take(36).collect();
    is_guid(&id).then_some(id)
}

fn is_guid(id: &str) -> bool {
    id.len() == 36
        && id.char_indices().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

pub fn start(tx: mpsc::Sender<LogEvent>, teams_running: watch::Receiver<bool>) {
    tauri::async_runtime::spawn(poll_loop(tx, teams_running));
}

/// How often to rescan the log directory for a rotated/newer file. The 250 ms
/// tick below only tails the already-open handle; a full directory scan
/// (read_dir + metadata per file) 4×/s was the most expensive idle work in the
/// app, and rotation being noticed a few seconds late is harmless.
const LOG_RESCAN: Duration = Duration::from_secs(5);

/// A tick arriving this much late means the process was frozen in between: the
/// machine slept. Same signal (and the same reasoning) as `registry_monitor`.
const RESUME_GAP: Duration = Duration::from_secs(60);

/// How long a call may stay active without an end-line before it is dropped as
/// stale. See `CallState::expire`.
const STALE_CALL: Duration = Duration::from_secs(12 * 60 * 60);

async fn poll_loop(tx: mpsc::Sender<LogEvent>, mut teams_running: watch::Receiver<bool>) {
    let mut current_file: Option<PathBuf> = None;
    let mut file_handle: Option<BufReader<File>> = None;
    let mut calls = CallState::default();

    let mut tick = interval(Duration::from_millis(250));
    // No catch-up burst of ticks after a suspend.
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut latest_cached: Option<PathBuf> = None;
    let mut next_scan = tokio::time::Instant::now();
    let mut previous_tick = Instant::now();

    loop {
        tick.tick().await;

        // A Teams exit (crash or quit) never writes end-lines for calls that
        // were still running — drop them, or a stale id would keep the call
        // set non-empty forever and pin is_in_meeting on.
        if teams_running.has_changed().unwrap_or(false)
            && !*teams_running.borrow_and_update()
        {
            let was = calls.in_call();
            calls.clear();
            if was {
                log::info!("LogWatcher: Teams stopped — clearing active call state");
                let _ = tx.send(LogEvent::MeetingChanged(false)).await;
            }
        }

        // A call cannot survive a suspend: the network drops and Teams tears it
        // down, usually without us ever reading the end-line. Whatever is still
        // "active" here is therefore stale by definition.
        if previous_tick.elapsed() > RESUME_GAP {
            let was = calls.in_call();
            calls.clear();
            if was {
                log::info!("LogWatcher: resume detected — clearing active call state");
                let _ = tx.send(LogEvent::MeetingChanged(false)).await;
            }
        }
        previous_tick = Instant::now();

        if tokio::time::Instant::now() >= next_scan {
            next_scan = tokio::time::Instant::now() + LOG_RESCAN;
            latest_cached = find_latest_log();
            if let Some(in_call) = calls.expire(STALE_CALL) {
                let _ = tx.send(LogEvent::MeetingChanged(in_call)).await;
            }
        }
        let latest = match latest_cached.clone() {
            Some(p) => p,
            None => continue,
        };

        // Switched to a new log file
        if current_file.as_deref() != Some(&latest) {
            // Teams rotates at 2 MB, which under call load is every few
            // minutes, and rotation is noticed up to LOG_RESCAN late. Drain
            // what is left in the old handle, then read the rotated file from
            // byte 0: everything in it was written after we opened its
            // predecessor. Seeking to the end here instead is how a
            // NotifyCallEnded went missing and pinned is_in_meeting on for ten
            // days (2026-08-17) — ~40 KB of log per rotation was skipped.
            let rotated = current_file.is_some();
            if let Some(reader) = &mut file_handle {
                drain(reader, &tx, &mut calls).await;
            }
            match open_log(&latest, rotated, &tx).await {
                Some(reader) => {
                    file_handle = Some(reader);
                    current_file = Some(latest);
                }
                None => continue,
            }
        }

        if let Some(reader) = &mut file_handle {
            drain(reader, &tx, &mut calls).await;
        }
    }
}

/// Open a log file for tailing, positioned according to why we are opening it.
///
/// `rotated` = we were already tailing a predecessor, so this file was created
/// moments ago and every line in it is news: start at byte 0. Otherwise this is
/// the first file of the run, which can be hours of history that must not be
/// replayed as if it were happening now: take the last known presence from it
/// and tail from the end.
async fn open_log(
    path: &Path,
    rotated: bool,
    tx: &mpsc::Sender<LogEvent>,
) -> Option<BufReader<File>> {
    let mut reader = match File::open(path) {
        Ok(f) => BufReader::new(f),
        Err(e) => {
            log::warn!("LogWatcher: cannot open log: {e}");
            return None;
        }
    };
    if rotated {
        log::info!("LogWatcher: rotation → {}", path.display());
    } else {
        log::info!("LogWatcher: opening {}", path.display());
        // Teams only logs presence on change: fall back to older logs when it
        // has not changed since this file was started.
        if let Some(presence) =
            scan_last_presence(&mut reader).or_else(|| presence_from_older_logs(path))
        {
            log::info!("LogWatcher: initial presence → {presence}");
            let _ = tx.send(LogEvent::PresenceChanged(presence)).await;
        }
        if let Err(e) = reader.seek(SeekFrom::End(0)) {
            log::warn!("LogWatcher: cannot seek to end: {e}");
        }
    }
    Some(reader)
}

/// Feed every line available on `reader` through the state machine, leaving the
/// handle at EOF so the next call resumes exactly where this one stopped.
async fn drain(
    reader: &mut BufReader<File>,
    tx: &mpsc::Sender<LogEvent>,
    calls: &mut CallState,
) {
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => process_line(line.trim(), tx, calls).await,
            Err(e) => {
                log::warn!("LogWatcher: read error: {e}");
                break;
            }
        }
    }
}

async fn process_line(line: &str, tx: &mpsc::Sender<LogEvent>, calls: &mut CallState) {
    if line.contains("NotifyCallMuteStateChanged") {
        let muted = line.contains("muteState: true");
        log::debug!("LogWatcher: mute → {muted}");
        let _ = tx.send(LogEvent::MuteChanged(muted)).await;
    } else if let Some(in_call) = calls.apply(line) {
        let _ = tx.send(LogEvent::MeetingChanged(in_call)).await;
    } else if line.contains("UserPresenceAction") {
        if let Some(status) = extract_presence(line) {
            log::debug!("LogWatcher: presence → {status}");
            let _ = tx.send(LogEvent::PresenceChanged(status)).await;
        }
    }
}

/// Read the last 256 KB of the log file and return the most recent presence value.
fn scan_last_presence(reader: &mut BufReader<File>) -> Option<String> {
    last_presence_in(reader, 256 * 1024)
}

/// How many predecessor logs `presence_from_older_logs` looks through.
/// Teams rotates roughly hourly, so this covers most of a working day.
const MAX_OLDER_LOGS: usize = 10;

/// Teams only logs `UserPresenceAction` when presence *changes*, so a status
/// set before the current file was created is not in it at all. Without this,
/// a restart (an auto-update is enough) while presence is unchanged leaves
/// MQTT publishing "Unknown" until the user's status next changes. Walk the
/// older `MSTeams_*` logs in the same folder, newest first, and take the most
/// recent presence from the first one that has any.
///
/// Ported from upstream jimmyeao/TEAMS2HA#186.
fn presence_from_older_logs(current: &Path) -> Option<String> {
    let dir = current.parent()?;
    let mut older: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("MSTeams_"))
        .map(|e| e.path())
        .filter(|p| p != current)
        .filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p)))
        .collect();
    older.sort_by_key(|e| std::cmp::Reverse(e.0));

    older.into_iter().take(MAX_OLDER_LOGS).find_map(|(_, p)| {
        let mut reader = BufReader::new(File::open(&p).ok()?);
        let found = last_presence_in(&mut reader, u64::MAX)?;
        log::info!("LogWatcher: presence taken from older log {}", p.display());
        Some(found)
    })
}

/// Return the most recent presence value in the last `max_bytes` of the file.
fn last_presence_in(reader: &mut BufReader<File>, max_bytes: u64) -> Option<String> {
    let file_len = reader.seek(SeekFrom::End(0)).ok()?;
    let start = file_len.saturating_sub(max_bytes);
    reader.seek(SeekFrom::Start(start)).ok()?;

    let mut last = None;
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                if line.contains("UserPresenceAction") {
                    if let Some(s) = extract_presence(line.trim()) {
                        last = Some(s);
                    }
                }
            }
            Err(_) => break,
        }
    }
    last
}

/// Return the presence keyword closest to the end of the line. Transition lines
/// ("from Busy to Available") name two statuses and the new one comes last —
/// first-match-in-list returned the OLD status for those. Matches are word-bounded
/// so e.g. "Available" never matches inside "Unavailable".
fn extract_presence(line: &str) -> Option<String> {
    const STATUSES: [&str; 6] = [
        "Busy", "Available", "Away", "DoNotDisturb", "BeRightBack", "Offline",
    ];
    let bytes = line.as_bytes();
    let mut best: Option<(usize, &str)> = None;
    for status in STATUSES {
        let mut from = 0;
        while let Some(rel) = line[from..].find(status) {
            let idx = from + rel;
            let end = idx + status.len();
            let bounded = (idx == 0 || !bytes[idx - 1].is_ascii_alphabetic())
                && (end >= bytes.len() || !bytes[end].is_ascii_alphabetic());
            if bounded && best.is_none_or(|(b, _)| idx >= b) {
                best = Some((idx, status));
            }
            from = end;
        }
    }
    best.map(|(_, s)| s.to_string())
}

fn find_latest_log() -> Option<PathBuf> {
    // Classic-Teams fallback (…\Microsoft\Teams\logs.txt) removed: classic Teams
    // was retired by Microsoft in 2024; the packaged new-Teams dir is the only
    // log source left. read_dir on a missing dir simply yields None.
    let teams_appdata = std::env::var("LOCALAPPDATA").ok()?;
    let log_dir = PathBuf::from(&teams_appdata).join("Packages")
        .join("MSTeams_8wekyb3d8bbwe")
        .join("LocalCache")
        .join("Microsoft")
        .join("MSTeams")
        .join("Logs");

    std::fs::read_dir(&log_dir)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("MSTeams_")
        })
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
        .map(|e| e.path())
}

#[cfg(test)]
mod tests {
    use super::{drain, extract_call_id, open_log, CallState, LogEvent, STALE_CALL};
    use std::io::Write;
    use std::time::{Duration, Instant};

    // All lines are verbatim from the Teams logs of 2026-07-30: the end/ring
    // lines from the incident that motivated id-tracking, the active lines
    // from the v1.4.3 field test the same day (ids swapped for consistency).
    // Teams writes THREE NotifyCallActive lines per activation; only the Hfp
    // one carries the call id.
    const ACTIVE_MEETING: &str =
        "HfpVoipCallCoordinatorImpl: NotifyCallActive callId: d84becb7-4285-4d44-9d4d-e61364d07d11causeId: 5478474f-3fc5-444f-b895-4c3d96476fa8";
    const ACTIVE_DUP_CAUSE: &str =
        "CallInfo: NotifyCallActive causeId: 5478474f-3fc5-444f-b895-4c3d96476fa8";
    const ACTIVE_DUP_NO_DEVICE: &str =
        "CallInfo: CallTracker: Calling NotifyCallActive without deviceId, deviceId is empty";
    const INCOMING_RING: &str =
        "HfpVoipCallCoordinatorImpl: reportIncomingCall for callId: c9158e4a-9792-4685-8671-30226038fa77";
    const INCOMING_ENDED: &str =
        "HfpVoipCallCoordinatorImpl: NotifyCallEnded callId: c9158e4a-9792-4685-8671-30226038fa77causeId: bae9fd1b-aece-4163-a999-0db507f8de2c";
    const MEETING_ENDED: &str =
        "HfpVoipCallCoordinatorImpl: NotifyCallEnded callId: d84becb7-4285-4d44-9d4d-e61364d07d11causeId: a879e043-6006-4daf-add5-d816bc102653";
    const MEETING_ENDED_TRACKER: &str =
        "TeamsCallTracker: CallEnded fired: d84becb7-4285-4d44-9d4d-e61364d07d11";
    // Verbatim from 2026-08-25, the call Teams lost inside its own coordinator:
    // accepted and ended, with no reportIncomingCall and no NotifyCall* pair.
    const LOST_ACCEPTED: &str =
        "HfpVoipCallCoordinatorImpl: reportCallAccepted for callId: a9ffc76c-1a94-427e-bdb3-ad8601f97232";
    const LOST_ENDED: &str =
        "HfpVoipCallCoordinatorImpl: reportCallEnded for callId: a9ffc76c-1a94-427e-bdb3-ad8601f97232causeId: c684a115-81ab-4a4a-903f-7f1e0b2c4d5a";
    // The same log's declined call: it rang and timed out, and — the reason
    // reportCallAccepted is safe to trust — it has no accepted-line at all.
    const DECLINED_RING: &str =
        "HfpVoipCallCoordinatorImpl: reportIncomingCall for callId: 88f6048b-26ea-4d66-82a0-445b24d1933f";
    const DECLINED_ENDED: &str =
        "HfpVoipCallCoordinatorImpl: NotifyCallEnded callId: 88f6048b-26ea-4d66-82a0-445b24d1933fcauseId: 50b47384-588f-4c10-8bec-0846e308868d";
    // And an accepted line for a call Teams did *not* lose, so the pair
    // reportCallAccepted → NotifyCallActive can be replayed in order.
    const ACCEPTED_MEETING: &str =
        "HfpVoipCallCoordinatorImpl: reportCallAccepted for callId: d84becb7-4285-4d44-9d4d-e61364d07d11";
    // Verbatim from 2026-11-05, a meeting join Teams lost on the outgoing side:
    // it started one id, connected another one it did not know, and never
    // wrote NotifyCallActive. The started id was put on hold half an hour
    // later, when the next call began; it never ended.
    const JOIN_REQUESTED: &str =
        "HfpVoipCallCoordinatorImpl: requestStartCall for callId: 585fb82c-c1f8-4937-9766-37b1ab5ffb80, causeId: 60ea317b-d9db-4921-806a-abf872eebcc8, eventId: 3d6f75d7-40c8-4bfd-99b9-f81535be2257";
    const LOST_CONNECTED: &str =
        "HfpVoipCallCoordinatorImpl: ReportOutgoingCallConnected for callId: 36086b28-ebb8-469e-badf-83d3dd24c7fd";
    const LOST_CONNECTED_ERR: &str =
        "HfpVoipCallCoordinatorImpl: reportOutgoingCallConnected called, call does not exist, unexpected callId: 36086b28-ebb8-469e-badf-83d3dd24c7fdcauseId: 8bd12a85-dfd6-4733-b29b-cd9a71f3bc88";
    const LOST_CONNECTED_ENDED: &str =
        "HfpVoipCallCoordinatorImpl: reportCallEnded for callId: 36086b28-ebb8-469e-badf-83d3dd24c7fdcauseId: e866ba32-a4a7-4a82-bf05-51bf822b247beventId: 5a4d92dc-d85e-465c-b36d-2899277c5abd";
    const JOIN_HELD: &str =
        "HfpVoipCallCoordinatorImpl: NotifyCallHeld callId: 585fb82c-c1f8-4937-9766-37b1ab5ffb80causeId: f06932f9-7ccc-4c49-8a70-b5edabf74cea";
    // The same morning's healthy join: connected and active for one id.
    const CONNECTED_MEETING: &str =
        "HfpVoipCallCoordinatorImpl: ReportOutgoingCallConnected for callId: 3b102ab8-fceb-4755-b18b-7829971ba005";
    const CONNECTED_MEETING_ACTIVE: &str =
        "HfpVoipCallCoordinatorImpl: NotifyCallActive callId: 3b102ab8-fceb-4755-b18b-7829971ba005causeId: 5cd8e5c7-5e79-43fd-952e-d7fcc3ba2a6c";
    const CONNECTED_MEETING_ENDED: &str =
        "HfpVoipCallCoordinatorImpl: NotifyCallEnded callId: 3b102ab8-fceb-4755-b18b-7829971ba005causeId: ceb31ec8-f2f5-48d2-8b7a-f85bb31841cd";

    #[test]
    fn extracts_guid_glued_to_cause_id() {
        assert_eq!(
            extract_call_id(INCOMING_ENDED).as_deref(),
            Some("c9158e4a-9792-4685-8671-30226038fa77")
        );
    }

    #[test]
    fn extracts_guid_from_tracker_line() {
        assert_eq!(
            extract_call_id(MEETING_ENDED_TRACKER).as_deref(),
            Some("d84becb7-4285-4d44-9d4d-e61364d07d11")
        );
    }

    #[test]
    fn rejects_lines_without_guid() {
        assert_eq!(extract_call_id("NotifyCallEnded callId: not-a-guid"), None);
        assert_eq!(extract_call_id("CallEnded without any marker"), None);
    }

    #[test]
    fn declined_incoming_call_does_not_end_running_meeting() {
        // The 2026-07-30 incident, replayed line for line.
        let mut calls = CallState::default();
        assert_eq!(calls.apply(ACTIVE_MEETING), Some(true));
        assert_eq!(calls.apply(INCOMING_RING), None); // ring is not a call line
        assert_eq!(calls.apply(INCOMING_ENDED), None); // must NOT end the meeting
        assert!(calls.in_call());
        assert_eq!(calls.apply(MEETING_ENDED), Some(false));
        // Teams' duplicate end-line for the same call stays silent.
        assert_eq!(calls.apply(MEETING_ENDED_TRACKER), None);
    }

    #[test]
    fn duplicate_active_and_end_lines_are_idempotent() {
        let mut calls = CallState::default();
        assert_eq!(calls.apply(ACTIVE_MEETING), Some(true));
        assert_eq!(calls.apply(ACTIVE_MEETING), None);
        assert_eq!(calls.apply(MEETING_ENDED), Some(false));
        assert_eq!(calls.apply(MEETING_ENDED), None);
    }

    #[test]
    fn end_of_never_active_call_alone_stays_silent() {
        // Declined incoming call while NOT in a meeting: nothing to end.
        let mut calls = CallState::default();
        assert_eq!(calls.apply(INCOMING_ENDED), None);
        assert!(!calls.in_call());
    }

    #[test]
    fn legacy_mode_without_ids_keeps_old_semantics() {
        let mut calls = CallState::default();
        assert_eq!(calls.apply("NotifyCallActive (new format?)"), Some(true));
        assert!(calls.in_call());
        // Any end-line closes a legacy call — id'd or not.
        assert_eq!(calls.apply("CallEnded (new format?)"), Some(false));

        assert_eq!(calls.apply("NotifyCallActive (new format?)"), Some(true));
        assert_eq!(calls.apply(INCOMING_ENDED), Some(false));
    }

    #[test]
    fn duplicate_idless_active_lines_do_not_arm_legacy_mode() {
        // Field test 2026-07-30 on v1.4.3: the two CallInfo lines armed legacy
        // mode, which would have let a declined incoming call end the meeting
        // again — the exact bug this module exists to fix.
        let mut calls = CallState::default();
        assert_eq!(calls.apply(ACTIVE_MEETING), Some(true));
        assert_eq!(calls.apply(ACTIVE_DUP_CAUSE), None);
        assert_eq!(calls.apply(ACTIVE_DUP_NO_DEVICE), None);
        assert_eq!(calls.apply(INCOMING_ENDED), None);
        assert!(calls.in_call());
        assert_eq!(calls.apply(MEETING_ENDED), Some(false));
    }

    #[test]
    fn id_bearing_active_line_supersedes_legacy_from_same_batch() {
        // Same activation batch, order flipped: an id-less line arms legacy,
        // the id-bearing line for the same call takes over cleanly.
        let mut calls = CallState::default();
        assert_eq!(calls.apply(ACTIVE_DUP_NO_DEVICE), Some(true));
        assert_eq!(calls.apply(ACTIVE_MEETING), None);
        assert_eq!(calls.apply(MEETING_ENDED), Some(false));
    }

    #[test]
    fn idless_end_line_is_noise_while_tracking_ids() {
        let mut calls = CallState::default();
        assert_eq!(calls.apply(ACTIVE_MEETING), Some(true));
        assert_eq!(calls.apply("SomeTelemetry: CallEndedReason summary"), None);
        assert!(calls.in_call());
    }

    #[test]
    fn clear_resets_everything() {
        let mut calls = CallState::default();
        calls.apply(ACTIVE_MEETING);
        calls.clear();
        assert!(!calls.in_call());
        // A late end-line for the cleared call is ignored.
        assert_eq!(calls.apply(MEETING_ENDED), None);
    }

    // The 2026-08-25 incident: two calls rang at once, and the one that was
    // accepted was lost inside Teams' own VoIP coordinator — it logged
    // reportCallAccepted and, six minutes later, reportCallEnded, each followed
    // by Teams' own "call does not exist" error, and never a NotifyCall* line.
    // Before reportCallAccepted was trusted, that call registered as no meeting
    // at all and the office speaker was never turned down.
    #[test]
    fn a_call_teams_lost_still_starts_and_ends_the_meeting() {
        let mut calls = CallState::default();
        assert_eq!(calls.apply(LOST_ACCEPTED), Some(true));
        assert!(calls.in_call());
        assert_eq!(calls.apply(LOST_ENDED), Some(false));
        assert!(!calls.in_call());
    }

    #[test]
    fn an_accepted_line_before_the_active_line_is_not_a_second_call() {
        // The healthy ordering: Teams writes reportCallAccepted just before
        // NotifyCallActive for the same id. The second line must be a no-op,
        // and one end-line must still close the meeting.
        let mut calls = CallState::default();
        assert_eq!(calls.apply(ACCEPTED_MEETING), Some(true));
        assert_eq!(calls.apply(ACTIVE_MEETING), None);
        assert_eq!(calls.apply(MEETING_ENDED), Some(false));
    }

    #[test]
    fn a_declined_call_has_no_accepted_line_to_go_on() {
        // Why trusting reportCallAccepted does not undo the 2026-07-30 fix:
        // ringing and timing out produces no accepted-line, so a declined call
        // still cannot start a meeting — nor end the one that is running.
        let mut calls = CallState::default();
        assert_eq!(calls.apply(DECLINED_RING), None);
        assert!(!calls.in_call());

        assert_eq!(calls.apply(ACTIVE_MEETING), Some(true));
        assert_eq!(calls.apply(DECLINED_ENDED), None);
        assert!(calls.in_call(), "the declined call must not end the meeting");
    }

    // The 2026-11-05 incident: a meeting join that Teams lost on the outgoing
    // side. The lines arrive in the order Teams wrote them; the ERR line must
    // be a no-op, and the requested-then-held id must never touch the state.
    #[test]
    fn a_join_teams_lost_still_starts_and_ends_the_meeting() {
        let mut calls = CallState::default();
        assert_eq!(calls.apply(JOIN_REQUESTED), None);
        assert!(!calls.in_call(), "requestStartCall is not a start marker");

        assert_eq!(calls.apply(LOST_CONNECTED), Some(true));
        assert_eq!(calls.apply(LOST_CONNECTED_ERR), None);
        assert!(calls.in_call());

        assert_eq!(calls.apply(LOST_CONNECTED_ENDED), Some(false));
        assert!(!calls.in_call());
        assert_eq!(calls.apply(JOIN_HELD), None);
        assert!(!calls.in_call());
    }

    #[test]
    fn a_connected_line_before_the_active_line_is_not_a_second_call() {
        // The healthy join: connected, then active, for the same id. The
        // active line must be a no-op and one end-line must close the meeting.
        let mut calls = CallState::default();
        assert_eq!(calls.apply(CONNECTED_MEETING), Some(true));
        assert_eq!(calls.apply(CONNECTED_MEETING_ACTIVE), None);
        assert_eq!(calls.apply(CONNECTED_MEETING_ENDED), Some(false));
        assert!(!calls.in_call());
    }

    // Instants are only ever moved forward here: `Instant::now() - 13h` panics
    // on a machine that booted less than 13 hours ago, which is every CI runner.
    #[test]
    fn a_call_without_an_end_line_expires() {
        let t0 = Instant::now();
        let mut calls = CallState::default();
        assert_eq!(calls.apply_at(ACTIVE_MEETING, t0), Some(true));

        // Still inside the ceiling: a long meeting is a real meeting.
        assert_eq!(calls.expire_at(t0 + Duration::from_secs(11 * 3600), STALE_CALL), None);
        assert!(calls.in_call());

        // Past it: this is the 2026-08-17 pin, and it must end by itself.
        assert_eq!(calls.expire_at(t0 + Duration::from_secs(13 * 3600), STALE_CALL), Some(false));
        assert!(!calls.in_call());
        // Idempotent: no second event once it is gone.
        assert_eq!(calls.expire_at(t0 + Duration::from_secs(14 * 3600), STALE_CALL), None);
    }

    #[test]
    fn an_idless_call_expires_too() {
        let t0 = Instant::now();
        let mut calls = CallState::default();
        assert_eq!(calls.apply_at("NotifyCallActive (new format?)", t0), Some(true));
        assert_eq!(calls.expire_at(t0 + Duration::from_secs(13 * 3600), STALE_CALL), Some(false));
    }

    #[test]
    fn expiring_one_of_two_calls_keeps_the_meeting_running() {
        let t0 = Instant::now();
        let mut calls = CallState::default();
        assert_eq!(calls.apply_at(ACTIVE_MEETING, t0), Some(true));
        let later = t0 + Duration::from_secs(11 * 3600);
        assert_eq!(
            calls.apply_at(
                "HfpVoipCallCoordinatorImpl: NotifyCallActive callId: c9158e4a-9792-4685-8671-30226038fa77causeId: x",
                later
            ),
            None
        );
        // The first call ages out, the second is young: still in a meeting.
        assert_eq!(calls.expire_at(t0 + Duration::from_secs(13 * 3600), STALE_CALL), None);
        assert!(calls.in_call());
    }

    /// Write `lines` to a uniquely named file in the temp dir.
    fn temp_log(name: &str, lines: &[&str]) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("teams2ha-test-{name}.log"));
        let mut f = std::fs::File::create(&path).expect("create temp log");
        for line in lines {
            writeln!(f, "{line}").expect("write temp log");
        }
        path
    }

    // The 2026-08-17 incident: Teams rotates its log every few minutes while a
    // call runs, and the watcher used to seek to the end of every file it opened
    // — including a rotated one, discarding the ~40 KB written before it noticed.
    // A NotifyCallEnded in that window left is_in_meeting pinned on for ten days.
    #[tokio::test]
    async fn a_rotated_file_is_read_from_the_start() {
        let path = temp_log("rotated", &[ACTIVE_MEETING, MEETING_ENDED]);
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let mut calls = CallState::default();

        let mut reader = open_log(&path, true, &tx).await.expect("open");
        drain(&mut reader, &tx, &mut calls).await;

        assert!(matches!(rx.try_recv(), Ok(LogEvent::MeetingChanged(true))));
        assert!(matches!(rx.try_recv(), Ok(LogEvent::MeetingChanged(false))));
        assert!(!calls.in_call());
        let _ = std::fs::remove_file(path);
    }

    #[tokio::test]
    async fn the_first_file_of_the_run_is_not_replayed() {
        // Same content, but this file predates the app: replaying it would
        // announce a meeting that ended before the app was even started.
        let path = temp_log("first-open", &[ACTIVE_MEETING, MEETING_ENDED]);
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let mut calls = CallState::default();

        let mut reader = open_log(&path, false, &tx).await.expect("open");
        drain(&mut reader, &tx, &mut calls).await;

        assert!(rx.try_recv().is_err(), "history must not be replayed");
        assert!(!calls.in_call());
        let _ = std::fs::remove_file(path);
    }

    // Teams only logs presence on change, so after a restart the current file can
    // hold none; startup must then take it from the newest older log that has one
    // (upstream #186).
    #[tokio::test]
    async fn initial_presence_falls_back_to_older_logs() {
        use std::time::{Duration, SystemTime};
        let dir = std::env::temp_dir().join(format!("teams2ha-test-{}-older", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create dir");
        let presence = |a: &str| {
            format!("native_modules::UserDataCrossCloudModule: Received Action: UserPresenceAction: {{cloud_context: https://teams.microsoft.com, availability: {a}}}")
        };
        let write = |name: &str, lines: &[String], age_secs: u64| {
            let p = dir.join(name);
            std::fs::write(&p, lines.join("\n") + "\n").expect("write");
            let f = std::fs::File::options().write(true).open(&p).expect("open");
            f.set_modified(SystemTime::now() - Duration::from_secs(age_secs)).expect("mtime");
            p
        };
        write("MSTeams_a.log", &[presence("Away")], 300);
        write("MSTeams_b.log", &[presence("Busy")], 200);
        write("MSTeams_c.log", &["no presence here".into()], 100);
        let current = write("MSTeams_d.log", &["nor here".into()], 0);

        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        open_log(&current, false, &tx).await.expect("open");
        assert!(matches!(rx.try_recv(), Ok(LogEvent::PresenceChanged(p)) if p == "Busy"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
