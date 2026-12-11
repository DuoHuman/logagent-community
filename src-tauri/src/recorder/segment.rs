//! Turns once-a-second samples into stored segments. Pure: no OS calls, no
//! clock, no database, so every rule here is unit-tested.
//!
//! Rules:
//! * a segment is one unchanged (app, exe, title, url, domain);
//! * it ends when any of those change, when no window is reported, when the
//!   user goes away (idle threshold or locked session), when samples stop
//!   arriving for longer than `max_tick_gap_ms` (sleep/suspend), and on
//!   pause/shutdown (`flush`);
//! * a long unchanged segment is written every `flush_interval_ms` and
//!   continues as a new row;
//! * away periods are reported as their own spans; time across a sleep gap
//!   is recorded as neither.

use super::afk;

#[derive(Debug, Clone, PartialEq)]
pub struct WindowSample {
    pub app: String,
    pub exe_path: Option<String>,
    pub process_id: Option<u32>,
    pub title: Option<String>,
    pub url: Option<String>,
    pub domain: Option<String>,
}

impl WindowSample {
    fn same_segment(&self, other: &WindowSample) -> bool {
        self.app == other.app
            && self.exe_path == other.exe_path
            && self.title == other.title
            && self.url == other.url
            && self.domain == other.domain
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tick {
    pub now_ms: i64,
    /// `None`: no recordable window (desktop, own window, ignored app...).
    pub window: Option<WindowSample>,
    pub idle_ms: i64,
    pub locked: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Closed {
    Activity {
        started_at: i64,
        ended_at: i64,
        window: WindowSample,
    },
    Away {
        started_at: i64,
        ended_at: i64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackerConfig {
    pub afk_threshold_ms: i64,
    pub flush_interval_ms: i64,
    /// Samples further apart than this mean the machine slept or the
    /// process was suspended.
    pub max_tick_gap_ms: i64,
}

impl TrackerConfig {
    pub fn new(afk_threshold_secs: u64, flush_interval_secs: u64, poll_interval_ms: u64) -> Self {
        Self {
            afk_threshold_ms: afk_threshold_secs as i64 * 1000,
            flush_interval_ms: flush_interval_secs as i64 * 1000,
            max_tick_gap_ms: (poll_interval_ms as i64 * 10).max(30_000),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Tracker {
    cfg: TrackerConfig,
    open: Option<(i64, WindowSample)>,
    away_since: Option<i64>,
    last_tick: Option<i64>,
    /// Nothing may be recorded before this moment (end of the last written
    /// span, or the end of a sleep gap).
    floor: i64,
}

impl Tracker {
    pub fn new(cfg: TrackerConfig) -> Self {
        Self {
            cfg,
            open: None,
            away_since: None,
            last_tick: None,
            floor: i64::MIN,
        }
    }

    pub fn set_config(&mut self, cfg: TrackerConfig) {
        self.cfg = cfg;
    }

    /// The segment being recorded right now: (start, window).
    pub fn current(&self) -> Option<(i64, &WindowSample)> {
        self.open.as_ref().map(|(s, w)| (*s, w))
    }

    pub fn is_away(&self) -> bool {
        self.away_since.is_some()
    }

    /// Start of the away period in progress (not yet reported as closed).
    pub fn away_since(&self) -> Option<i64> {
        self.away_since
    }

    fn close_all(&mut self, at: i64) -> Vec<Closed> {
        let mut out = Vec::new();
        if let Some((started_at, window)) = self.open.take() {
            if at > started_at {
                out.push(Closed::Activity {
                    started_at,
                    ended_at: at,
                    window,
                });
            }
        }
        if let Some(started_at) = self.away_since.take() {
            if at > started_at {
                out.push(Closed::Away {
                    started_at,
                    ended_at: at,
                });
            }
        }
        out
    }

    /// Close everything at `now` (pause, shutdown). The next tick starts
    /// fresh.
    pub fn flush(&mut self, now: i64) -> Vec<Closed> {
        let at = now.max(self.floor);
        let out = self.close_all(at);
        self.floor = at;
        self.last_tick = None;
        out
    }

    pub fn tick(&mut self, t: Tick) -> Vec<Closed> {
        let mut out = Vec::new();

        if let Some(last) = self.last_tick {
            let gap = t.now_ms - last;
            if gap > self.cfg.max_tick_gap_ms || gap < 0 {
                // Sleep, suspend or a clock jump: end everything at the last
                // sample we saw and record nothing across the gap.
                out.extend(self.close_all(last.max(self.floor)));
                self.floor = t.now_ms;
            }
        }
        self.last_tick = Some(t.now_ms);
        let now = t.now_ms.max(self.floor);

        if t.locked || afk::is_away(t.idle_ms, self.cfg.afk_threshold_ms) {
            if self.away_since.is_none() {
                let floor = match &self.open {
                    Some((start, _)) => (*start).max(self.floor),
                    None => self.floor,
                };
                let start = afk::away_start(now, t.idle_ms, floor);
                if let Some((started_at, window)) = self.open.take() {
                    if start > started_at {
                        out.push(Closed::Activity {
                            started_at,
                            ended_at: start,
                            window,
                        });
                    }
                }
                self.away_since = Some(start);
                self.floor = start;
            }
            return out;
        }

        let mut resume_at = None;
        if let Some(started_at) = self.away_since.take() {
            let ended_at = afk::away_end(now, t.idle_ms, started_at);
            if ended_at > started_at {
                out.push(Closed::Away {
                    started_at,
                    ended_at,
                });
            }
            self.floor = ended_at;
            resume_at = Some(ended_at);
        }

        match t.window {
            None => {
                if let Some((started_at, window)) = self.open.take() {
                    if now > started_at {
                        out.push(Closed::Activity {
                            started_at,
                            ended_at: now,
                            window,
                        });
                    }
                    self.floor = now;
                }
            }
            Some(sample) => match self.open.take() {
                Some((started_at, current)) if current.same_segment(&sample) => {
                    if now - started_at >= self.cfg.flush_interval_ms {
                        out.push(Closed::Activity {
                            started_at,
                            ended_at: now,
                            window: current,
                        });
                        self.floor = now;
                        self.open = Some((now, sample));
                    } else {
                        self.open = Some((started_at, current));
                    }
                }
                Some((started_at, current)) => {
                    if now > started_at {
                        out.push(Closed::Activity {
                            started_at,
                            ended_at: now,
                            window: current,
                        });
                    }
                    self.floor = now;
                    self.open = Some((now, sample));
                }
                None => {
                    self.open = Some((resume_at.unwrap_or(now), sample));
                }
            },
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: i64 = 1000;

    fn cfg() -> TrackerConfig {
        TrackerConfig {
            afk_threshold_ms: 180 * S,
            flush_interval_ms: 300 * S,
            max_tick_gap_ms: 30 * S,
        }
    }

    fn win(app: &str, title: &str) -> Option<WindowSample> {
        Some(WindowSample {
            app: app.into(),
            exe_path: None,
            process_id: None,
            title: Some(title.into()),
            url: None,
            domain: None,
        })
    }

    fn tick(now: i64, window: Option<WindowSample>) -> Tick {
        Tick {
            now_ms: now,
            window,
            idle_ms: 0,
            locked: false,
        }
    }

    fn spans(out: &[Closed]) -> Vec<(char, i64, i64)> {
        out.iter()
            .map(|c| match c {
                Closed::Activity {
                    started_at,
                    ended_at,
                    ..
                } => ('A', *started_at, *ended_at),
                Closed::Away {
                    started_at,
                    ended_at,
                } => ('W', *started_at, *ended_at),
            })
            .collect()
    }

    /// Feed one tick per second from `from` to `to` (inclusive) with the
    /// same window and collect the output.
    fn run(tr: &mut Tracker, from: i64, to: i64, window: Option<WindowSample>) -> Vec<Closed> {
        let mut out = Vec::new();
        let mut t = from;
        while t <= to {
            out.extend(tr.tick(tick(t, window.clone())));
            t += S;
        }
        out
    }

    #[test]
    fn app_change_closes_the_segment_at_the_switch() {
        let mut tr = Tracker::new(cfg());
        assert!(run(&mut tr, 0, 10 * S, win("code", "a.rs")).is_empty());
        let out = tr.tick(tick(11 * S, win("chrome", "news")));
        assert_eq!(spans(&out), vec![('A', 0, 11 * S)]);
        assert_eq!(tr.current().unwrap().0, 11 * S);
    }

    #[test]
    fn title_change_also_splits() {
        let mut tr = Tracker::new(cfg());
        run(&mut tr, 0, 5 * S, win("code", "a.rs"));
        let out = tr.tick(tick(6 * S, win("code", "b.rs")));
        assert_eq!(spans(&out), vec![('A', 0, 6 * S)]);
    }

    #[test]
    fn long_segment_is_flushed_every_interval() {
        let mut tr = Tracker::new(cfg());
        let out = run(&mut tr, 0, 700 * S, win("code", "a.rs"));
        assert_eq!(
            spans(&out),
            vec![('A', 0, 300 * S), ('A', 300 * S, 600 * S)]
        );
        let out = tr.flush(705 * S);
        assert_eq!(spans(&out), vec![('A', 600 * S, 705 * S)]);
    }

    #[test]
    fn no_window_closes_the_segment() {
        let mut tr = Tracker::new(cfg());
        run(&mut tr, 0, 3 * S, win("code", "a.rs"));
        let out = tr.tick(tick(4 * S, None));
        assert_eq!(spans(&out), vec![('A', 0, 4 * S)]);
        assert!(tr.current().is_none());
    }

    #[test]
    fn going_away_cuts_at_last_input_and_coming_back_records_the_away_span() {
        let mut tr = Tracker::new(cfg());
        run(&mut tr, 0, 99 * S, win("code", "a.rs"));
        // Last input at 100 s; idle grows until it crosses 180 s at 280 s.
        let mut out = Vec::new();
        for t in 100..=300 {
            let now = t * S;
            out.extend(tr.tick(Tick {
                now_ms: now,
                window: win("code", "a.rs"),
                idle_ms: now - 100 * S,
                locked: false,
            }));
        }
        assert_eq!(spans(&out), vec![('A', 0, 100 * S)]);
        assert!(tr.is_away());
        // Still away, sampled every second.
        for t in 301..400 {
            let now = t * S;
            assert!(tr
                .tick(Tick {
                    now_ms: now,
                    window: win("code", "a.rs"),
                    idle_ms: now - 100 * S,
                    locked: false,
                })
                .is_empty());
        }
        // Input again at 400 s.
        let out = tr.tick(Tick {
            now_ms: 400 * S,
            window: win("code", "a.rs"),
            idle_ms: 0,
            locked: false,
        });
        assert_eq!(spans(&out), vec![('W', 100 * S, 400 * S)]);
        assert_eq!(tr.current().unwrap().0, 400 * S);
    }

    #[test]
    fn idle_below_threshold_is_still_active() {
        let mut tr = Tracker::new(cfg());
        let mut out = Vec::new();
        for t in 0..=170 {
            out.extend(tr.tick(Tick {
                now_ms: t * S,
                window: win("vlc", "movie"),
                idle_ms: t * S,
                locked: false,
            }));
        }
        assert!(out.is_empty());
        assert!(!tr.is_away());
    }

    #[test]
    fn lock_cuts_the_segment_and_counts_as_away() {
        let mut tr = Tracker::new(cfg());
        run(&mut tr, 0, 50 * S, win("code", "a.rs"));
        let out = tr.tick(Tick {
            now_ms: 51 * S,
            window: None,
            idle_ms: S,
            locked: true,
        });
        assert_eq!(spans(&out), vec![('A', 0, 50 * S)]);
        // Sampling continues while the session is locked.
        for t in 52..=120 {
            let out = tr.tick(Tick {
                now_ms: t * S,
                window: None,
                idle_ms: (t - 50) * S,
                locked: true,
            });
            assert!(out.is_empty());
        }
        // Unlocked, input at 121 s.
        let out = tr.tick(tick(121 * S, win("code", "a.rs")));
        assert_eq!(spans(&out), vec![('W', 50 * S, 121 * S)]);
        assert_eq!(tr.current().unwrap().0, 121 * S);
    }

    #[test]
    fn sleep_gap_ends_everything_at_the_last_sample() {
        let mut tr = Tracker::new(cfg());
        run(&mut tr, 0, 60 * S, win("code", "a.rs"));
        // Machine sleeps for an hour.
        let out = tr.tick(tick(3_660 * S, win("code", "a.rs")));
        assert_eq!(spans(&out), vec![('A', 0, 60 * S)]);
        assert_eq!(tr.current().unwrap().0, 3_660 * S);
    }

    #[test]
    fn idle_after_wake_does_not_reach_back_into_the_sleep() {
        let mut tr = Tracker::new(cfg());
        run(&mut tr, 0, 60 * S, win("code", "a.rs"));
        // After waking, the OS idle counter includes the sleep.
        let out = tr.tick(Tick {
            now_ms: 3_660 * S,
            window: win("code", "a.rs"),
            idle_ms: 3_600 * S,
            locked: false,
        });
        assert_eq!(spans(&out), vec![('A', 0, 60 * S)]);
        for t in 3_661..3_700 {
            assert!(tr
                .tick(Tick {
                    now_ms: t * S,
                    window: win("code", "a.rs"),
                    idle_ms: (t - 60) * S,
                    locked: false,
                })
                .is_empty());
        }
        let out = tr.tick(tick(3_700 * S, win("code", "a.rs")));
        assert_eq!(spans(&out), vec![('W', 3_660 * S, 3_700 * S)]);
    }

    #[test]
    fn flush_while_away_writes_the_away_span() {
        let mut tr = Tracker::new(cfg());
        tr.tick(tick(0, win("code", "a.rs")));
        tr.tick(Tick {
            now_ms: S,
            window: None,
            idle_ms: 200 * S,
            locked: false,
        });
        let out = tr.flush(20 * S);
        assert_eq!(spans(&out), vec![('W', 0, 20 * S)]);
        assert!(tr.flush(30 * S).is_empty());
    }

    #[test]
    fn spans_never_overlap() {
        let mut tr = Tracker::new(cfg());
        let mut out = Vec::new();
        let mut idle = 0;
        for t in 0..2_000i64 {
            let window = match (t / 37) % 3 {
                0 => win("code", "a"),
                1 => win("chrome", "b"),
                _ => None,
            };
            idle = if t % 400 < 250 { 0 } else { idle + S };
            out.extend(tr.tick(Tick {
                now_ms: t * S,
                window,
                idle_ms: idle,
                locked: false,
            }));
        }
        out.extend(tr.flush(2_000 * S));
        let mut s = spans(&out);
        s.sort_by_key(|x| x.1);
        for pair in s.windows(2) {
            assert!(
                pair[0].2 <= pair[1].1,
                "{:?} overlaps {:?}",
                pair[0],
                pair[1]
            );
        }
        assert!(s.iter().all(|x| x.2 > x.1));
    }
}
