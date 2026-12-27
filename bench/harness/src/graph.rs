//! A minimal stand-in for the box-graph: clip positions, a transaction log, undo and redo, and a
//! revision counter with a change set per edit (the app's "granular notify").
//!
//! Enough for "commit one edit, then undo it" to take the path a real app would. Nothing more.

use crate::project::{Clip, ClipId, TrackId};

/// What one transaction (or its undo/redo) changed.
#[derive(Debug, Clone, PartialEq)]
pub struct ChangeSet {
    /// The graph's revision after the change.
    pub revision: u64,
    pub clips: Vec<ClipId>,
    /// Tracks whose clip list order may have changed.
    pub tracks: Vec<TrackId>,
}

#[derive(Debug, Clone)]
enum Op {
    SetStart { clip: ClipId, old: f64, new: f64 },
}

#[derive(Debug, Clone)]
struct Transaction {
    ops: Vec<Op>,
}

#[derive(Debug, Clone)]
pub struct ClipGraph {
    clips: Vec<Clip>,
    /// Per track, clip ids sorted by start.
    by_track: Vec<Vec<ClipId>>,
    revision: u64,
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
}

impl ClipGraph {
    pub fn new(clips: Vec<Clip>, tracks: usize) -> Self {
        assert!(
            clips.iter().enumerate().all(|(i, c)| c.id.0 as usize == i),
            "clip ids must be dense indices"
        );
        let mut graph = Self {
            clips,
            by_track: vec![Vec::new(); tracks],
            revision: 0,
            undo: Vec::new(),
            redo: Vec::new(),
        };
        for c in &graph.clips {
            graph.by_track[c.track.0 as usize].push(c.id);
        }
        for t in 0..tracks {
            graph.sort_track(t);
        }
        graph
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn clip(&self, id: ClipId) -> &Clip {
        &self.clips[id.0 as usize]
    }

    pub fn clips(&self) -> &[Clip] {
        &self.clips
    }

    pub fn track_count(&self) -> usize {
        self.by_track.len()
    }

    pub fn track_clips(&self, track: TrackId) -> &[ClipId] {
        &self.by_track[track.0 as usize]
    }

    /// Clips on `track` that overlap `[t0, t1)`, in start order.
    pub fn clips_in_range(&self, track: TrackId, t0: f64, t1: f64) -> impl Iterator<Item = &Clip> {
        self.track_clips(track)
            .iter()
            .map(|&id| self.clip(id))
            .filter(move |c| c.start_secs < t1 && c.end_secs() > t0)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// One undoable step: move `clip` to start at `new_start`.
    pub fn move_clip(&mut self, clip: ClipId, new_start: f64) -> ChangeSet {
        let old = self.clip(clip).start_secs;
        let tx = Transaction {
            ops: vec![Op::SetStart {
                clip,
                old,
                new: new_start,
            }],
        };
        let changes = self.apply(&tx, false);
        self.undo.push(tx);
        self.redo.clear();
        changes
    }

    pub fn undo(&mut self) -> Option<ChangeSet> {
        let tx = self.undo.pop()?;
        let changes = self.apply(&tx, true);
        self.redo.push(tx);
        Some(changes)
    }

    pub fn redo(&mut self) -> Option<ChangeSet> {
        let tx = self.redo.pop()?;
        let changes = self.apply(&tx, false);
        self.undo.push(tx);
        Some(changes)
    }

    fn apply(&mut self, tx: &Transaction, inverse: bool) -> ChangeSet {
        let mut clips = Vec::new();
        let mut tracks = Vec::new();
        let ops: Box<dyn Iterator<Item = &Op>> = if inverse {
            Box::new(tx.ops.iter().rev())
        } else {
            Box::new(tx.ops.iter())
        };
        for op in ops {
            match *op {
                Op::SetStart { clip, old, new } => {
                    let c = &mut self.clips[clip.0 as usize];
                    c.start_secs = if inverse { old } else { new };
                    clips.push(clip);
                    if !tracks.contains(&c.track) {
                        tracks.push(c.track);
                    }
                }
            }
        }
        for t in &tracks {
            self.sort_track(t.0 as usize);
        }
        self.revision += 1;
        ChangeSet {
            revision: self.revision,
            clips,
            tracks,
        }
    }

    fn sort_track(&mut self, track: usize) {
        let clips = &self.clips;
        self.by_track[track].sort_by(|a, b| {
            clips[a.0 as usize]
                .start_secs
                .total_cmp(&clips[b.0 as usize].start_secs)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Project, SpikeConfig};

    fn graph() -> ClipGraph {
        let p = Project::generate(SpikeConfig::default());
        ClipGraph::new(p.clips, p.tracks.len())
    }

    #[test]
    fn move_undo_redo_round_trips() {
        let mut g = graph();
        let id = ClipId(5);
        let before = g.clip(id).start_secs;

        let c = g.move_clip(id, before + 6.0);
        assert_eq!(
            c,
            ChangeSet {
                revision: 1,
                clips: vec![id],
                tracks: vec![g.clip(id).track]
            }
        );
        assert_eq!(g.clip(id).start_secs, before + 6.0);

        let u = g.undo().expect("one step to undo");
        assert_eq!(
            u.revision, 2,
            "undo is a change too: revision {}",
            u.revision
        );
        assert_eq!(
            g.clip(id).start_secs,
            before,
            "after undo start is {}, was {before}",
            g.clip(id).start_secs
        );

        g.redo().expect("one step to redo");
        assert_eq!(g.clip(id).start_secs, before + 6.0);
        assert!(g.can_undo() && !g.can_redo());
    }

    #[test]
    fn a_new_edit_clears_redo() {
        let mut g = graph();
        g.move_clip(ClipId(1), 1.0);
        g.undo();
        assert!(g.can_redo());
        g.move_clip(ClipId(2), 2.0);
        assert!(!g.can_redo());
    }

    #[test]
    fn track_order_follows_a_move_past_a_neighbour() {
        let mut g = graph();
        let track = g.clip(ClipId(0)).track;
        let first = g.track_clips(track)[0];
        let last_end = g
            .track_clips(track)
            .iter()
            .map(|&c| g.clip(c).end_secs())
            .fold(0.0, f64::max);
        g.move_clip(first, last_end + 1.0);
        assert_eq!(
            *g.track_clips(track).last().unwrap(),
            first,
            "moved clip should now be last on its track"
        );
    }

    #[test]
    fn range_query_returns_overlapping_clips_only() {
        let g = graph();
        let track = TrackId(3);
        let got: Vec<_> = g.clips_in_range(track, 10.0, 30.0).collect();
        assert!(!got.is_empty());
        assert!(
            got.iter()
                .all(|c| c.start_secs < 30.0 && c.end_secs() > 10.0)
        );
    }
}
