//! The synthetic project every candidate draws: 64 tracks x 32 clips over 256 shared sources.
//!
//! Everything here is immutable after generation except clip positions, which live in the
//! [`ClipGraph`](crate::graph::ClipGraph) so that edits go through the transaction log.

use std::sync::Arc;

use crate::peaks::SourcePeaks;
use crate::rng::SplitMix64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TrackId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClipId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SourceId(pub u32);

#[derive(Debug, Clone)]
pub struct SpikeConfig {
    pub tracks: u32,
    pub clips_per_track: u32,
    pub sources: u32,
    pub source_secs: f64,
    pub channels: u32,
    pub seed: u64,
}

impl Default for SpikeConfig {
    /// The spike's scenario.
    fn default() -> Self {
        Self {
            tracks: 64,
            clips_per_track: 32,
            sources: 256,
            source_secs: 60.0,
            channels: 2,
            seed: 0x5A0_2026,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Track {
    pub id: TrackId,
    pub name: String,
    /// Packed 0xRRGGBB, as Zonus stores colours.
    pub colour: u32,
}

#[derive(Debug, Clone)]
pub struct Clip {
    pub id: ClipId,
    pub track: TrackId,
    pub source: SourceId,
    pub name: String,
    pub start_secs: f64,
    pub length_secs: f64,
    /// Where in the source the clip's first sample is.
    pub source_offset_secs: f64,
}

impl Clip {
    pub fn end_secs(&self) -> f64 {
        self.start_secs + self.length_secs
    }
}

#[derive(Debug, Clone)]
pub struct Project {
    pub config: SpikeConfig,
    pub tracks: Vec<Track>,
    pub sources: Vec<Arc<SourcePeaks>>,
    /// The clips as generated. The live positions are in the graph.
    pub clips: Vec<Clip>,
    /// End of the last clip.
    pub length_secs: f64,
}

impl Project {
    pub fn generate(config: SpikeConfig) -> Self {
        let mut rng = SplitMix64::new(config.seed);

        let sources = (0..config.sources)
            .map(|s| {
                Arc::new(SourcePeaks::synth(
                    config.seed ^ ((s as u64 + 1) * 0x1000_0001),
                    config.source_secs,
                    config.channels,
                ))
            })
            .collect::<Vec<_>>();

        let tracks = (0..config.tracks)
            .map(|t| Track {
                id: TrackId(t),
                name: format!("Track {}", t + 1),
                colour: palette(t),
            })
            .collect::<Vec<_>>();

        let mut clips = Vec::with_capacity((config.tracks * config.clips_per_track) as usize);
        let mut length_secs = 0.0f64;
        for track in &tracks {
            let mut t = rng.range(0.0, 4.0);
            for c in 0..config.clips_per_track {
                let length = rng.range(3.0, 12.0);
                let offset = rng.range(0.0, config.source_secs - length);
                let source = SourceId((rng.next_u64() % config.sources as u64) as u32);
                clips.push(Clip {
                    id: ClipId(clips.len() as u32),
                    track: track.id,
                    source,
                    name: format!("{} {}", track.name, c + 1),
                    start_secs: t,
                    length_secs: length,
                    source_offset_secs: offset,
                });
                t += length + rng.range(0.0, 2.0);
            }
            length_secs = length_secs.max(t);
        }

        Self {
            config,
            tracks,
            sources,
            clips,
            length_secs,
        }
    }

    pub fn peak_bytes(&self) -> usize {
        self.sources.iter().map(|s| s.bytes()).sum()
    }
}

fn palette(i: u32) -> u32 {
    const COLOURS: [u32; 8] = [
        0x4F8EDB, 0xD9644A, 0x5DB36B, 0xC9A43B, 0x9A6CD1, 0x3FB5B0, 0xD45C9A, 0x8C8C8C,
    ];
    COLOURS[(i as usize) % COLOURS.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_project_has_the_scenario_size() {
        let p = Project::generate(SpikeConfig::default());
        assert_eq!(p.tracks.len(), 64);
        assert_eq!(p.clips.len(), 2048, "clips: {}", p.clips.len());
        assert_eq!(p.sources.len(), 256);
        assert!(
            p.length_secs > 250.0 && p.length_secs < 400.0,
            "project length {} s",
            p.length_secs
        );
    }

    #[test]
    fn clips_on_a_track_do_not_overlap() {
        let p = Project::generate(SpikeConfig::default());
        for pair in p.clips.windows(2).filter(|w| w[0].track == w[1].track) {
            assert!(
                pair[1].start_secs >= pair[0].end_secs(),
                "{} ends {} after {} starts {}",
                pair[0].name,
                pair[0].end_secs(),
                pair[1].name,
                pair[1].start_secs
            );
        }
    }
}
