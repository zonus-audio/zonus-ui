//! Everything about the timeline that does not touch wgpu: where things are, the GPU data as plain
//! bytes, and the labels a toolkit draws with its own text.
//!
//! Text is deliberately not in the renderer. iced 0.14 renders text with its own glyphon fork on
//! wgpu 27, and no published glyphon targets wgpu 27; text is also a toolkit concern the spike
//! should measure per candidate. The renderer returns *where* labels go; each candidate draws them.

use bytemuck::{Pod, Zeroable};
use harness::model::SpikeModel;
use harness::peaks::{LEVELS, SAMPLE_RATE};
use harness::project::{ClipId, Project, TrackId};
use harness::script::ONE_BAR_SECS;

/// What one frame shows, in **logical** pixels. The renderer multiplies by `scale` itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimelineFrame {
    pub width: f32,
    pub height: f32,
    /// Physical pixels per logical pixel.
    pub scale: f32,
    pub left_secs: f64,
    pub visible_secs: f64,
    /// Index of the track at the top edge; fractional while scrolling vertically.
    pub top_track: f32,
    pub track_height: f32,
    pub playhead_secs: f64,
}

impl TimelineFrame {
    pub const DEFAULT_TRACK_HEIGHT: f32 = 48.0;
    /// Height of the name strip at the top of a clip, in logical pixels.
    pub const NAME_STRIP: f32 = 14.0;

    pub fn secs_per_px(&self) -> f64 {
        self.visible_secs / self.width as f64
    }

    pub fn x_of(&self, secs: f64) -> f32 {
        ((secs - self.left_secs) / self.secs_per_px()) as f32
    }

    pub fn y_of_track(&self, track: u32) -> f32 {
        (track as f32 - self.top_track) * self.track_height
    }

    /// Tracks at least partly inside the frame, clamped to `tracks`.
    pub fn visible_tracks(&self, tracks: usize) -> std::ops::Range<u32> {
        let first = self.top_track.floor().max(0.0) as u32;
        let last =
            ((self.top_track + self.height / self.track_height).ceil() as u32).min(tracks as u32);
        first..last.max(first)
    }
}

/// One clip as the vertex shader reads it.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct ClipInstance {
    pub start_secs: f32,
    pub length_secs: f32,
    pub source_offset_secs: f32,
    pub track: u32,
    pub source: u32,
    /// 0xRRGGBB.
    pub colour: u32,
    /// Bit 0: being dragged.
    pub flags: u32,
}

pub const FLAG_DRAGGED: u32 = 1;

/// All clips, at the positions the model shows (the drag preview included).
pub fn clip_instances(project: &Project, model: &SpikeModel) -> Vec<ClipInstance> {
    let dragged = model.preview().map(|(c, _)| c);
    model
        .graph
        .clips()
        .iter()
        .map(|c| ClipInstance {
            start_secs: model.shown_start(c.id) as f32,
            length_secs: c.length_secs as f32,
            source_offset_secs: c.source_offset_secs as f32,
            track: c.track.0,
            source: c.source.0,
            colour: project.tracks[c.track.0 as usize].colour,
            flags: if Some(c.id) == dragged {
                FLAG_DRAGGED
            } else {
                0
            },
        })
        .collect()
}

/// What the instance buffer was built from; rebuild only when it changes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipsKey {
    pub revision: u64,
    pub preview: Option<(ClipId, u64)>,
}

impl ClipsKey {
    pub fn of(model: &SpikeModel) -> Self {
        Self {
            revision: model.graph.revision(),
            preview: model.preview().map(|(c, s)| (c, s.to_bits())),
        }
    }
}

/// Every source's peak levels packed into one `R32Uint` texture: each texel is a bucket's
/// (min, max) as two snorm16 halves, read in the shader with `unpack2x16snorm`.
///
/// A texture rather than a storage buffer, because a texture works under every device limit a
/// toolkit may have requested, including downlevel ones.
pub struct PeakAtlas {
    pub width: u32,
    pub height: u32,
    pub texels: Vec<u32>,
    /// Per `source * LEVELS + level`: (first texel, buckets, samples per bucket, channels).
    pub levels: Vec<[u32; 4]>,
}

impl PeakAtlas {
    pub fn build(project: &Project, max_width: u32) -> Self {
        let width = max_width.min(8192);
        let mut texels = Vec::new();
        let mut levels = Vec::with_capacity(project.sources.len() * LEVELS);
        for src in &project.sources {
            for level in &src.levels {
                levels.push([
                    texels.len() as u32,
                    level.buckets,
                    level.samples_per_bucket,
                    src.channels,
                ]);
                for ch in 0..src.channels {
                    for b in 0..level.buckets {
                        let (lo, hi) = level.min_max(ch, b);
                        texels.push(pack_snorm16x2(lo, hi));
                    }
                }
            }
        }
        let height = (texels.len() as u32).div_ceil(width);
        texels.resize((width * height) as usize, 0);
        Self {
            width,
            height,
            texels,
            levels,
        }
    }

    /// The level table as a texture, laid out in rows of at most `width` like the atlas.
    pub fn level_table(&self) -> (u32, u32, Vec<[u32; 4]>) {
        let width = self.width.min(self.levels.len() as u32).max(1);
        let height = (self.levels.len() as u32).div_ceil(width);
        let mut table = self.levels.clone();
        table.resize((width * height) as usize, [0; 4]);
        (width, height, table)
    }
}

/// WGSL's `pack2x16snorm`: low half is the first value.
pub fn pack_snorm16x2(a: f32, b: f32) -> u32 {
    let q = |v: f32| ((v.clamp(-1.0, 1.0) * 32767.0).round() as i16) as u16 as u32;
    q(a) | (q(b) << 16)
}

/// The uniform block of `timeline.wgsl`. Field order and padding must match it.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct FrameUniform {
    pub size: [f32; 2],
    pub scale: f32,
    pub left_secs: f32,
    pub secs_per_px: f32,
    pub top_track: f32,
    pub track_height: f32,
    pub playhead_secs: f32,
    pub sample_rate: f32,
    pub bar_secs: f32,
    pub name_strip: f32,
    pub atlas_width: u32,
    pub table_width: u32,
    pub levels: u32,
    pub _pad: [u32; 2],
}

impl FrameUniform {
    pub fn new(frame: &TimelineFrame, atlas_width: u32, table_width: u32) -> Self {
        Self {
            size: [frame.width, frame.height],
            scale: frame.scale,
            left_secs: frame.left_secs as f32,
            secs_per_px: frame.secs_per_px() as f32,
            top_track: frame.top_track,
            track_height: frame.track_height,
            playhead_secs: frame.playhead_secs as f32,
            sample_rate: SAMPLE_RATE as f32,
            bar_secs: ONE_BAR_SECS as f32,
            name_strip: TimelineFrame::NAME_STRIP,
            atlas_width,
            table_width,
            levels: LEVELS as u32,
            _pad: [0; 2],
        }
    }
}

/// A clip name for the toolkit to draw, in logical pixels relative to the timeline's top-left.
#[derive(Debug, Clone, PartialEq)]
pub struct Label<'a> {
    pub x: f32,
    pub y: f32,
    pub max_width: f32,
    pub text: &'a str,
}

/// Clips narrower than this get no name.
pub const MIN_LABEL_WIDTH: f32 = 40.0;

/// Names of the visible clips wide enough to carry one, clipped to the timeline's edges.
pub fn labels<'a>(frame: &TimelineFrame, model: &'a SpikeModel) -> Vec<Label<'a>> {
    let t1 = frame.left_secs + frame.visible_secs;
    let mut out = Vec::new();
    for track in frame.visible_tracks(model.graph.track_count()) {
        let y = frame.y_of_track(track);
        for &id in model.graph.track_clips(TrackId(track)) {
            let clip = model.graph.clip(id);
            // The shown start, so a dragged clip keeps its name.
            let start = model.shown_start(id);
            let end = start + clip.length_secs;
            if end <= frame.left_secs || start >= t1 {
                continue;
            }
            let x0 = frame.x_of(start).max(0.0);
            let x1 = frame.x_of(end).min(frame.width);
            if x1 - x0 >= MIN_LABEL_WIDTH {
                out.push(Label {
                    x: x0 + 3.0,
                    y: y + 1.0,
                    max_width: x1 - x0 - 6.0,
                    text: &clip.name,
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use harness::project::SpikeConfig;

    fn frame() -> TimelineFrame {
        TimelineFrame {
            width: 1000.0,
            height: 480.0,
            scale: 2.0,
            left_secs: 0.0,
            visible_secs: 30.0,
            top_track: 0.0,
            track_height: 48.0,
            playhead_secs: 0.0,
        }
    }

    #[test]
    fn uniform_is_the_size_wgsl_expects() {
        // 16 scalars of 4 bytes; a WGSL uniform struct rounds to 16-byte multiples.
        assert_eq!(size_of::<FrameUniform>(), 64);
        assert_eq!(size_of::<ClipInstance>(), 28);
    }

    #[test]
    fn snorm_packing_matches_wgsl() {
        assert_eq!(pack_snorm16x2(0.0, 0.0), 0);
        assert_eq!(pack_snorm16x2(1.0, -1.0), 0x8001_7FFF);
    }

    #[test]
    fn atlas_holds_every_level_of_every_source() {
        let project = Project::generate(SpikeConfig {
            sources: 4,
            ..SpikeConfig::default()
        });
        let atlas = PeakAtlas::build(&project, 8192);
        assert_eq!(atlas.levels.len(), 4 * LEVELS);
        let [first, buckets, spb, channels] = atlas.levels[LEVELS + 1]; // source 1, level 1
        let level = &project.sources[1].levels[1];
        assert_eq!((buckets, spb, channels), (level.buckets, 4096, 2));
        let (lo, hi) = level.min_max(1, 7);
        assert_eq!(
            atlas.texels[(first + buckets + 7) as usize],
            pack_snorm16x2(lo, hi),
            "channel 1 bucket 7"
        );
        assert_eq!(atlas.texels.len() as u32, atlas.width * atlas.height);
    }

    #[test]
    fn visible_tracks_stop_at_the_last_track() {
        let f = TimelineFrame {
            top_track: 60.0,
            ..frame()
        };
        assert_eq!(f.visible_tracks(64), 60..64);
    }

    #[test]
    fn labels_skip_narrow_clips() {
        let project = Project::generate(SpikeConfig::default());
        let model = SpikeModel::new(&project);
        let wide = labels(&frame(), &model);
        assert!(!wide.is_empty() && wide.iter().all(|l| l.max_width >= MIN_LABEL_WIDTH - 6.0));
        let zoomed_out = TimelineFrame {
            visible_secs: 3000.0,
            ..frame()
        };
        assert!(
            labels(&zoomed_out, &model).is_empty(),
            "at 3 s/px no clip is 40 px wide"
        );
    }
}
