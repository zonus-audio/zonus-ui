//! Applies scenario events to the mini box-graph and the engine, identically for every candidate.
//!
//! A gesture preview lives here, beside the graph and never in it, which is the rule of
//! `ui::ParamGesture`: live value while dragging, one undoable commit on mouse-up.

use crate::engine::FakeEngine;
use crate::graph::{ChangeSet, ClipGraph};
use crate::project::{ClipId, Project, TrackId};
use crate::script::{DragPlan, ScriptEvent};

/// What applying one event changed, so a candidate can invalidate exactly that.
#[derive(Debug, Clone, PartialEq)]
pub enum Applied {
    Nothing,
    Transport { playing: bool },
    Preview { clip: ClipId },
    Graph(ChangeSet),
}

pub struct SpikeModel {
    pub graph: ClipGraph,
    preview: Option<(ClipId, f64)>,
}

impl SpikeModel {
    pub fn new(project: &Project) -> Self {
        Self {
            graph: ClipGraph::new(project.clips.clone(), project.tracks.len()),
            preview: None,
        }
    }

    pub fn apply(&mut self, event: &ScriptEvent, engine: &FakeEngine) -> Applied {
        match *event {
            ScriptEvent::Play => {
                engine.seek(0.0);
                engine.set_playing(true);
                Applied::Transport { playing: true }
            }
            ScriptEvent::Stop => {
                engine.set_playing(false);
                Applied::Transport { playing: false }
            }
            ScriptEvent::DragPreview { clip, start_secs } => {
                self.preview = Some((clip, start_secs));
                Applied::Preview { clip }
            }
            ScriptEvent::DragCommit { clip, start_secs } => {
                self.preview = None;
                Applied::Graph(self.graph.move_clip(clip, start_secs))
            }
            ScriptEvent::Undo => self.graph.undo().map_or(Applied::Nothing, Applied::Graph),
            ScriptEvent::Redo => self.graph.redo().map_or(Applied::Nothing, Applied::Graph),
        }
    }

    /// The clip being dragged and where it is shown, if a gesture is in progress.
    pub fn preview(&self) -> Option<(ClipId, f64)> {
        self.preview
    }

    /// Where to draw `clip`: the preview position while it is dragged, the graph's otherwise.
    pub fn shown_start(&self, clip: ClipId) -> f64 {
        match self.preview {
            Some((c, start)) if c == clip => start,
            _ => self.graph.clip(clip).start_secs,
        }
    }
}

impl DragPlan {
    /// The clip the edit phase drags: on track 6, the first clip starting after 15 s, moved 6 s
    /// right in 60 steps. Stable for a given project seed.
    pub fn for_project(project: &Project) -> Self {
        let track = TrackId(5);
        let clip = project
            .clips
            .iter()
            .find(|c| c.track == track && c.start_secs >= 15.0)
            .expect("track 6 has a clip after 15 s");
        Self {
            clip: clip.id,
            origin_secs: clip.start_secs,
            distance_secs: 6.0,
            steps: 60,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::SpikeConfig;

    #[test]
    fn preview_never_reaches_the_graph() {
        let project = Project::generate(SpikeConfig::default());
        let engine = FakeEngine::start(1);
        let mut model = SpikeModel::new(&project);
        let plan = DragPlan::for_project(&project);

        let applied = model.apply(
            &ScriptEvent::DragPreview {
                clip: plan.clip,
                start_secs: plan.origin_secs + 3.0,
            },
            &engine,
        );
        assert_eq!(applied, Applied::Preview { clip: plan.clip });
        assert_eq!(model.graph.revision(), 0, "a preview changed the graph");
        assert_eq!(model.shown_start(plan.clip), plan.origin_secs + 3.0);

        let applied = model.apply(
            &ScriptEvent::DragCommit {
                clip: plan.clip,
                start_secs: plan.origin_secs + 6.0,
            },
            &engine,
        );
        assert!(
            matches!(applied, Applied::Graph(ref c) if c.revision == 1),
            "commit gave {applied:?}"
        );
        assert_eq!(model.preview(), None);
        assert_eq!(model.shown_start(plan.clip), plan.origin_secs + 6.0);
    }
}
