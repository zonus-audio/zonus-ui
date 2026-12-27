//! Files dragged in from the OS (winit 0.31's data transfers): the drag enters with an id, the
//! file list is asked for and arrives later (`DataTransferReceived`), the pointer moves over the
//! window, and the files are dropped or leave. The `Ui` sees one drag with no source
//! (`Ui::external_drag_enter` and the rest); the OS hears, on every move, whether the widget under
//! the pointer would take them, so a drop nobody takes is refused where it is made.

use winit::data_transfer::{DataTransferId, TypeHint, TypedData};
use winit::dpi::PhysicalPosition;
use winit::event_loop::{ActiveEventLoop, DndAction};
use zonus_ui::{DropEffect, Modifiers, Point, Ui, WindowKey};

/// A window's file drag.
#[derive(Debug)]
pub(crate) struct FileDrag {
    id: DataTransferId,
    /// Where the pointer was last, in logical pixels.
    at: Option<Point>,
    /// The file list arrived and the `Ui` has the drag.
    entered: bool,
}

pub(crate) fn logical(p: PhysicalPosition<f64>, scale: f64) -> Point {
    let p = p.to_logical::<f32>(scale);
    Point::new(p.x, p.y)
}

/// The OS told what a drop here would do.
fn answer(el: &dyn ActiveEventLoop, id: DataTransferId, effect: DropEffect, trace: bool) {
    let actions: &[DndAction] = match effect {
        DropEffect::None => &[],
        _ => &[DndAction::Copy],
    };
    if let Err(e) = el.set_valid_dnd_actions(id, actions)
        && trace
    {
        eprintln!("zonus-ui file drag: the OS refused the answer ({e})");
    }
}

impl FileDrag {
    /// A drag entered at `at` (some platforms say where only on the first move): its files are
    /// asked for.
    pub(crate) fn enter(
        el: &dyn ActiveEventLoop,
        id: DataTransferId,
        at: Option<PhysicalPosition<f64>>,
        scale: f64,
        trace: bool,
    ) -> Self {
        if let Err(e) = el.fetch_data_transfer(id, &TypeHint::UriList)
            && trace
        {
            eprintln!("zonus-ui file drag: no file list ({e})");
        }
        Self {
            id,
            at: at.map(|p| logical(p, scale)),
            entered: false,
        }
    }

    pub(crate) fn id(&self) -> DataTransferId {
        self.id
    }

    /// The data asked for arrived. Only file paths are a drag the `Ui` hears of; a list that is
    /// not ready yet comes again.
    pub(crate) fn received(
        &mut self,
        el: &dyn ActiveEventLoop,
        ui: &mut Ui,
        key: WindowKey,
        value: &dyn TypedData,
        modifiers: Modifiers,
        trace: bool,
    ) {
        if self.entered {
            return;
        }
        let files = match value.try_as_file_paths() {
            Ok(files) if !files.is_empty() => files,
            Ok(_) => return,
            Err(e) => {
                if trace {
                    eprintln!("zonus-ui file drag: not files yet ({e})");
                }
                return;
            }
        };
        if trace {
            eprintln!(
                "zonus-ui file drag: {} file(s) entered {key:?}",
                files.len()
            );
        }
        ui.external_drag_enter(key, files);
        self.entered = true;
        if let Some(at) = self.at {
            let effect = ui.external_drag_moved(key, at, modifiers);
            answer(el, self.id, effect, trace);
        }
    }

    pub(crate) fn moved(
        &mut self,
        el: &dyn ActiveEventLoop,
        ui: &mut Ui,
        key: WindowKey,
        at: Point,
        modifiers: Modifiers,
        trace: bool,
    ) {
        self.at = Some(at);
        if self.entered {
            let effect = ui.external_drag_moved(key, at, modifiers);
            answer(el, self.id, effect, trace);
        }
    }

    /// Dropped: the target under the files takes them. Files whose list never arrived drop
    /// nothing.
    pub(crate) fn dropped(self, ui: &mut Ui) -> DropEffect {
        if self.entered {
            ui.external_drop()
        } else {
            DropEffect::None
        }
    }

    pub(crate) fn left(self, ui: &mut Ui) {
        if self.entered {
            ui.external_drag_left();
        }
    }
}
