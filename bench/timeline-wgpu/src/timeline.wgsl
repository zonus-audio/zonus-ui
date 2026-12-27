// The timeline: lane backgrounds and bar lines, clips with waveforms, the playhead.
//
// Coordinates: the caller sets the viewport to the timeline's rectangle, so NDC covers exactly the
// timeline. Everything is computed in logical pixels relative to its top-left (`local`), carried
// to the fragment stage as a varying; @builtin(position) is framebuffer-relative and is not used.

struct Frame {
    size: vec2<f32>,
    scale: f32,
    left_secs: f32,
    secs_per_px: f32,
    top_track: f32,
    track_height: f32,
    playhead_secs: f32,
    sample_rate: f32,
    bar_secs: f32,
    name_strip: f32,
    atlas_width: u32,
    table_width: u32,
    levels: u32,
    _pad0: u32,
    _pad1: u32,
};

@group(0) @binding(0) var<uniform> frame: Frame;
// Each texel: one bucket's (min, max) as two snorm16 halves.
@group(0) @binding(1) var atlas: texture_2d<u32>;
// Per source * levels + level: (first texel, buckets, samples per bucket, channels).
@group(0) @binding(2) var table: texture_2d<u32>;

const MIN_BUCKETS_PER_QUERY: u32 = 4u;
const MAX_BUCKETS_PER_PIXEL: u32 = 64u;

fn to_ndc(local: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(local.x / frame.size.x * 2.0 - 1.0, 1.0 - local.y / frame.size.y * 2.0, 0.0, 1.0);
}

fn rgb(c: u32) -> vec3<f32> {
    return vec3<f32>(f32((c >> 16u) & 255u), f32((c >> 8u) & 255u), f32(c & 255u)) / 255.0;
}

fn quad_corner(i: u32) -> vec2<f32> {
    // Two triangles: (0,0) (1,0) (0,1) / (0,1) (1,0) (1,1)
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
    );
    return corners[i];
}

// ---------------------------------------------------------------- background

struct BgOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
};

@vertex
fn bg_vs(@builtin(vertex_index) i: u32) -> BgOut {
    let local = quad_corner(i) * frame.size;
    var out: BgOut;
    out.position = to_ndc(local);
    out.local = local;
    return out;
}

@fragment
fn bg_fs(in: BgOut) -> @location(0) vec4<f32> {
    let track = floor(in.local.y / frame.track_height + frame.top_track);
    let odd = (i32(track) & 1) == 1;
    var colour = select(vec3<f32>(0.13, 0.135, 0.145), vec3<f32>(0.115, 0.12, 0.13), odd);

    // Bar lines, thinned to every 4th or 16th bar when they would be closer than 8 px.
    var bar = frame.bar_secs;
    if bar / frame.secs_per_px < 8.0 { bar = bar * 4.0; }
    if bar / frame.secs_per_px < 8.0 { bar = bar * 4.0; }
    let t = frame.left_secs + in.local.x * frame.secs_per_px;
    let px_from_line = abs(t - round(t / bar) * bar) / frame.secs_per_px;
    if px_from_line * frame.scale < 0.5 {
        colour = colour + vec3<f32>(0.06);
    }
    return vec4<f32>(colour, 1.0);
}

// ---------------------------------------------------------------- clips

struct ClipIn {
    @location(0) start_secs: f32,
    @location(1) length_secs: f32,
    @location(2) source_offset_secs: f32,
    @location(3) track: u32,
    @location(4) source: u32,
    @location(5) colour: u32,
    @location(6) flags: u32,
};

struct ClipOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) top: f32,
    @location(2) @interpolate(flat) start_secs: f32,
    @location(3) @interpolate(flat) source_offset_secs: f32,
    @location(4) @interpolate(flat) source: u32,
    @location(5) @interpolate(flat) colour: u32,
    @location(6) @interpolate(flat) flags: u32,
};

@vertex
fn clip_vs(@builtin(vertex_index) i: u32, clip: ClipIn) -> ClipOut {
    var out: ClipOut;
    let x0 = (clip.start_secs - frame.left_secs) / frame.secs_per_px;
    let x1 = (clip.start_secs + clip.length_secs - frame.left_secs) / frame.secs_per_px;
    let y0 = (f32(clip.track) - frame.top_track) * frame.track_height + 1.0;
    let y1 = y0 + frame.track_height - 2.0;

    let off_screen = x1 < 0.0 || x0 > frame.size.x || y1 < 0.0 || y0 > frame.size.y;
    // Clamp so a long clip at extreme zoom does not produce coordinates f32 cannot rasterise well.
    let lo = vec2<f32>(clamp(x0, -1.0, frame.size.x + 1.0), y0);
    let hi = vec2<f32>(clamp(x1, -1.0, frame.size.x + 1.0), y1);
    let local = select(mix(lo, hi, quad_corner(i)), vec2<f32>(0.0), off_screen);

    out.position = to_ndc(local);
    out.local = local;
    out.top = y0;
    out.start_secs = clip.start_secs;
    out.source_offset_secs = clip.source_offset_secs;
    out.source = clip.source;
    out.colour = clip.colour;
    out.flags = clip.flags;
    return out;
}

fn level_entry(source: u32, level: u32) -> vec4<u32> {
    let idx = source * frame.levels + level;
    return textureLoad(table, vec2<u32>(idx % frame.table_width, idx / frame.table_width), 0);
}

fn bucket(entry: vec4<u32>, channel: u32, b: u32) -> vec2<f32> {
    let texel = entry.x + channel * entry.y + b;
    let raw = textureLoad(atlas, vec2<u32>(texel % frame.atlas_width, texel / frame.atlas_width), 0).r;
    return unpack2x16snorm(raw);
}

@fragment
fn clip_fs(in: ClipOut) -> @location(0) vec4<f32> {
    let base = rgb(in.colour);
    let dragged = (in.flags & 1u) != 0u;
    let body = select(base * 0.45, base * 0.65, dragged);
    let ly = in.local.y - in.top;
    if ly < frame.name_strip {
        return vec4<f32>(select(base * 0.8, base, dragged), 1.0);
    }

    // Which channel's half, and the amplitude this pixel row stands for (+1 at the top).
    let h = frame.track_height - 2.0 - frame.name_strip;
    let wy = (ly - frame.name_strip) / h;
    let channel = select(0u, 1u, wy >= 0.5);
    let amp = ((f32(channel) + 0.5) * 0.5 - wy) * 4.0;

    // The source samples one physical pixel column covers.
    let secs = frame.left_secs + in.local.x * frame.secs_per_px;
    let s0 = (secs - in.start_secs + in.source_offset_secs) * frame.sample_rate;
    let span = frame.secs_per_px / frame.scale * frame.sample_rate;
    if s0 < 0.0 {
        return vec4<f32>(body, 1.0);
    }

    var level = 0u;
    for (var k = 1u; k < frame.levels; k = k + 1u) {
        if f32(level_entry(in.source, k).z * MIN_BUCKETS_PER_QUERY) <= span {
            level = k;
        }
    }
    let entry = level_entry(in.source, level);
    let spb = f32(entry.z);
    let b0 = u32(s0 / spb);
    let b1 = min(min(max(b0 + 1u, u32(ceil((s0 + span) / spb))), entry.y), b0 + MAX_BUCKETS_PER_PIXEL);
    if b0 >= entry.y {
        return vec4<f32>(body, 1.0);
    }

    var lo = 0.0;
    var hi = 0.0;
    for (var b = b0; b < b1; b = b + 1u) {
        let v = bucket(entry, channel, b);
        lo = min(lo, v.x);
        hi = max(hi, v.y);
    }
    let inside = amp >= lo && amp <= hi;
    let wave = mix(base, vec3<f32>(1.0), 0.55);
    return vec4<f32>(select(body, wave, inside), 1.0);
}

// ---------------------------------------------------------------- playhead

@vertex
fn playhead_vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = (frame.playhead_secs - frame.left_secs) / frame.secs_per_px;
    let width = max(1.5, 1.0 / frame.scale);
    let c = quad_corner(i);
    return to_ndc(vec2<f32>(x - width * 0.5 + c.x * width, c.y * frame.size.y));
}

@fragment
fn playhead_fs() -> @location(0) vec4<f32> {
    return vec4<f32>(0.95, 0.95, 0.9, 1.0);
}
