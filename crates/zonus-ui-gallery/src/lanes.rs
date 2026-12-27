//! Scrolling in the gallery: an arrangement in miniature. Track headers on the left and lanes on
//! the right are two scroll views synced vertically; both are virtual lists of 2000 rows, so only
//! a screenful exists. The lanes' bar has zoom grips: the gallery answers a zoom by widening the
//! lanes around the edge that holds still, as the arrangement will. A lane has a tooltip, a
//! context menu with a submenu, and clips that drag (`clips.rs`).

use zonus_ui::taffy::{self, prelude::*};
use zonus_ui::{
    Axis, Label, Menu, MenuCommand, Point, ScrollView, Ui, VirtualList, Widget, WidgetId,
};

use crate::clips::{Lane, Model};

const ROWS: usize = 2000;
const ROW_HEIGHT: f32 = 24.0;
const START_WIDTH: f32 = 1600.0;

const INSERT: u32 = 1;
const DELETE: u32 = 2;
const DUPLICATE: u32 = 3;
const SNAP: u32 = 4;
const GRID_BAR: u32 = 10;
const GRID_BEAT: u32 = 11;
const GRID_SIXTEENTH: u32 = 12;

/// The lanes' context menu: what the gallery prints when one is chosen.
pub fn command_name(id: u32) -> &'static str {
    match id {
        INSERT => "Insert clip",
        DELETE => "Delete",
        DUPLICATE => "Duplicate",
        SNAP => "Snap to grid",
        GRID_BAR => "Grid: bar",
        GRID_BEAT => "Grid: beat",
        GRID_SIXTEENTH => "Grid: 1/16",
        _ => "?",
    }
}

fn lane_menu() -> Menu {
    let shortcut = |s: &str| s.parse().expect("a shortcut");
    Menu::new()
        .command(MenuCommand::new(INSERT, "Insert clip").shortcut(shortcut("Cmd+I")))
        .command(MenuCommand::new(DUPLICATE, "Duplicate").shortcut(shortcut("Cmd+D")))
        .command(MenuCommand::new(DELETE, "Delete").disabled())
        .separator()
        .command(MenuCommand::new(SNAP, "Snap to grid").checked(true))
        .submenu(
            "Grid",
            Menu::new()
                .command(MenuCommand::new(GRID_BAR, "Bar"))
                .command(MenuCommand::new(GRID_BEAT, "Beat").checked(true))
                .command(MenuCommand::new(GRID_SIXTEENTH, "1/16")),
        )
}

pub struct Lanes {
    pub view: WidgetId,
    list: WidgetId,
    /// The clips, shared with the second window's bin.
    pub clips: Model,
}

fn rows(make: impl FnMut(usize) -> Box<dyn Widget> + 'static) -> VirtualList {
    VirtualList::new(ROWS, ROW_HEIGHT, Box::new(make))
}

/// The headers and the lanes, side by side under `parent`, a flex row.
pub fn build(ui: &mut Ui, parent: WidgetId) -> Lanes {
    let clips = Model::default();
    let headers_style = Style {
        size: taffy::Size {
            width: length(120.0),
            height: auto(),
        },
        flex_shrink: 0.0,
        ..Style::DEFAULT
    };
    let headers = ui
        .add_child_styled(
            parent,
            ScrollView::new()
                .synced("lanes", Axis::Vertical)
                .without_bar(Axis::Vertical),
            headers_style,
        )
        .expect("alive");
    ui.add_child(
        headers,
        rows(|i| Box::new(Label::new(format!("Track {}", i + 1)))).with_label("Track names"),
    )
    .expect("alive");
    let lanes_style = Style {
        flex_grow: 1.0,
        flex_basis: length(0.0),
        ..Style::DEFAULT
    };
    let view = ui
        .add_child_styled(
            parent,
            ScrollView::new()
                .synced("lanes", Axis::Vertical)
                .with_zoom_grips(),
            lanes_style,
        )
        .expect("alive");
    let list = ui
        .add_child(
            view,
            rows({
                let clips = clips.clone();
                move |i| Box::new(Lane::new(i, clips.clone(), lane_menu))
            })
            .with_width(START_WIDTH)
            .with_label("Lanes"),
        )
        .expect("alive");
    Lanes { view, list, clips }
}

impl Lanes {
    /// A zoom from the lanes' bar: wider lanes, the visible range's start (or end) held still.
    pub fn zoom(&self, ui: &mut Ui, factor: f64, anchor_start: bool) {
        let (Some(view), Some(list)) = (
            ui.widget::<ScrollView>(self.view),
            ui.widget::<VirtualList>(self.list),
        ) else {
            return;
        };
        let (offset, visible, width) = (view.offset(), view.visible_size(), list.width());
        let new_width = (width * factor as f32).clamp(visible.w, 200_000.0);
        let f = new_width / width;
        let x = if anchor_start {
            offset.x * f
        } else {
            (offset.x + visible.w) * f - visible.w
        };
        ui.with_widget::<VirtualList, _>(self.list, |l, ctx| l.set_width(ctx, new_width));
        ui.with_widget::<ScrollView, _>(self.view, |v, ctx| {
            v.set_offset(ctx, Point::new(x, offset.y))
        });
    }
}
