//! Basic work metrics: productivity score, distraction share, focus blocks
//! and the work/break ratio for a period, and per day or week.
//!
//! The formulas are deliberately simple and documented in the README
//! ("How metrics are calculated"):
//!
//! * **productivity_score** (0..100): active time weighted by the category
//!   label (productive = 1, neutral = 0.5, distractive = 0), divided by the
//!   *categorized* active time. Uncategorized time is left out of the score;
//!   its share of the active time is reported as `uncategorized_pct`.
//! * **distraction_pct** (0..100): distractive active time / active time.
//! * **focus blocks**: a run of consecutive activity with no distractive
//!   segment and no away period, where every gap between two segments is
//!   shorter than the away threshold, lasting at least `focus_min_minutes`
//!   (default 25) from its first start to its last end. Uncategorized and
//!   neutral activity can be part of a block. `focus_pct` = active time
//!   inside focus blocks / active time. Blocks are cut at period edges.
//! * **work/break**: `work_ms` is active time, `break_ms` the time of breaks
//!   that were completed or finished early (from the break history, clipped
//!   to the period); `ratio` = work_ms / break_ms and `minutes_per_break` =
//!   active minutes / number of such breaks, both `None` without breaks.
//!
//! The open (not yet written) segment and the away period in progress are
//! included.

use super::activity::{away_spans, category_map, events_with_live, LiveSnapshot};
use super::category_admin::{sql, DataResult};
use super::days::{day_range, format_day, parse_day, week_start};
use super::schema::Label;
use super::Database;
use crate::breaks::Outcome;
use chrono::Duration;
use serde::{Deserialize, Serialize};

pub const DEFAULT_FOCUS_MIN_MINUTES: u32 = 25;

/// `metrics` section of `config.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MetricsConfig {
    /// Shortest stretch that counts as a focus block.
    pub focus_min_minutes: u32,
}

impl Default for MetricsConfig {
    fn default() -> Self {
        Self {
            focus_min_minutes: DEFAULT_FOCUS_MIN_MINUTES,
        }
    }
}

impl MetricsConfig {
    pub fn sanitized(mut self) -> Self {
        self.focus_min_minutes = self.focus_min_minutes.clamp(5, 240);
        self
    }

    pub fn focus_min_ms(&self) -> i64 {
        i64::from(self.focus_min_minutes) * 60_000
    }
}

/// One activity segment for the calculation. `label` is `None` for
/// activity no category rule matched.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seg {
    pub start: i64,
    pub end: i64,
    pub label: Option<Label>,
}

/// Everything the calculation needs for one period, already clipped to it.
#[derive(Debug, Clone, Default)]
pub struct Input {
    pub segs: Vec<Seg>,
    /// Away periods.
    pub away: Vec<(i64, i64)>,
    /// Completed or finished-early breaks.
    pub breaks: Vec<(i64, i64)>,
    /// A gap this long or longer between two segments ends a focus block
    /// (the away threshold).
    pub max_gap_ms: i64,
    pub focus_min_ms: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct FocusMetrics {
    pub start: i64,
    pub end: i64,
    pub active_ms: i64,
    pub productive_ms: i64,
    pub neutral_ms: i64,
    pub distractive_ms: i64,
    pub uncategorized_ms: i64,
    /// 0..100; `None` without categorized activity.
    pub productivity_score: Option<f64>,
    /// Share of active time with no category, 0..100.
    pub uncategorized_pct: Option<f64>,
    /// 0..100; `None` without activity.
    pub distraction_pct: Option<f64>,
    /// Active time inside focus blocks.
    pub focus_ms: i64,
    /// 0..100; `None` without activity.
    pub focus_pct: Option<f64>,
    pub focus_blocks: u32,
    /// Longest focus block, first start to last end.
    pub longest_focus_ms: i64,
    pub focus_min_minutes: u32,
    pub work_ms: i64,
    pub break_ms: i64,
    pub break_count: u32,
    /// work_ms / break_ms; `None` without breaks.
    pub ratio: Option<f64>,
    /// Active minutes per break; `None` without breaks.
    pub minutes_per_break: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MetricsPoint {
    /// First local day of the period (`YYYY-MM-DD`).
    pub period: String,
    #[serde(flatten)]
    pub metrics: FocusMetrics,
}

fn pct(part: i64, whole: i64) -> Option<f64> {
    (whole > 0).then(|| part as f64 * 100.0 / whole as f64)
}

fn overlaps(spans: &[(i64, i64)], from: i64, to: i64) -> bool {
    spans.iter().any(|&(s, e)| s < to && e > from)
}

/// The metrics of one period. `start`/`end` are only copied into the
/// result; the input must already be clipped.
pub fn compute(start: i64, end: i64, input: &Input) -> FocusMetrics {
    let mut m = FocusMetrics {
        start,
        end,
        focus_min_minutes: (input.focus_min_ms / 60_000) as u32,
        ..FocusMetrics::default()
    };
    let mut segs: Vec<Seg> = input
        .segs
        .iter()
        .copied()
        .filter(|s| s.end > s.start)
        .collect();
    segs.sort_by_key(|s| (s.start, s.end));

    for s in &segs {
        let ms = s.end - s.start;
        m.active_ms += ms;
        match s.label {
            Some(Label::Productive) => m.productive_ms += ms,
            Some(Label::Neutral) => m.neutral_ms += ms,
            Some(Label::Distracting) => m.distractive_ms += ms,
            None => m.uncategorized_ms += ms,
        }
    }
    let categorized = m.active_ms - m.uncategorized_ms;
    m.productivity_score = (categorized > 0)
        .then(|| (m.productive_ms as f64 + 0.5 * m.neutral_ms as f64) * 100.0 / categorized as f64);
    m.uncategorized_pct = pct(m.uncategorized_ms, m.active_ms);
    m.distraction_pct = pct(m.distractive_ms, m.active_ms);

    // Focus blocks: (first start, last end, active ms) of the open run.
    let mut run: Option<(i64, i64, i64)> = None;
    let close = |run: &mut Option<(i64, i64, i64)>, m: &mut FocusMetrics| {
        if let Some((from, to, active)) = run.take() {
            let span = to - from;
            if span >= input.focus_min_ms {
                m.focus_blocks += 1;
                m.focus_ms += active;
                m.longest_focus_ms = m.longest_focus_ms.max(span);
            }
        }
    };
    for s in &segs {
        if s.label == Some(Label::Distracting) {
            close(&mut run, &mut m);
            continue;
        }
        let joins = match run {
            Some((_, to, _)) => {
                s.start - to < input.max_gap_ms && !overlaps(&input.away, to, s.start.max(to))
            }
            None => false,
        };
        if !joins {
            close(&mut run, &mut m);
        }
        let ms = s.end - s.start;
        run = Some(match run {
            Some((from, to, active)) if joins => (from, to.max(s.end), active + ms),
            _ => (s.start, s.end, ms),
        });
    }
    close(&mut run, &mut m);
    m.focus_pct = pct(m.focus_ms, m.active_ms);

    m.work_ms = m.active_ms;
    for &(s, e) in &input.breaks {
        if e > s {
            m.break_ms += e - s;
            m.break_count += 1;
        }
    }
    if m.break_ms > 0 {
        m.ratio = Some(m.work_ms as f64 / m.break_ms as f64);
        m.minutes_per_break = Some(m.work_ms as f64 / 60_000.0 / f64::from(m.break_count));
    }
    m
}

fn clip_spans(spans: &[(i64, i64)], lo: i64, hi: i64) -> Vec<(i64, i64)> {
    spans
        .iter()
        .filter_map(|&(s, e)| {
            let (s, e) = (s.max(lo), e.min(hi));
            (e > s).then_some((s, e))
        })
        .collect()
}

/// Local period starts for `start_date ..= end_date` and their bounds
/// (one more bound than starts).
fn periods(start_date: &str, end_date: &str, group: &str) -> DataResult<Vec<(String, i64, i64)>> {
    let first = parse_day(start_date)?;
    let last = parse_day(end_date)?;
    if last < first {
        return Ok(Vec::new());
    }
    if (last - first).num_days() > 3 * 366 {
        return Err("range is longer than three years".into());
    }
    let step = match group {
        "day" => Duration::days(1),
        "week" => Duration::weeks(1),
        other => return Err(format!("unknown group '{other}', expected day or week")),
    };
    let mut d = if group == "week" {
        week_start(first)
    } else {
        first
    };
    let mut out = Vec::new();
    while d <= last {
        let next = d + step;
        out.push((format_day(d), day_range(d).0, day_range(next).0));
        d = next;
    }
    Ok(out)
}

/// Segments, away spans and break spans of a range.
type Raw = (Vec<Seg>, Vec<(i64, i64)>, Vec<(i64, i64)>);

impl Database {
    fn metrics_input(&self, live: Option<&LiveSnapshot>, start: i64, end: i64) -> DataResult<Raw> {
        let conn = self.conn();
        let cats = category_map(&conn).map_err(sql)?;
        let segs = events_with_live(&conn, live, start, end)
            .map_err(sql)?
            .into_iter()
            .map(|e| Seg {
                start: e.started_at,
                end: e.ended_at,
                label: e.category_id.and_then(|id| cats.get(&id)).map(|c| c.label),
            })
            .collect();
        let away = away_spans(&conn, live, start, end).map_err(sql)?;
        drop(conn);
        let breaks = self
            .break_history(start, end)
            .map_err(sql)?
            .into_iter()
            .filter(|b| matches!(b.outcome, Outcome::Completed | Outcome::FinishedEarly))
            .filter_map(|b| b.started_at.map(|s| (s, b.ended_at)))
            .collect();
        Ok((segs, away, breaks))
    }

    /// Metrics for `[start, end)`.
    pub fn get_focus_metrics(
        &self,
        live: Option<&LiveSnapshot>,
        start: i64,
        end: i64,
        max_gap_ms: i64,
        cfg: &MetricsConfig,
    ) -> DataResult<FocusMetrics> {
        if end <= start {
            return Ok(FocusMetrics {
                start,
                end,
                focus_min_minutes: cfg.focus_min_minutes,
                ..FocusMetrics::default()
            });
        }
        let (segs, away, breaks) = self.metrics_input(live, start, end)?;
        Ok(compute(
            start,
            end,
            &Input {
                segs,
                away,
                breaks: clip_spans(&breaks, start, end),
                max_gap_ms,
                focus_min_ms: cfg.focus_min_ms(),
            },
        ))
    }

    /// Metrics per local day or week (`group` = `day` | `week`, weeks start
    /// on Monday) for the local days `start_date ..= end_date`.
    pub fn get_metrics_series(
        &self,
        live: Option<&LiveSnapshot>,
        start_date: &str,
        end_date: &str,
        group: &str,
        max_gap_ms: i64,
        cfg: &MetricsConfig,
    ) -> DataResult<Vec<MetricsPoint>> {
        let periods = periods(start_date, end_date, group)?;
        let (Some(first), Some(last)) = (periods.first(), periods.last()) else {
            return Ok(Vec::new());
        };
        let (lo, hi) = (first.1, last.2);
        let (segs, away, breaks) = self.metrics_input(live, lo, hi)?;
        Ok(periods
            .into_iter()
            .map(|(period, s, e)| {
                let input = Input {
                    segs: segs
                        .iter()
                        .filter_map(|g| {
                            let (a, b) = (g.start.max(s), g.end.min(e));
                            (b > a).then_some(Seg {
                                start: a,
                                end: b,
                                label: g.label,
                            })
                        })
                        .collect(),
                    away: clip_spans(&away, s, e),
                    breaks: clip_spans(&breaks, s, e),
                    max_gap_ms,
                    focus_min_ms: cfg.focus_min_ms(),
                };
                MetricsPoint {
                    period,
                    metrics: compute(s, e, &input),
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60_000;

    fn seg(from_min: i64, to_min: i64, label: Option<Label>) -> Seg {
        Seg {
            start: from_min * MIN,
            end: to_min * MIN,
            label,
        }
    }

    fn input(segs: Vec<Seg>) -> Input {
        Input {
            segs,
            away: Vec::new(),
            breaks: Vec::new(),
            max_gap_ms: 3 * MIN,
            focus_min_ms: 25 * MIN,
        }
    }

    const P: Option<Label> = Some(Label::Productive);
    const N: Option<Label> = Some(Label::Neutral);
    const D: Option<Label> = Some(Label::Distracting);
    const U: Option<Label> = None;

    #[test]
    fn productivity_weights_labels_and_leaves_out_uncategorized() {
        // 60 min productive, 20 neutral, 20 distractive, 20 uncategorized.
        let m = compute(
            0,
            200 * MIN,
            &input(vec![
                seg(0, 60, P),
                seg(60, 80, N),
                seg(80, 100, D),
                seg(100, 120, U),
            ]),
        );
        assert_eq!(m.active_ms, 120 * MIN);
        // (60 + 0.5 * 20 + 0 * 20) / 100 categorized minutes = 70.
        assert!((m.productivity_score.unwrap() - 70.0).abs() < 1e-9);
        assert!((m.uncategorized_pct.unwrap() - 100.0 / 6.0).abs() < 1e-9);
        assert!((m.distraction_pct.unwrap() - 100.0 / 6.0).abs() < 1e-9);
    }

    #[test]
    fn no_activity_gives_no_scores() {
        let m = compute(0, 100, &input(Vec::new()));
        assert_eq!(m.productivity_score, None);
        assert_eq!(m.distraction_pct, None);
        assert_eq!(m.focus_pct, None);
        assert_eq!(m.ratio, None);
        let m = compute(0, 100 * MIN, &input(vec![seg(0, 30, U)]));
        assert_eq!(m.productivity_score, None, "only uncategorized time");
        assert_eq!(m.uncategorized_pct, Some(100.0));
    }

    #[test]
    fn focus_block_needs_25_minutes_without_distraction() {
        // 0-30 productive (a block), 30-40 distractive, 40-60 productive
        // (20 min: too short).
        let m = compute(
            0,
            100 * MIN,
            &input(vec![seg(0, 30, P), seg(30, 40, D), seg(40, 60, P)]),
        );
        assert_eq!(m.focus_blocks, 1);
        assert_eq!(m.focus_ms, 30 * MIN);
        assert_eq!(m.longest_focus_ms, 30 * MIN);
        assert!((m.focus_pct.unwrap() - 50.0).abs() < 1e-9);
    }

    #[test]
    fn short_gaps_join_a_block_long_gaps_and_away_split_it() {
        // Two 15-min segments with a 2-min gap: one 32-min block.
        let m = compute(0, 100 * MIN, &input(vec![seg(0, 15, P), seg(17, 32, N)]));
        assert_eq!(m.focus_blocks, 1);
        assert_eq!(m.focus_ms, 30 * MIN);
        assert_eq!(m.longest_focus_ms, 32 * MIN);
        // A 5-min gap (over the 3-min away threshold): two short runs.
        let m = compute(0, 100 * MIN, &input(vec![seg(0, 15, P), seg(20, 35, P)]));
        assert_eq!(m.focus_blocks, 0);
        // A 2-min gap that is an away period: split too.
        let mut i = input(vec![seg(0, 15, P), seg(17, 32, P)]);
        i.away = vec![(15 * MIN, 17 * MIN)];
        assert_eq!(compute(0, 100 * MIN, &i).focus_blocks, 0);
    }

    #[test]
    fn uncategorized_time_can_be_focus() {
        let m = compute(0, 100 * MIN, &input(vec![seg(0, 26, U)]));
        assert_eq!(m.focus_blocks, 1);
    }

    #[test]
    fn work_break_ratio() {
        let mut i = input(vec![seg(0, 120, P)]);
        i.breaks = vec![(30 * MIN, 35 * MIN), (90 * MIN, 95 * MIN)];
        let m = compute(0, 200 * MIN, &i);
        assert_eq!(m.work_ms, 120 * MIN);
        assert_eq!(m.break_ms, 10 * MIN);
        assert_eq!(m.break_count, 2);
        assert!((m.ratio.unwrap() - 12.0).abs() < 1e-9);
        assert!((m.minutes_per_break.unwrap() - 60.0).abs() < 1e-9);
    }

    #[test]
    fn config_default_and_clamp() {
        assert_eq!(MetricsConfig::default().focus_min_minutes, 25);
        let c = MetricsConfig {
            focus_min_minutes: 1,
        }
        .sanitized();
        assert_eq!(c.focus_min_minutes, 5);
    }

    #[test]
    fn database_metrics_include_breaks_and_series_split_by_day() {
        use crate::breaks::scheduler::BreakRecord;
        use crate::breaks::BreakKind;
        use crate::db::events::AppEventRow;
        let db = Database::open_in_memory().unwrap();
        let (d0, _) = day_range(parse_day("2026-03-02").unwrap());
        let row = |s: i64, e: i64, cat: Option<i64>| AppEventRow {
            started_at: d0 + s * MIN,
            ended_at: d0 + e * MIN,
            app: "code.exe".into(),
            exe_path: None,
            process_id: None,
            window_title: None,
            url: None,
            domain: None,
            category_id: cat,
            productivity_score: 0.5,
        };
        // Category 1 (Development) is productive in the starter set.
        db.insert_app_event(&row(600, 660, Some(1))).unwrap();
        db.insert_app_event(&row(24 * 60 + 600, 24 * 60 + 610, Some(1)))
            .unwrap();
        db.insert_break(&BreakRecord {
            kind: BreakKind::Short,
            scheduled_at: d0 + 630 * MIN,
            started_at: Some(d0 + 630 * MIN),
            ended_at: d0 + 635 * MIN,
            outcome: Outcome::Completed,
            postpone_count: 0,
            planned_secs: 300,
        })
        .unwrap();
        let cfg = MetricsConfig::default();
        let m = db
            .get_focus_metrics(None, d0, d0 + 24 * 60 * MIN, 3 * MIN, &cfg)
            .unwrap();
        assert_eq!(m.active_ms, 60 * MIN);
        assert_eq!(m.productivity_score, Some(100.0));
        assert_eq!(m.focus_blocks, 1);
        assert_eq!(m.break_ms, 5 * MIN);
        assert!((m.ratio.unwrap() - 12.0).abs() < 1e-9);

        let s = db
            .get_metrics_series(None, "2026-03-02", "2026-03-03", "day", 3 * MIN, &cfg)
            .unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].period, "2026-03-02");
        assert_eq!(s[1].metrics.active_ms, 10 * MIN);
        assert_eq!(s[1].metrics.focus_blocks, 0);
        assert_eq!(s[1].metrics.ratio, None);
        let w = db
            .get_metrics_series(None, "2026-03-02", "2026-03-08", "week", 3 * MIN, &cfg)
            .unwrap();
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].metrics.active_ms, 70 * MIN);
    }
}
