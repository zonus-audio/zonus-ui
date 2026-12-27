//! Synthetic waveform peaks with the same shape as Zonus's `WaveformPeaks`: per-channel min/max
//! over 512-sample buckets, plus three coarse levels folding 8 buckets each
//! (512 -> 4096 -> 32768 -> 262144 samples a bucket).
//!
//! The values are generated directly at bucket resolution from a deterministic envelope, so no raw
//! audio exists. Rendering cost depends on the sizes, which match the real thing; what the sound
//! is does not matter.

use crate::rng::SplitMix64;

pub const SAMPLE_RATE: u32 = 48_000;
pub const BUCKET_SAMPLES: u32 = 512;
pub const LEVEL_RATIO: u32 = 8;
/// The base level plus three coarse levels.
pub const LEVELS: usize = 4;
/// A level must contribute at least this many buckets to a query before it is coarse enough.
pub const MIN_BUCKETS_PER_QUERY: u64 = 4;

/// One resolution of a source's summary. Channel-major: `min[ch * buckets + b]`.
#[derive(Debug, Clone)]
pub struct PeakLevel {
    pub samples_per_bucket: u32,
    pub buckets: u32,
    pub min: Vec<f32>,
    pub max: Vec<f32>,
}

impl PeakLevel {
    pub fn min_max(&self, channel: u32, bucket: u32) -> (f32, f32) {
        let i = (channel * self.buckets + bucket) as usize;
        (self.min[i], self.max[i])
    }
}

/// All levels of one immutable source.
#[derive(Debug, Clone)]
pub struct SourcePeaks {
    pub channels: u32,
    pub length_samples: u64,
    pub levels: Vec<PeakLevel>,
}

impl SourcePeaks {
    /// A source of `length_secs` with drum-like hits over a noise floor, fully determined by `seed`.
    pub fn synth(seed: u64, length_secs: f64, channels: u32) -> Self {
        let length_samples = (length_secs * SAMPLE_RATE as f64).round() as u64;
        let buckets = length_samples.div_ceil(BUCKET_SAMPLES as u64) as u32;
        let mut rng = SplitMix64::new(seed);

        let mut min = vec![0.0f32; (channels * buckets) as usize];
        let mut max = vec![0.0f32; (channels * buckets) as usize];

        // Hits every 0.15-0.6 s, each decaying over ~0.3 s; per-channel level skew for stereo.
        let bucket_secs = BUCKET_SAMPLES as f64 / SAMPLE_RATE as f64;
        let floor = 0.03 + 0.05 * rng.next_f64();
        let mut next_hit = 0.0f64;
        let mut env = 0.0f64;
        for b in 0..buckets {
            let t = b as f64 * bucket_secs;
            if t >= next_hit {
                env = env.max(0.4 + 0.6 * rng.next_f64());
                next_hit = t + 0.15 + 0.45 * rng.next_f64();
            }
            env *= (-bucket_secs / 0.3).exp();
            for ch in 0..channels {
                let skew = 1.0 - 0.15 * ch as f64;
                let jitter = 0.85 + 0.3 * rng.next_f64();
                let hi = ((env * skew + floor) * jitter).min(1.0) as f32;
                let lo = -hi * (0.8 + 0.2 * rng.next_f64() as f32);
                let i = (ch * buckets + b) as usize;
                max[i] = hi;
                min[i] = lo;
            }
        }

        let mut levels = Vec::with_capacity(LEVELS);
        levels.push(PeakLevel {
            samples_per_bucket: BUCKET_SAMPLES,
            buckets,
            min,
            max,
        });
        for _ in 1..LEVELS {
            let next = fold(levels.last().unwrap(), channels);
            levels.push(next);
        }
        Self {
            channels,
            length_samples,
            levels,
        }
    }

    /// The coarsest level whose bucket still fits `MIN_BUCKETS_PER_QUERY` times in `span` samples
    /// (the span one pixel column covers). Mirrors `peakgrid::levelForSpan`.
    pub fn level_for_span(&self, span_samples: u64) -> usize {
        let mut chosen = 0;
        for (k, level) in self.levels.iter().enumerate().skip(1) {
            if level.samples_per_bucket as u64 * MIN_BUCKETS_PER_QUERY <= span_samples {
                chosen = k;
            }
        }
        chosen
    }

    /// Bytes held by all levels' min/max arrays.
    pub fn bytes(&self) -> usize {
        self.levels
            .iter()
            .map(|l| (l.min.len() + l.max.len()) * size_of::<f32>())
            .sum()
    }
}

fn fold(src: &PeakLevel, channels: u32) -> PeakLevel {
    let buckets = src.buckets.div_ceil(LEVEL_RATIO);
    let mut min = vec![0.0f32; (channels * buckets) as usize];
    let mut max = vec![0.0f32; (channels * buckets) as usize];
    for ch in 0..channels {
        for b in 0..buckets {
            let first = b * LEVEL_RATIO;
            let last = (first + LEVEL_RATIO).min(src.buckets);
            let (mut lo, mut hi) = (0.0f32, 0.0f32);
            for s in first..last {
                let (l, h) = src.min_max(ch, s);
                lo = lo.min(l);
                hi = hi.max(h);
            }
            let i = (ch * buckets + b) as usize;
            min[i] = lo;
            max[i] = hi;
        }
    }
    PeakLevel {
        samples_per_bucket: src.samples_per_bucket * LEVEL_RATIO,
        buckets,
        min,
        max,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_have_the_zonus_bucket_sizes() {
        let p = SourcePeaks::synth(1, 10.0, 2);
        let sizes: Vec<u32> = p.levels.iter().map(|l| l.samples_per_bucket).collect();
        assert_eq!(
            sizes,
            vec![512, 4096, 32768, 262144],
            "bucket sizes per level: {sizes:?}"
        );
    }

    #[test]
    fn coarse_level_bounds_its_base_buckets() {
        let p = SourcePeaks::synth(7, 5.0, 2);
        let (base, coarse) = (&p.levels[0], &p.levels[1]);
        for ch in 0..2 {
            for b in 0..base.buckets {
                let (l, h) = base.min_max(ch, b);
                let (cl, ch_) = coarse.min_max(ch, b / LEVEL_RATIO);
                assert!(
                    cl <= l && ch_ >= h,
                    "ch {ch} bucket {b}: base ({l}, {h}) outside coarse ({cl}, {ch_})"
                );
            }
        }
    }

    #[test]
    fn level_choice_follows_the_span() {
        let p = SourcePeaks::synth(3, 60.0, 2);
        let cases = [(100, 0), (2047, 0), (16384, 1), (131072, 2), (1 << 22, 3)];
        for (span, want) in cases {
            let got = p.level_for_span(span);
            assert_eq!(
                got, want,
                "span {span} samples: level {got}, expected {want}"
            );
        }
    }

    #[test]
    fn synthesis_is_deterministic() {
        let a = SourcePeaks::synth(42, 3.0, 2);
        let b = SourcePeaks::synth(42, 3.0, 2);
        assert_eq!(a.levels[0].max, b.levels[0].max);
    }
}
