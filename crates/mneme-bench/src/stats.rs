//! Small exact statistics: Wilson score intervals and the exact paired
//! McNemar test. Same definitions as the donor runner (`bench_memory_blind.py`)
//! so numbers from the two harnesses are comparable.

/// Point estimate and 95% Wilson interval, in percent. None when n == 0.
pub fn wilson(k: u64, n: u64) -> Option<(f64, f64, f64)> {
    if n == 0 {
        return None;
    }
    let z = 1.96f64;
    let p = k as f64 / n as f64;
    let nf = n as f64;
    let centre = (p + z * z / (2.0 * nf)) / (1.0 + z * z / nf);
    let half = z * (p * (1.0 - p) / nf + z * z / (4.0 * nf * nf)).sqrt() / (1.0 + z * z / nf);
    Some((
        100.0 * p,
        100.0 * (centre - half).max(0.0),
        100.0 * (centre + half).min(1.0),
    ))
}

/// Format a rate the donor way: ` 59.1% [ 52.0– 66.0]  (101/171)`.
pub fn fmt_rate(k: u64, n: u64) -> String {
    match wilson(k, n) {
        None => "   n/a".to_string(),
        Some((p, lo, hi)) => format!("{p:5.1}% [{lo:5.1}–{hi:5.1}]  ({k}/{n})"),
    }
}

/// Exact two-sided McNemar p-value from the discordant counts
/// (only_a = A right & B wrong, only_b = B right & A wrong).
pub fn mcnemar_exact(only_a: u64, only_b: u64) -> f64 {
    let n = only_a + only_b;
    if n == 0 {
        return 1.0;
    }
    let m = only_a.min(only_b);
    // sum_{i=0}^{m} C(n, i) / 2^n, computed in log space to avoid overflow.
    let mut tail = 0.0f64;
    for i in 0..=m {
        tail += log_comb(n, i).exp() / 2f64.powi(n as i32);
    }
    (2.0 * tail).min(1.0)
}

/// Deterministic xorshift64* PRNG — the bootstrap below
/// must be reproducible byte-for-byte across runs and
/// machines, so it never touches a system RNG.
pub struct XorShift(pub u64);

impl XorShift {
    pub fn new(seed: u64) -> Self {
        XorShift(if seed == 0 { 0x9E3779B97F4A7C15 } else { seed })
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545F4914F6CDD1D)
    }
    /// Uniform in [0, n).
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }
    /// Uniform in [0, 1).
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Paired bootstrap over per-item differences (MSX-132):
/// resample the paired diffs with replacement `iters`
/// times, take the percentile 95% CI of the resampled
/// means, and a two-sided bootstrap p-value for the null
/// "mean diff == 0" (twice the smaller tail mass past 0,
/// capped at 1). Returns (mean, ci_lo, ci_hi, p).
pub fn paired_bootstrap(diffs: &[f64], iters: usize, seed: u64) -> Option<(f64, f64, f64, f64)> {
    if diffs.is_empty() || iters == 0 {
        return None;
    }
    let n = diffs.len();
    let mean = diffs.iter().sum::<f64>() / n as f64;
    let mut rng = XorShift::new(seed);
    let mut means: Vec<f64> = Vec::with_capacity(iters);
    for _ in 0..iters {
        let mut s = 0.0f64;
        for _ in 0..n {
            s += diffs[rng.below(n)];
        }
        means.push(s / n as f64);
    }
    means.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let lo = means[(0.025 * iters as f64) as usize];
    let hi = means[((0.975 * iters as f64) as usize).min(iters - 1)];
    let le = means.iter().filter(|m| **m <= 0.0).count() as f64 / iters as f64;
    let ge = means.iter().filter(|m| **m >= 0.0).count() as f64 / iters as f64;
    let p = (2.0 * le.min(ge)).min(1.0);
    Some((mean, lo, hi, p))
}

/// Bootstrap 95% CI for the mean of one sample (used for
/// per-stratum recall means, MSX-138). Returns
/// (mean, ci_lo, ci_hi).
pub fn mean_bootstrap_ci(values: &[f64], iters: usize, seed: u64) -> Option<(f64, f64, f64)> {
    if values.is_empty() || iters == 0 {
        return None;
    }
    let n = values.len();
    let mean = values.iter().sum::<f64>() / n as f64;
    let mut rng = XorShift::new(seed);
    let mut means: Vec<f64> = Vec::with_capacity(iters);
    for _ in 0..iters {
        let mut s = 0.0f64;
        for _ in 0..n {
            s += values[rng.below(n)];
        }
        means.push(s / n as f64);
    }
    means.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    Some((
        mean,
        means[(0.025 * iters as f64) as usize],
        means[((0.975 * iters as f64) as usize).min(iters - 1)],
    ))
}

fn log_comb(n: u64, k: u64) -> f64 {
    log_gamma(n as f64 + 1.0) - log_gamma(k as f64 + 1.0) - log_gamma((n - k) as f64 + 1.0)
}

/// Lanczos approximation of ln Γ(x) for x > 0.
fn log_gamma(x: f64) -> f64 {
    const C: [f64; 9] = [
        0.99999999999980993,
        676.5203681218851,
        -1259.1392167224028,
        771.32342877765313,
        -176.61502916214059,
        12.507343278686905,
        -0.13857109526572012,
        9.9843695780195716e-6,
        1.5056327351493116e-7,
    ];
    if x < 0.5 {
        // Reflection.
        return (std::f64::consts::PI / (std::f64::consts::PI * x).sin()).ln() - log_gamma(1.0 - x);
    }
    let x = x - 1.0;
    let mut a = C[0];
    for i in 1..9 {
        a += C[i] / (x + i as f64);
    }
    let t = x + 7.5;
    0.5 * (2.0 * std::f64::consts::PI).ln() + (x + 0.5) * t.ln() - t + a.ln()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wilson_matches_donor_example() {
        // Donor docstring example shape: 101/171 -> 59.1% [52–66].
        let (p, lo, hi) = wilson(101, 171).unwrap();
        assert!((p - 59.1).abs() < 0.05, "p={p}");
        assert!((lo - 51.6).abs() < 0.5, "lo={lo}");
        assert!((hi - 66.2).abs() < 0.5, "hi={hi}");
    }

    #[test]
    fn paired_bootstrap_deterministic_and_sane() {
        let diffs = vec![1.0; 50];
        let (mean, lo, hi, p) = paired_bootstrap(&diffs, 500, 42).unwrap();
        assert_eq!(mean, 1.0);
        assert_eq!((lo, hi), (1.0, 1.0));
        assert_eq!(p, 0.0);
        // Same seed, same answer — byte-for-byte reproducibility.
        assert_eq!(paired_bootstrap(&diffs, 500, 42), paired_bootstrap(&diffs, 500, 42));
        let zero = vec![0.0; 10];
        let (_, _, _, p0) = paired_bootstrap(&zero, 200, 7).unwrap();
        assert_eq!(p0, 1.0);
        assert!(paired_bootstrap(&[], 100, 1).is_none());
    }

    #[test]
    fn mcnemar_known_values() {
        assert_eq!(mcnemar_exact(0, 0), 1.0);
        // 9 vs 1 discordant: two-sided exact p = 2 * (C(10,0)+C(10,1)) / 1024 = 22/1024.
        let p = mcnemar_exact(9, 1);
        assert!((p - 22.0 / 1024.0).abs() < 1e-9, "p={p}");
    }
}
