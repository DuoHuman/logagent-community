//! The break scheduler as a pure state machine.
//!
//! Every kind has a counter of active time. A tick adds the time since the
//! previous tick to every enabled counter, but only while tracking is on,
//! the user is not away and no break is running. A gap between ticks that
//! is much longer than the tick interval (sleep, hibernation, a stalled
//! thread) is treated as time away, never as active time.
//!
//! A kind's counter goes back to zero when
//! * the OS idle time reaches that kind's break length (the user already
//!   rested that long), or
//! * a break of that kind or a larger kind ends (completed, finished early
//!   or skipped).
//!
//! When counters approach their interval the scheduler picks the next
//! break: the time of the earliest due kind, and the largest kind due
//! within a short window of it ("coinciding" kinds merge into the larger
//! one). The break becomes *pending*: a warning is emitted `warning_secs`
//! before it starts, then it starts. While do-not-disturb is on or a
//! full-screen application is in front, warnings and starts wait; when the
//! quiet ends, a fresh warning is shown and the break follows after the
//! warning time.

use super::config::BreaksConfig;
use super::{BreakKind, Outcome};
use serde::{Deserialize, Serialize};

/// A tick later than this after the previous one is a gap (sleep), not
/// active time.
pub const GAP_MS: i64 = 15_000;
/// Kinds due within this window of the earliest one merge into the
/// largest of them (at least; the warning time is used when it is longer).
pub const MIN_COALESCE_MS: i64 = 60_000;

/// One observation of the outside world.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Input {
    pub now_ms: i64,
    /// Time since the last keyboard or mouse input.
    pub idle_ms: i64,
    /// Away from the computer (recorder's away state, or a locked session).
    pub away: bool,
    /// Tracking is paused.
    pub paused: bool,
    /// A full-screen application is in front.
    pub fullscreen: bool,
    /// Do not disturb is on.
    pub dnd: bool,
}

/// What a break that ended looked like; one history row.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BreakRecord {
    pub kind: BreakKind,
    pub scheduled_at: i64,
    pub started_at: Option<i64>,
    pub ended_at: i64,
    pub outcome: Outcome,
    pub postpone_count: u32,
    pub planned_secs: u64,
}

/// Something the wiring must act on.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// A break will start at `starts_at`.
    Warning { kind: BreakKind, starts_at: i64 },
    /// A break started; show the break window.
    Started {
        kind: BreakKind,
        started_at: i64,
        ends_at: i64,
    },
    /// The break was moved to `resume_at`; it is not over yet.
    Postponed {
        kind: BreakKind,
        resume_at: i64,
        postpone_count: u32,
    },
    /// A break is over; store the record.
    Ended(BreakRecord),
}

/// Why a user action was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionError {
    NoBreak,
    PostponeLimit,
    AlreadyRunning,
    KindDisabled,
}

impl std::fmt::Display for ActionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ActionError::NoBreak => "no break is due or running",
            ActionError::PostponeLimit => "this break cannot be postponed again",
            ActionError::AlreadyRunning => "a break is already running",
            ActionError::KindDisabled => "this kind of break is turned off",
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Pending {
    kind: BreakKind,
    scheduled_at: i64,
    start_at: i64,
    postpone_count: u32,
    warned: bool,
    /// The start time came while quiet; a new warning is due when the
    /// quiet ends.
    deferred: bool,
    /// When it last ran before being postponed.
    last_started_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
struct Current {
    kind: BreakKind,
    scheduled_at: i64,
    started_at: i64,
    ends_at: i64,
    postpone_count: u32,
}

/// Why breaks are held back right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Quiet {
    Dnd,
    Fullscreen,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KindState {
    pub kind: BreakKind,
    pub enabled: bool,
    pub interval_secs: u64,
    pub duration_secs: u64,
    /// Active time counted towards this kind.
    pub active_secs: i64,
    /// Active time left until this kind is due (0 when due).
    pub seconds_remaining: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UpcomingState {
    pub kind: BreakKind,
    pub scheduled_at: i64,
    pub starts_at: i64,
    pub starts_in_secs: i64,
    /// The warning was shown.
    pub warned: bool,
    /// Held back by do-not-disturb or a full-screen application.
    pub deferred: bool,
    pub postpone_count: u32,
    pub postpones_left: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CurrentState {
    pub kind: BreakKind,
    pub scheduled_at: i64,
    pub started_at: i64,
    pub ends_at: i64,
    pub duration_secs: u64,
    pub remaining_secs: i64,
    pub postpone_count: u32,
    pub postpones_left: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Snapshot {
    pub enabled: bool,
    pub paused: bool,
    pub away: bool,
    pub quiet: Option<Quiet>,
    pub kinds: Vec<KindState>,
    pub upcoming: Option<UpcomingState>,
    pub current: Option<CurrentState>,
}

fn secs_ceil(ms: i64) -> i64 {
    (ms.max(0) + 999) / 1000
}

/// The per-kind active-time counters, saved so a quick restart (an update,
/// a crash, closing and reopening the app) does not start every break
/// interval from zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedCounters {
    /// When they were saved, Unix milliseconds.
    pub saved_at: i64,
    /// Active milliseconds per kind: micro, short, long.
    pub active_ms: [i64; 3],
}

#[derive(Debug, Clone)]
pub struct Scheduler {
    cfg: BreaksConfig,
    active_ms: [i64; 3],
    last: Option<Input>,
    pending: Option<Pending>,
    current: Option<Current>,
}

impl Scheduler {
    pub fn new(cfg: BreaksConfig) -> Self {
        Self {
            cfg,
            active_ms: [0; 3],
            last: None,
            pending: None,
            current: None,
        }
    }

    pub fn config(&self) -> &BreaksConfig {
        &self.cfg
    }

    /// The counters as they are now, for saving.
    pub fn counters(&self, now: i64) -> SavedCounters {
        SavedCounters {
            saved_at: now,
            active_ms: self.active_ms,
        }
    }

    /// Take over saved counters when they were saved no longer than
    /// `max_gap_ms` ago (the away threshold: a longer gap means the user
    /// may have rested, so every interval starts again). Each counter is
    /// kept within its interval. Returns whether they were restored.
    pub fn restore_counters(&mut self, saved: &SavedCounters, now: i64, max_gap_ms: i64) -> bool {
        let gap = now - saved.saved_at;
        if !(0..=max_gap_ms).contains(&gap) {
            self.active_ms = [0; 3];
            return false;
        }
        for k in BreakKind::ALL {
            self.active_ms[k.index()] = saved.active_ms[k.index()].clamp(0, self.interval_ms(k));
        }
        true
    }

    /// New settings. A pending break of a kind that was turned off is
    /// dropped; a running break continues.
    pub fn set_config(&mut self, cfg: BreaksConfig, now: i64) -> Vec<Effect> {
        self.cfg = cfg;
        let mut fx = Vec::new();
        if let Some(p) = &self.pending {
            if !self.cfg.enabled || !self.kind_enabled(p.kind) {
                self.drop_pending(now, &mut fx);
            }
        }
        fx
    }

    fn kind_enabled(&self, kind: BreakKind) -> bool {
        self.cfg.kind(kind).enabled
    }

    fn interval_ms(&self, kind: BreakKind) -> i64 {
        self.cfg.kind(kind).interval_secs as i64 * 1000
    }

    fn duration_ms(&self, kind: BreakKind) -> i64 {
        self.cfg.kind(kind).duration_secs as i64 * 1000
    }

    fn warning_ms(&self) -> i64 {
        self.cfg.warning_secs as i64 * 1000
    }

    fn remaining_ms(&self, kind: BreakKind) -> i64 {
        (self.interval_ms(kind) - self.active_ms[kind.index()]).max(0)
    }

    /// The next break by the counters alone: (kind, active ms until it).
    pub fn next_due(&self) -> Option<(BreakKind, i64)> {
        if !self.cfg.enabled {
            return None;
        }
        let enabled: Vec<BreakKind> = BreakKind::ALL
            .into_iter()
            .filter(|k| self.kind_enabled(*k))
            .collect();
        let t0 = enabled.iter().map(|k| self.remaining_ms(*k)).min()?;
        let window = self.warning_ms().max(MIN_COALESCE_MS);
        let kind = enabled
            .into_iter()
            .filter(|k| self.remaining_ms(*k) <= t0 + window)
            .max()?;
        Some((kind, t0))
    }

    /// Reset the counters of `kind` and every smaller kind.
    fn reset_up_to(&mut self, kind: BreakKind) {
        for k in BreakKind::ALL {
            if k <= kind {
                self.active_ms[k.index()] = 0;
            }
        }
    }

    fn quiet(&self, input: &Input) -> Option<Quiet> {
        if input.dnd {
            Some(Quiet::Dnd)
        } else if input.fullscreen && self.cfg.quiet_in_fullscreen {
            Some(Quiet::Fullscreen)
        } else {
            None
        }
    }

    fn drop_pending(&mut self, now: i64, fx: &mut Vec<Effect>) {
        if let Some(p) = self.pending.take() {
            if p.postpone_count > 0 {
                fx.push(Effect::Ended(BreakRecord {
                    kind: p.kind,
                    scheduled_at: p.scheduled_at,
                    started_at: p.last_started_at,
                    ended_at: now,
                    outcome: Outcome::Postponed,
                    postpone_count: p.postpone_count,
                    planned_secs: self.cfg.kind(p.kind).duration_secs,
                }));
            }
        }
    }

    fn end_current(&mut self, now: i64, outcome: Outcome) -> Option<Effect> {
        let c = self.current.take()?;
        self.reset_up_to(c.kind);
        Some(Effect::Ended(BreakRecord {
            kind: c.kind,
            scheduled_at: c.scheduled_at,
            started_at: Some(c.started_at),
            ended_at: now,
            outcome,
            postpone_count: c.postpone_count,
            planned_secs: ((c.ends_at - c.started_at).max(0) / 1000) as u64,
        }))
    }

    fn start(
        &mut self,
        kind: BreakKind,
        scheduled_at: i64,
        postpone_count: u32,
        now: i64,
    ) -> Effect {
        let ends_at = now + self.duration_ms(kind);
        self.current = Some(Current {
            kind,
            scheduled_at,
            started_at: now,
            ends_at,
            postpone_count,
        });
        Effect::Started {
            kind,
            started_at: now,
            ends_at,
        }
    }

    /// Advance to `input.now_ms`.
    pub fn tick(&mut self, input: Input) -> Vec<Effect> {
        let now = input.now_ms;
        let dt = self.last.map(|l| (now - l.now_ms).max(0)).unwrap_or(0);
        self.last = Some(input);
        let gap = dt > GAP_MS;
        let mut fx = Vec::new();

        // A running break only waits for its end.
        if let Some(c) = &self.current {
            if now >= c.ends_at {
                fx.extend(self.end_current(now, Outcome::Completed));
            }
            return fx;
        }

        // Rest the user already took resets the kinds it covers.
        let idle = if gap {
            input.idle_ms.max(dt)
        } else {
            input.idle_ms
        };
        let mut resting = [false; 3];
        for k in BreakKind::ALL {
            if idle >= self.duration_ms(k) {
                self.active_ms[k.index()] = 0;
                resting[k.index()] = true;
            }
        }
        if let Some(p) = &self.pending {
            if idle >= self.duration_ms(p.kind) {
                self.drop_pending(now, &mut fx);
            }
        }

        let counting = self.cfg.enabled && !input.paused && !input.away && !gap;
        if counting {
            for k in BreakKind::ALL {
                if self.kind_enabled(k) && !resting[k.index()] {
                    self.active_ms[k.index()] += dt;
                }
            }
        } else if let Some(p) = &mut self.pending {
            // Frozen time does not bring a pending break closer.
            p.start_at += dt;
        }
        if !counting {
            return fx;
        }

        let warning = self.warning_ms();
        let due = self.next_due();
        match (&mut self.pending, due) {
            (None, Some((kind, t0))) if t0 <= warning => {
                let at = now + t0;
                self.pending = Some(Pending {
                    kind,
                    scheduled_at: at,
                    start_at: at,
                    postpone_count: 0,
                    warned: false,
                    deferred: false,
                    last_started_at: None,
                });
            }
            (Some(p), Some((kind, _))) if kind > p.kind => p.kind = kind,
            _ => {}
        }

        let quiet = self.quiet(&input).is_some();
        let Some(p) = &mut self.pending else {
            return fx;
        };
        if quiet {
            if now >= p.start_at {
                p.deferred = true;
            }
            return fx;
        }
        if p.deferred {
            p.deferred = false;
            p.warned = false;
            p.start_at = now + warning;
        }
        if !p.warned && now >= p.start_at - warning {
            p.warned = true;
            if warning > 0 {
                fx.push(Effect::Warning {
                    kind: p.kind,
                    starts_at: p.start_at,
                });
            }
        }
        if now >= p.start_at {
            let p = self.pending.take().expect("pending checked above");
            fx.push(self.start(p.kind, p.scheduled_at, p.postpone_count, now));
        }
        fx
    }

    /// Postpone the running break, or the one that is about to start.
    pub fn postpone(&mut self, now: i64) -> Result<Vec<Effect>, ActionError> {
        let (kind, scheduled_at, count, last_started_at) = match (&self.current, &self.pending) {
            (Some(c), _) => (c.kind, c.scheduled_at, c.postpone_count, Some(c.started_at)),
            (None, Some(p)) => (p.kind, p.scheduled_at, p.postpone_count, p.last_started_at),
            (None, None) => return Err(ActionError::NoBreak),
        };
        if count >= self.cfg.max_postpones {
            return Err(ActionError::PostponeLimit);
        }
        let resume_at = now + self.cfg.postpone_secs as i64 * 1000;
        self.current = None;
        self.pending = Some(Pending {
            kind,
            scheduled_at,
            start_at: resume_at,
            postpone_count: count + 1,
            warned: false,
            deferred: false,
            last_started_at,
        });
        Ok(vec![Effect::Postponed {
            kind,
            resume_at,
            postpone_count: count + 1,
        }])
    }

    /// Skip the running break, or the one that is about to start.
    pub fn skip(&mut self, now: i64) -> Result<Vec<Effect>, ActionError> {
        if self.current.is_some() {
            return Ok(self
                .end_current(now, Outcome::Skipped)
                .into_iter()
                .collect());
        }
        let p = self.pending.take().ok_or(ActionError::NoBreak)?;
        self.reset_up_to(p.kind);
        Ok(vec![Effect::Ended(BreakRecord {
            kind: p.kind,
            scheduled_at: p.scheduled_at,
            started_at: p.last_started_at,
            ended_at: now,
            outcome: Outcome::Skipped,
            postpone_count: p.postpone_count,
            planned_secs: self.cfg.kind(p.kind).duration_secs,
        })])
    }

    /// End the running break now ("Finish early", or the window was
    /// closed). At or after its end time it counts as completed.
    pub fn finish(&mut self, now: i64) -> Result<Vec<Effect>, ActionError> {
        let c = self.current.as_ref().ok_or(ActionError::NoBreak)?;
        let outcome = if now >= c.ends_at {
            Outcome::Completed
        } else {
            Outcome::FinishedEarly
        };
        Ok(self.end_current(now, outcome).into_iter().collect())
    }

    /// Start a break of `kind` right away, ignoring quiet and counters. A
    /// pending break is taken over (its postpone count carries on).
    pub fn start_now(&mut self, kind: BreakKind, now: i64) -> Result<Vec<Effect>, ActionError> {
        if self.current.is_some() {
            return Err(ActionError::AlreadyRunning);
        }
        if !self.kind_enabled(kind) {
            return Err(ActionError::KindDisabled);
        }
        let (scheduled_at, count) = match self.pending.take() {
            Some(p) => (p.scheduled_at.min(now), p.postpone_count),
            None => (now, 0),
        };
        Ok(vec![self.start(kind, scheduled_at, count, now)])
    }

    /// The break that is running, if any.
    pub fn current_kind(&self) -> Option<BreakKind> {
        self.current.as_ref().map(|c| c.kind)
    }

    /// True while a warning is showing (pending, warned, not running).
    pub fn warning_shown(&self) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|p| p.warned && !p.deferred)
    }

    /// The app is quitting: a running break ends early, a postponed one is
    /// recorded as postponed.
    pub fn shutdown(&mut self, now: i64) -> Vec<Effect> {
        let mut fx: Vec<Effect> = self
            .end_current(now, Outcome::FinishedEarly)
            .into_iter()
            .collect();
        self.drop_pending(now, &mut fx);
        fx
    }

    pub fn snapshot(&self, now: i64) -> Snapshot {
        let input = self.last.unwrap_or_default();
        let left = |count: u32| self.cfg.max_postpones.saturating_sub(count);
        Snapshot {
            enabled: self.cfg.enabled,
            paused: input.paused,
            away: input.away,
            quiet: self.quiet(&input),
            kinds: BreakKind::ALL
                .into_iter()
                .map(|k| {
                    let c = self.cfg.kind(k);
                    KindState {
                        kind: k,
                        enabled: c.enabled,
                        interval_secs: c.interval_secs,
                        duration_secs: c.duration_secs,
                        active_secs: self.active_ms[k.index()] / 1000,
                        seconds_remaining: secs_ceil(self.remaining_ms(k)),
                    }
                })
                .collect(),
            upcoming: self.pending.as_ref().map(|p| UpcomingState {
                kind: p.kind,
                scheduled_at: p.scheduled_at,
                starts_at: p.start_at,
                starts_in_secs: secs_ceil(p.start_at - now),
                warned: p.warned,
                deferred: p.deferred,
                postpone_count: p.postpone_count,
                postpones_left: left(p.postpone_count),
            }),
            current: self.current.as_ref().map(|c| CurrentState {
                kind: c.kind,
                scheduled_at: c.scheduled_at,
                started_at: c.started_at,
                ends_at: c.ends_at,
                duration_secs: ((c.ends_at - c.started_at) / 1000) as u64,
                remaining_secs: secs_ceil(c.ends_at - now),
                postpone_count: c.postpone_count,
                postpones_left: left(c.postpone_count),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::breaks::config::KindConfig;

    const S: i64 = 1000;
    const MIN: i64 = 60 * S;

    /// Fake clock and activity stream.
    struct Sim {
        s: Scheduler,
        input: Input,
        fx: Vec<Effect>,
    }

    #[test]
    fn counters_survive_a_quick_restart_only() {
        let mut sim = Sim::new(BreaksConfig::default());
        sim.work(10 * 60 * S);
        let saved = sim.s.counters(sim.input.now_ms);
        assert_eq!(saved.active_ms, [600_000; 3]);

        // Restarted 2 minutes later with a 3-minute away threshold: kept.
        let mut fresh = Scheduler::new(BreaksConfig::default());
        assert!(fresh.restore_counters(&saved, saved.saved_at + 120_000, 180_000));
        assert_eq!(fresh.snapshot(saved.saved_at).kinds[0].active_secs, 600);

        // Restarted 4 minutes later: everything starts from zero.
        let mut late = Scheduler::new(BreaksConfig::default());
        assert!(!late.restore_counters(&saved, saved.saved_at + 240_000, 180_000));
        assert_eq!(late.counters(0).active_ms, [0; 3]);

        // A clock that went backwards is not trusted either.
        let mut back = Scheduler::new(BreaksConfig::default());
        assert!(!back.restore_counters(&saved, saved.saved_at - 1, 180_000));

        // A counter above its (now shorter) interval is capped.
        let mut cfg = BreaksConfig::default();
        cfg.micro.interval_secs = 300;
        let mut capped = Scheduler::new(cfg);
        assert!(capped.restore_counters(&saved, saved.saved_at, 180_000));
        assert_eq!(capped.counters(0).active_ms[0], 300_000);
    }

    impl Sim {
        fn new(cfg: BreaksConfig) -> Self {
            let mut sim = Sim {
                s: Scheduler::new(cfg),
                input: Input {
                    now_ms: 1_000_000,
                    ..Input::default()
                },
                fx: Vec::new(),
            };
            sim.tick();
            sim
        }

        fn tick(&mut self) {
            let fx = self.s.tick(self.input);
            self.fx.extend(fx);
        }

        /// Run `ms` in 1 s ticks; idle time grows unless `active`.
        fn run(&mut self, ms: i64, active: bool) {
            let mut left = ms;
            while left > 0 {
                let step = left.min(S);
                self.input.now_ms += step;
                self.input.idle_ms = if active { 0 } else { self.input.idle_ms + step };
                self.tick();
                left -= step;
            }
        }

        fn work(&mut self, ms: i64) {
            self.run(ms, true)
        }

        fn take(&mut self) -> Vec<Effect> {
            std::mem::take(&mut self.fx)
        }

        fn started(&mut self) -> Vec<BreakKind> {
            self.take()
                .into_iter()
                .filter_map(|e| match e {
                    Effect::Started { kind, .. } => Some(kind),
                    _ => None,
                })
                .collect()
        }

        fn now(&self) -> i64 {
            self.input.now_ms
        }
    }

    fn records(fx: &[Effect]) -> Vec<BreakRecord> {
        fx.iter()
            .filter_map(|e| match e {
                Effect::Ended(r) => Some(r.clone()),
                _ => None,
            })
            .collect()
    }

    fn only(kind: BreakKind) -> BreaksConfig {
        let mut c = BreaksConfig::default();
        for k in BreakKind::ALL {
            let kc: &mut KindConfig = match k {
                BreakKind::Micro => &mut c.micro,
                BreakKind::Short => &mut c.short,
                BreakKind::Long => &mut c.long,
            };
            kc.enabled = k == kind;
        }
        c
    }

    #[test]
    fn warning_then_start_then_completed() {
        let mut sim = Sim::new(only(BreakKind::Micro));
        sim.work(19 * MIN - 2 * S);
        assert!(sim.take().is_empty());
        sim.work(2 * S);
        let fx = sim.take();
        assert!(
            matches!(fx[..], [Effect::Warning { kind: BreakKind::Micro, starts_at }] if starts_at == sim.now() + 60 * S),
            "{fx:?}"
        );
        sim.work(59 * S);
        assert!(sim.take().is_empty());
        sim.work(S);
        assert_eq!(sim.started(), [BreakKind::Micro]);
        // Counters do not run during the break; it completes after 20 s.
        sim.work(19 * S);
        assert!(sim.take().is_empty());
        sim.work(S);
        let r = records(&sim.take());
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].outcome, Outcome::Completed);
        assert_eq!(r[0].planned_secs, 20);
        assert_eq!(r[0].postpone_count, 0);
        let snap = sim.s.snapshot(sim.now());
        assert_eq!(snap.kinds[0].seconds_remaining, 20 * 60);
        assert!(snap.current.is_none() && snap.upcoming.is_none());
    }

    #[test]
    fn coinciding_kinds_merge_into_the_largest_and_reset_smaller_ones() {
        let cfg = BreaksConfig {
            warning_secs: 0,
            ..BreaksConfig::default()
        };
        let mut sim = Sim::new(cfg);
        let mut started = Vec::new();
        // Two hours of active work (plus the breaks) with every break
        // completed, until the long break starts.
        for _ in 0..(3 * 60 * 60) {
            sim.work(S);
            started.extend(sim.started());
            if started.last() == Some(&BreakKind::Long) {
                break;
            }
        }
        // micro at 20, 40; short at 60 (micro merged); micro at 80, 100;
        // long at 120 (micro and short merged).
        assert_eq!(
            started,
            [
                BreakKind::Micro,
                BreakKind::Micro,
                BreakKind::Short,
                BreakKind::Micro,
                BreakKind::Micro,
                BreakKind::Long
            ]
        );
        let snap = sim.s.snapshot(sim.now());
        assert_eq!(snap.current.unwrap().kind, BreakKind::Long);
        sim.work(15 * MIN);
        let snap = sim.s.snapshot(sim.now());
        for k in &snap.kinds {
            assert_eq!(k.active_secs, 0, "{k:?}");
        }
    }

    #[test]
    fn nearly_coinciding_smaller_kind_is_absorbed() {
        let mut cfg = only(BreakKind::Micro);
        cfg.short.enabled = true;
        cfg.short.interval_secs = 21 * 60; // due 1 min after the micro break
        let mut sim = Sim::new(cfg);
        sim.work(20 * MIN + 2 * S);
        assert_eq!(sim.started(), [BreakKind::Short]);
    }

    #[test]
    fn away_at_least_the_break_length_resets_that_kind_only() {
        let mut sim = Sim::new(BreaksConfig::default());
        sim.work(15 * MIN);
        // 30 s without input: covers micro (20 s), not short (5 min).
        sim.run(30 * S, false);
        let snap = sim.s.snapshot(sim.now());
        assert_eq!(snap.kinds[0].active_secs, 0);
        assert!(snap.kinds[1].active_secs >= 15 * 60);
        // Ten minutes away (recorder says away): short resets, long not.
        sim.input.away = true;
        sim.run(10 * MIN, false);
        sim.input.away = false;
        let snap = sim.s.snapshot(sim.now());
        assert_eq!(snap.kinds[1].active_secs, 0);
        assert!(snap.kinds[2].active_secs >= 15 * 60);
        assert!(
            snap.kinds[2].active_secs < 16 * 60,
            "away time is not active"
        );
    }

    #[test]
    fn a_sleep_gap_is_not_active_time_and_counts_as_rest() {
        let mut sim = Sim::new(BreaksConfig::default());
        sim.work(50 * MIN);
        sim.take();
        // The machine slept for 7 minutes; the OS idle counter may be
        // anything afterwards.
        sim.input.now_ms += 7 * MIN;
        sim.input.idle_ms = 0;
        sim.tick();
        assert!(sim.started().is_empty());
        let snap = sim.s.snapshot(sim.now());
        assert_eq!(snap.kinds[0].active_secs, 0);
        assert_eq!(snap.kinds[1].active_secs, 0);
        // Two micro breaks (20 s each) did not count; the 7 minutes did not.
        assert_eq!(snap.kinds[2].active_secs, 50 * 60 - 40);
    }

    #[test]
    fn postpone_moves_the_break_and_is_limited() {
        let mut cfg = only(BreakKind::Short);
        cfg.max_postpones = 2;
        let mut sim = Sim::new(cfg);
        sim.work(60 * MIN);
        assert_eq!(sim.started(), [BreakKind::Short]);

        let fx = sim.s.postpone(sim.now()).unwrap();
        assert!(matches!(
            fx[..],
            [Effect::Postponed {
                postpone_count: 1,
                ..
            }]
        ));
        sim.work(4 * MIN);
        let fx = sim.take();
        assert!(matches!(fx[..], [Effect::Warning { .. }]), "{fx:?}");
        sim.work(MIN);
        assert_eq!(sim.started(), [BreakKind::Short]);

        // Postponing again (from the break) and then from the warning.
        sim.s.postpone(sim.now()).unwrap();
        sim.work(4 * MIN);
        assert!(matches!(sim.take()[..], [Effect::Warning { .. }]));
        assert_eq!(sim.s.postpone(sim.now()), Err(ActionError::PostponeLimit));
        sim.work(MIN);
        assert_eq!(sim.started(), [BreakKind::Short]);
        let snap = sim.s.snapshot(sim.now());
        assert_eq!(snap.current.as_ref().unwrap().postpones_left, 0);
        assert_eq!(sim.s.postpone(sim.now()), Err(ActionError::PostponeLimit));

        let r = records(&sim.s.skip(sim.now()).unwrap());
        assert_eq!(r[0].outcome, Outcome::Skipped);
        assert_eq!(r[0].postpone_count, 2);
        assert!(r[0].started_at.is_some());
    }

    #[test]
    fn a_postponed_break_dropped_by_rest_is_recorded_as_postponed() {
        let mut sim = Sim::new(only(BreakKind::Short));
        sim.work(60 * MIN);
        assert_eq!(sim.started(), [BreakKind::Short]);
        sim.s.postpone(sim.now()).unwrap();
        sim.input.away = true;
        sim.run(6 * MIN, false);
        let r = records(&sim.take());
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].outcome, Outcome::Postponed);
        assert_eq!(r[0].postpone_count, 1);
        assert!(sim.s.snapshot(sim.now()).upcoming.is_none());
    }

    #[test]
    fn skip_and_finish_reset_counters() {
        let mut sim = Sim::new(BreaksConfig::default());
        // Two micro breaks so far; at 59:45 the warning for the short
        // break (with the micro one merged into it) is up.
        sim.work(59 * MIN + 45 * S);
        assert!(sim.s.warning_shown());
        let r = records(&sim.s.skip(sim.now()).unwrap());
        assert_eq!(
            (r[0].kind, r[0].outcome),
            (BreakKind::Short, Outcome::Skipped)
        );
        assert_eq!(r[0].started_at, None);
        let snap = sim.s.snapshot(sim.now());
        assert_eq!(snap.kinds[0].active_secs, 0);
        assert_eq!(snap.kinds[1].active_secs, 0);
        assert!(snap.kinds[2].active_secs > 0);

        sim.s.start_now(BreakKind::Micro, sim.now()).unwrap();
        sim.work(5 * S);
        let r = records(&sim.s.finish(sim.now()).unwrap());
        assert_eq!(r[0].outcome, Outcome::FinishedEarly);
        assert_eq!(sim.s.finish(sim.now()), Err(ActionError::NoBreak));
        assert_eq!(sim.s.skip(sim.now()), Err(ActionError::NoBreak));
        assert_eq!(sim.s.postpone(sim.now()), Err(ActionError::NoBreak));
    }

    #[test]
    fn dnd_and_fullscreen_defer_then_warn_again() {
        for quiet in ["dnd", "fullscreen"] {
            let mut sim = Sim::new(only(BreakKind::Micro));
            match quiet {
                "dnd" => sim.input.dnd = true,
                _ => sim.input.fullscreen = true,
            }
            sim.work(25 * MIN);
            assert!(sim.take().is_empty(), "{quiet}: nothing while quiet");
            let snap = sim.s.snapshot(sim.now());
            assert!(snap.upcoming.as_ref().unwrap().deferred);
            assert!(snap.quiet.is_some());
            sim.input.dnd = false;
            sim.input.fullscreen = false;
            sim.work(S);
            assert!(
                matches!(sim.take()[..], [Effect::Warning { .. }]),
                "{quiet}"
            );
            sim.work(59 * S);
            assert!(sim.take().is_empty());
            sim.work(S);
            assert_eq!(sim.started(), [BreakKind::Micro], "{quiet}");
        }
    }

    #[test]
    fn fullscreen_is_ignored_when_turned_off_in_settings() {
        let mut cfg = only(BreakKind::Micro);
        cfg.quiet_in_fullscreen = false;
        let mut sim = Sim::new(cfg);
        sim.input.fullscreen = true;
        sim.work(20 * MIN + S);
        assert_eq!(sim.started(), [BreakKind::Micro]);
    }

    #[test]
    fn quiet_does_not_stop_a_running_break_and_start_now_ignores_it() {
        let mut sim = Sim::new(only(BreakKind::Micro));
        sim.input.dnd = true;
        sim.s.start_now(BreakKind::Micro, sim.now()).unwrap();
        assert_eq!(
            sim.s.start_now(BreakKind::Micro, sim.now()),
            Err(ActionError::AlreadyRunning)
        );
        assert_eq!(
            sim.s.start_now(BreakKind::Long, sim.now()),
            Err(ActionError::AlreadyRunning)
        );
        sim.work(20 * S);
        assert_eq!(records(&sim.take())[0].outcome, Outcome::Completed);
    }

    #[test]
    fn paused_tracking_freezes_counters_and_pending_breaks() {
        let mut sim = Sim::new(only(BreakKind::Micro));
        sim.work(10 * MIN);
        sim.input.paused = true;
        sim.work(30 * MIN);
        let snap = sim.s.snapshot(sim.now());
        assert!(snap.paused);
        assert_eq!(snap.kinds[0].active_secs, 10 * 60);
        assert!(sim.take().is_empty());
        // Pending break: pause holds it.
        sim.input.paused = false;
        sim.work(9 * MIN + 30 * S);
        assert!(matches!(sim.take()[..], [Effect::Warning { .. }]));
        sim.input.paused = true;
        sim.work(5 * MIN);
        assert!(sim.take().is_empty());
        sim.input.paused = false;
        sim.work(29 * S);
        assert!(sim.take().is_empty());
        sim.work(2 * S);
        assert_eq!(sim.started(), [BreakKind::Micro]);
    }

    #[test]
    fn disabled_kinds_and_master_switch() {
        let cfg = BreaksConfig {
            enabled: false,
            ..BreaksConfig::default()
        };
        let mut sim = Sim::new(cfg.clone());
        sim.work(3 * 60 * MIN);
        assert!(sim.take().is_empty());
        assert!(sim.s.next_due().is_none());

        let mut sim = Sim::new(only(BreakKind::Long));
        assert_eq!(
            sim.s.start_now(BreakKind::Micro, sim.now()),
            Err(ActionError::KindDisabled)
        );
        sim.work(119 * MIN + 30 * S);
        assert!(sim.s.warning_shown());
        // Turning the kind off drops the pending break.
        let mut off = sim.s.config().clone();
        off.long.enabled = false;
        sim.s.set_config(off, sim.now());
        sim.work(5 * MIN);
        assert!(sim
            .take()
            .iter()
            .all(|e| matches!(e, Effect::Warning { .. })));
        assert!(sim.s.snapshot(sim.now()).upcoming.is_none());
    }

    #[test]
    fn shutdown_records_running_and_postponed_breaks() {
        let mut sim = Sim::new(only(BreakKind::Micro));
        sim.s.start_now(BreakKind::Micro, sim.now()).unwrap();
        let r = records(&sim.s.shutdown(sim.now() + 5 * S));
        assert_eq!(r[0].outcome, Outcome::FinishedEarly);
        assert!(records(&sim.s.shutdown(sim.now())).is_empty());
    }
}
