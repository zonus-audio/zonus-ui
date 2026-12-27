//! Files dragged in from the OS: a drag with no source widget, whose data is `DroppedFiles` and
//! may only be copied. The targets are asked as for any drag, the platform hears what a drop
//! would do (so it can refuse one nobody takes), and the drop reaches the target under it.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use zonus_ui::{
    Container, DragData, DragOver, DropEffect, DroppedFiles, EventCtx, Modifiers, Point, Size, Ui,
    Widget, taffy,
};

type Log = Rc<RefCell<Vec<String>>>;

/// Takes files (or refuses everything) and logs what reaches it.
struct Bin {
    name: &'static str,
    takes: bool,
    log: Log,
}

impl Widget for Bin {
    fn on_drag_over(&mut self, _: &mut EventCtx, over: &DragOver) -> DropEffect {
        if !self.takes || over.data.get::<DroppedFiles>().is_none() {
            return DropEffect::None;
        }
        self.log.borrow_mut().push(format!(
            "{} over {:?} at {},{}",
            self.name, over.proposed, over.pos.x, over.pos.y
        ));
        over.proposed
    }

    fn on_drag_leave(&mut self, _: &mut EventCtx) {
        self.log.borrow_mut().push(format!("{} leave", self.name));
    }

    fn on_drop(&mut self, _: &mut EventCtx, data: &DragData, pos: Point, e: DropEffect) -> bool {
        let files = data.get::<DroppedFiles>().unwrap();
        self.log.borrow_mut().push(format!(
            "{} dropped {:?} {e:?} at {},{}",
            self.name, files.0, pos.x, pos.y
        ));
        true
    }
}

fn cell() -> taffy::Style {
    taffy::Style {
        size: taffy::Size {
            width: taffy::Dimension::length(100.0),
            height: taffy::Dimension::length(100.0),
        },
        ..Default::default()
    }
}

/// A 200x100 window: bin A (takes files) at 0..100, bin B (refuses) at 100..200.
fn fx() -> (Ui, zonus_ui::WindowKey, Log) {
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Container::new(), Size::new(200.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    let log: Log = Rc::default();
    for (name, takes) in [("A", true), ("B", false)] {
        let bin = Bin {
            name,
            takes,
            log: log.clone(),
        };
        ui.add_child_styled(root, bin, cell()).unwrap();
    }
    ui.frame(win, Instant::now());
    (ui, win, log)
}

fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.borrow_mut())
}

#[test]
fn files_from_the_os_are_offered_to_the_target_under_them_and_copied_there() {
    let (mut ui, win, log) = fx();
    let files = vec![
        PathBuf::from("/tmp/kick.wav"),
        PathBuf::from("/tmp/snare.wav"),
    ];
    ui.external_drag_enter(win, files.clone());
    assert!(ui.is_dragging(), "a drag with no source");
    let none = Modifiers::default();
    assert_eq!(
        ui.external_drag_moved(win, Point::new(150.0, 50.0), none),
        DropEffect::None,
        "over a bin that refuses: the platform refuses the drop"
    );
    assert_eq!(
        ui.external_drag_moved(win, Point::new(30.0, 40.0), none),
        DropEffect::Copy,
        "files are only ever copied"
    );
    assert_eq!(take(&log), vec!["A over Copy at 30,40"]);
    assert_eq!(ui.external_drop(), DropEffect::Copy);
    assert_eq!(
        take(&log),
        vec![format!("A dropped {files:?} Copy at 30,40")]
    );
    assert!(!ui.is_dragging());
}

#[test]
fn files_that_leave_the_window_leave_their_target() {
    let (mut ui, win, log) = fx();
    ui.external_drag_enter(win, vec![PathBuf::from("/tmp/a.mid")]);
    ui.external_drag_moved(win, Point::new(10.0, 10.0), Modifiers::default());
    take(&log);
    ui.external_drag_left();
    assert_eq!(take(&log), vec!["A leave"]);
    assert!(!ui.is_dragging());
    assert_eq!(ui.external_drop(), DropEffect::None, "nothing left to drop");
}
