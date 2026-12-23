//! Shared cadence figures for frame generation pacing reports.
//!
//! XeSS FG (`xepacing`) and the layer's own presenter (`dlssfg`) each keep
//! their own clock and scheduling; this module only turns the gaps between
//! shown pictures into the same figures and wording, so runs compare.
//! Observation only: nothing here changes pacing.

/// A gap counts as on time when it lies within this many milliseconds of the
/// target interval.
pub(crate) const HIT_TOLERANCE_MS: f64 = 0.5;

/// What a window's picture-to-picture gaps came to.
pub(crate) struct GapSummary {
    /// Gaps counted (pictures shown, less the first).
    pub count: usize,
    /// Pictures per second over the window.
    pub per_second: f64,
    /// Median gap, milliseconds.
    pub median_ms: f64,
    /// 95th percentile gap, milliseconds.
    pub p95_ms: f64,
    /// Longest gap, milliseconds.
    pub max_ms: f64,
    /// Target interval the hit share is measured against, milliseconds.
    pub target_ms: f64,
    /// Share of gaps within ±[`HIT_TOLERANCE_MS`] of the target, percent.
    pub hit_percent: f64,
}

impl GapSummary {
    /// The shared middle of a `FG cadence:` line.
    pub(crate) fn describe(&self) -> String {
        format!(
            "{:.1} pictures/s over {} gaps; gap p50 {:.2} / p95 {:.2} / max {:.2} ms; within ±{:.1} ms of target {:.0}%",
            self.per_second, self.count, self.median_ms, self.p95_ms, self.max_ms, HIT_TOLERANCE_MS, self.hit_percent
        )
    }
}

/// The `share` (0..=1) percentile of `v` in milliseconds, in O(n)
/// (`select_nth_unstable`, no sort); reorders `v`. 0 for none.
pub(crate) fn percentile_ms(v: &mut [u32], share: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let at = ((v.len() - 1) as f64 * share.clamp(0.0, 1.0)).round() as usize;
    f64::from(*v.select_nth_unstable(at).1) / 1e3
}

/// Sums up `gaps` (microseconds between shown pictures) over `over_secs`,
/// against `target_ms` per picture; `None` for no gaps.
pub(crate) fn summarize(gaps: &mut [u32], over_secs: f64, target_ms: f64) -> Option<GapSummary> {
    if gaps.is_empty() {
        return None;
    }
    let count = gaps.len();
    let target_us = target_ms * 1e3;
    let hits = gaps.iter().filter(|&&us| (f64::from(us) - target_us).abs() <= HIT_TOLERANCE_MS * 1e3).count();
    let median_ms = percentile_ms(gaps, 0.5);
    let p95_ms = percentile_ms(gaps, 0.95);
    let max_ms = percentile_ms(gaps, 1.0);
    Some(GapSummary {
        count,
        per_second: count as f64 / over_secs.max(1e-3),
        median_ms,
        p95_ms,
        max_ms,
        target_ms,
        hit_percent: hits as f64 * 100.0 / count as f64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarize_reports_percentiles_and_hit_share() {
        // 20 gaps of 8.33 ms (within ±0.5 ms of 8.33), 4 of 10 ms and 1 of 30 ms.
        let mut gaps = vec![8_330u32; 20];
        gaps.extend(vec![10_000u32; 4]);
        gaps.push(30_000);
        let s = summarize(&mut gaps, 2.0, 8.33).unwrap();
        assert_eq!(s.count, 25);
        assert!((s.per_second - 12.5).abs() < 1e-9);
        assert!((s.median_ms - 8.33).abs() < 0.01, "{}", s.median_ms);
        assert!((s.p95_ms - 10.0).abs() < 0.01, "{}", s.p95_ms);
        assert!((s.max_ms - 30.0).abs() < 0.01, "{}", s.max_ms);
        // 20 of 25 within ±0.5 ms.
        assert!((s.hit_percent - 80.0).abs() < 1e-9, "{}", s.hit_percent);
        assert!(s.describe().contains("within ±0.5 ms of target 80%"), "{}", s.describe());
    }

    #[test]
    fn summarize_edge_cases() {
        assert!(summarize(&mut [], 5.0, 8.33).is_none());
        // Zero window does not divide by zero.
        let s = summarize(&mut [8_000u32], 0.0, 8.33).unwrap();
        assert!(s.per_second.is_finite());
        // Tolerance boundary is inclusive.
        let mut on = vec![7_830u32];
        assert_eq!(summarize(&mut on, 1.0, 8.33).unwrap().hit_percent, 100.0);
        let mut off = vec![7_829u32];
        assert_eq!(summarize(&mut off, 1.0, 8.33).unwrap().hit_percent, 0.0);
    }

    #[test]
    fn percentile_handles_unsorted_and_bounds() {
        let mut v = vec![5000, 1000, 3000, 2000, 4000];
        assert_eq!(percentile_ms(&mut v, 0.0), 1.0);
        assert_eq!(percentile_ms(&mut v, 0.5), 3.0);
        assert_eq!(percentile_ms(&mut v, 1.0), 5.0);
        assert_eq!(percentile_ms(&mut [], 0.5), 0.0);
    }
}
