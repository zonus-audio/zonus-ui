//! The catalog's controls: buttons, choices and text.

use zonus_ui::taffy::{self, prelude::*};
use zonus_ui::{
    Button, CheckState, Checkbox, ColourPopup, ColourSwatch, Combo, Container, DialogLevel,
    FieldOptions, Label, MessageDialog, Placement, Prompt, RadioGroup, Rect, Size, TextField,
    TextTurn, Toggle, Ui, WidgetId, tokens,
};

use super::{Entry, add, click, fixed, focus, hover, press, rest, st};

/// A picture in colours of its own, as a user imports one for a toolbar.
const PICTURE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect x="1" y="1" width="14" height="14" rx="3" fill="#e8743b"/><circle cx="8" cy="8" r="4" fill="#2f87d8"/></svg>"##;

/// A message dialog over the picture's window, its text by its level.
fn dialog(ui: &mut Ui, root: WidgetId, level: DialogLevel, buttons: &[&str]) -> WidgetId {
    let (title, text) = match level {
        DialogLevel::Info => ("Render finished", "The mix is in renders/Song.wav."),
        DialogLevel::Warning => (
            "Save changes to \u{201c}Song\u{201d}?",
            "Your changes are lost if you don't save them.",
        ),
        DialogLevel::Error => (
            "Export failed",
            "The disk is full. Free some space and try again.",
        ),
    };
    let d = MessageDialog::new(level, title, text).with_buttons(buttons);
    ui.open_popup(root, d, Rect::ZERO, Placement::At);
    root
}

/// Export Audio's range: options with a detail line under them (lane G).
fn export_range(ui: &mut Ui, root: WidgetId) -> WidgetId {
    let group = RadioGroup::new(&["Whole project", "Loop region", "Selection"], 0)
        .with_details(&["12.3 s", "4.0 s from 2.0 s"]);
    add(ui, root, group, (150.0, 104.0))
}

fn button(ui: &mut Ui, root: WidgetId) -> WidgetId {
    add(ui, root, Button::new("Render"), (140.0, 32.0))
}

pub(super) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "Button",
            purpose: "A push button: a label, an optional icon tinted like the text, an optional tooltip. \
                      Raised by default, flat in a toolbar, or latching: on until pressed again. \
                      Compact for a dense panel; a face colour of its own when it must stand out. \
                      The label is centred in a face wider than it.",
            api: &[
                "Button::new(label)",
                ".with_icon(image)  // in the ink; Ui::set_image_keeps_colours for a picture's own",
                ".icon_only()  // the icon alone, square; the label names it",
                ".flat()  // no face at rest",
                ".latching(on)  // stays on, reports ToggleAction",
                ".on_token(token)  // a latching button's face while on",
                ".compact()  // the label at button.compact.size, less padding, no minimum height",
                ".face_token(token)  // a face colour of its own",
                ".with_tooltip(text)",
                ".disabled()",
                "button.set_held(ctx, on)  // drawn pressed while its menu is open",
                "button.set_icon(ctx, Some(image) | None)  // another icon while the app runs",
                "button.set_ink_token(ctx, Some(token) | None)  // icon and label in a token's ink",
                "button.set_badge(ctx, text)  // drawn on the icon, centred; \"\" for none",
            ],
            actions: "`ButtonAction::Pressed { clicks }`; a latching one `ToggleAction::Changed(bool)`.",
            tokens: &[
                "button.top",
                "button.bottom",
                "button.edge",
                "button.text",
                "button.icon",
                "button.shadow",
                "button.radius",
                "button.flat",
                "button.latched",
                "button.compact.size",
                "window",
                "focus.ring",
            ],
            size: Size::new(176.0, 64.0),
            states: vec![
                st("normal", button, rest),
                st("hover", button, hover),
                st("pressed", button, press),
                st(
                    "held",
                    |ui, r| {
                        let b = button(ui, r);
                        ui.with_widget::<Button, _>(b, |w, ctx| w.set_held(ctx, true));
                        b
                    },
                    rest,
                ),
                st("focused", button, focus),
                st(
                    "disabled",
                    |ui, r| add(ui, r, Button::new("Render").disabled(), (140.0, 32.0)),
                    rest,
                ),
                st(
                    "icon",
                    |ui, r| {
                        let i = crate::icon(ui, crate::PLAY);
                        add(ui, r, Button::new("Play").with_icon(i), (140.0, 32.0))
                    },
                    rest,
                ),
                st(
                    "ink-token",
                    |ui, r| {
                        // The icon and label in a token of their own (here the window's colour)
                        // on a lit face: a paused transport's Play flips this on a timer.
                        let i = crate::icon(ui, crate::PLAY);
                        let b = add(
                            ui,
                            r,
                            Button::new("Play").with_icon(i).latching(true),
                            (140.0, 32.0),
                        );
                        ui.with_widget::<Button, _>(b, |w, ctx| {
                            w.set_ink_token(ctx, Some(zonus_ui::tokens::WINDOW.into()))
                        });
                        b
                    },
                    rest,
                ),
                st(
                    "own-colours",
                    |ui, r| {
                        // A user's imported picture: drawn as it is, not in the button's ink.
                        let i =
                            ui.add_image(zonus_ui::Vector::from_svg(PICTURE).expect("a valid SVG"));
                        ui.set_image_keeps_colours(i, true);
                        add(ui, r, Button::new("Import").with_icon(i), (140.0, 32.0))
                    },
                    rest,
                ),
                st(
                    "icon-only",
                    |ui, r| {
                        let i = crate::icon(ui, crate::PLAY);
                        add(
                            ui,
                            r,
                            Button::new("Play").with_icon(i).icon_only(),
                            (28.0, 28.0),
                        )
                    },
                    rest,
                ),
                st(
                    "badge",
                    |ui, r| {
                        // Count-In's bar count in its ring's open centre.
                        let i = crate::icon(ui, crate::RING);
                        let b = add(
                            ui,
                            r,
                            Button::new("Count-In: 2 bars")
                                .with_icon(i)
                                .icon_only()
                                .with_icon_size(20.0),
                            (32.0, 32.0),
                        );
                        ui.with_widget::<Button, _>(b, |w, ctx| w.set_badge(ctx, "2"));
                        b
                    },
                    rest,
                ),
                st(
                    "flat",
                    |ui, r| add(ui, r, Button::new("Undo").flat(), (140.0, 32.0)),
                    rest,
                ),
                st(
                    "flat-hover",
                    |ui, r| add(ui, r, Button::new("Undo").flat(), (140.0, 32.0)),
                    hover,
                ),
                st(
                    "latching-off",
                    |ui, r| add(ui, r, Button::new("Bypass").latching(false), (140.0, 32.0)),
                    rest,
                ),
                st(
                    "latching-on",
                    |ui, r| add(ui, r, Button::new("Bypass").latching(true), (140.0, 32.0)),
                    rest,
                ),
                st(
                    "compact",
                    |ui, r| add(ui, r, Button::new("Bypass").compact(), (64.0, 20.0)),
                    rest,
                ),
                st(
                    "compact-latching-on",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Button::new("Bypass").compact().latching(true),
                            (64.0, 20.0),
                        )
                    },
                    rest,
                ),
                st(
                    "face-token",
                    |ui, r| {
                        let b = Button::new("Remove").face_token(tokens::METER_HIGH);
                        add(ui, r, b, (140.0, 32.0))
                    },
                    rest,
                ),
                st(
                    "latching-on-own-token",
                    |ui, r| {
                        let b = Button::new("Dry")
                            .latching(true)
                            .on_token(tokens::METER_HIGH);
                        add(ui, r, b, (140.0, 32.0))
                    },
                    rest,
                ),
            ],
        },
        Entry {
            name: "Toggle",
            purpose: "A switch with a label beside it: on or off.",
            api: &["Toggle::new(label, on)", ".disabled()"],
            actions: "`ToggleAction::Changed(bool)`.",
            tokens: &["toggle.track", "toggle.thumb", "control.text", "focus.ring"],
            size: Size::new(176.0, 56.0),
            states: vec![
                st(
                    "off",
                    |ui, r| add(ui, r, Toggle::new("Loop", false), (140.0, 24.0)),
                    rest,
                ),
                st(
                    "on",
                    |ui, r| add(ui, r, Toggle::new("Loop", true), (140.0, 24.0)),
                    rest,
                ),
                st(
                    "hover",
                    |ui, r| add(ui, r, Toggle::new("Loop", false), (140.0, 24.0)),
                    hover,
                ),
                st(
                    "focused",
                    |ui, r| add(ui, r, Toggle::new("Loop", true), (140.0, 24.0)),
                    focus,
                ),
                st(
                    "disabled",
                    |ui, r| add(ui, r, Toggle::new("Loop", true).disabled(), (140.0, 24.0)),
                    rest,
                ),
            ],
        },
        Entry {
            name: "Checkbox",
            purpose: "A box with a label: off, on, or mixed (some of a selection on).",
            api: &[
                "Checkbox::new(label, CheckState::Off | On | Mixed)",
                ".disabled()",
            ],
            actions: "`CheckAction::Changed(CheckState)`.",
            tokens: &[
                "check.box",
                "check.border",
                "check.mark",
                "control.text",
                "focus.ring",
            ],
            size: Size::new(176.0, 56.0),
            states: vec![
                st(
                    "off",
                    |ui, r| add(ui, r, Checkbox::new("Snap", CheckState::Off), (140.0, 24.0)),
                    rest,
                ),
                st(
                    "on",
                    |ui, r| add(ui, r, Checkbox::new("Snap", CheckState::On), (140.0, 24.0)),
                    rest,
                ),
                st(
                    "mixed",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Checkbox::new("Snap", CheckState::Mixed),
                            (140.0, 24.0),
                        )
                    },
                    rest,
                ),
                st(
                    "hover",
                    |ui, r| add(ui, r, Checkbox::new("Snap", CheckState::Off), (140.0, 24.0)),
                    hover,
                ),
                st(
                    "focused",
                    |ui, r| add(ui, r, Checkbox::new("Snap", CheckState::On), (140.0, 24.0)),
                    focus,
                ),
                st(
                    "disabled",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Checkbox::new("Snap", CheckState::On).disabled(),
                            (140.0, 24.0),
                        )
                    },
                    rest,
                ),
            ],
        },
        Entry {
            name: "RadioGroup",
            purpose: "One choice of several, as a column of options. An option may carry a muted \
                      detail line under its label; one the app turns off is greyed, takes no \
                      press, and the arrows pass over it.",
            api: &[
                "RadioGroup::new(&labels, selected)",
                ".with_details(&details)  // a muted line under each label; empty for none",
                "group.set_detail(ctx, index, text)",
                "group.set_option_enabled(ctx, index, on)",
            ],
            actions: "`RadioAction::Selected(index)`.",
            tokens: &[
                "check.box",
                "check.border",
                "radio.dot",
                "control.text",
                "control.detail",
                "focus.ring",
            ],
            size: Size::new(176.0, 112.0),
            states: vec![
                st(
                    "normal",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            RadioGroup::new(&["Bars", "Beats", "Seconds"], 1),
                            (140.0, 80.0),
                        )
                    },
                    rest,
                ),
                st(
                    "focused",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            RadioGroup::new(&["Bars", "Beats", "Seconds"], 1),
                            (140.0, 80.0),
                        )
                    },
                    focus,
                ),
                st("details", export_range, rest),
                st(
                    "option-off",
                    |ui, r| {
                        let g = export_range(ui, r);
                        ui.with_widget::<RadioGroup, _>(g, |w, ctx| {
                            w.set_option_enabled(ctx, 1, false)
                        });
                        g
                    },
                    rest,
                ),
            ],
        },
        Entry {
            name: "Combo",
            purpose: "A drop-down: one item of a list, the list opened as a menu.",
            api: &[
                "Combo::new(&items, selected)",
                ".with_label(text)  // what assistive technologies hear",
                ".with_tooltip(text)",
                ".disabled() / set_enabled(ctx, on)",
            ],
            actions: "`ComboAction::Selected(index)`.",
            tokens: &[
                "button.top",
                "button.bottom",
                "button.edge",
                "button.text",
                "button.radius",
                "menu.*",
            ],
            size: Size::new(200.0, 160.0),
            states: vec![
                st(
                    "normal",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Combo::new(&["Dark", "Light", "High Contrast"], 0),
                            (160.0, 28.0),
                        )
                    },
                    rest,
                ),
                st(
                    "hover",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Combo::new(&["Dark", "Light", "High Contrast"], 0),
                            (160.0, 28.0),
                        )
                    },
                    hover,
                ),
                st(
                    "disabled",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Combo::new(&["Dark", "Light", "High Contrast"], 0).disabled(),
                            (160.0, 28.0),
                        )
                    },
                    rest,
                ),
                st(
                    "open",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Combo::new(&["Dark", "Light", "High Contrast"], 0),
                            (160.0, 28.0),
                        )
                    },
                    click,
                ),
            ],
        },
        Entry {
            name: "ColourSwatch",
            purpose: "A colour, shown as a swatch; a click opens the picker (a palette, a saturation \
                      and value square, a hue strip).",
            api: &["ColourSwatch::new(colour)", ".with_palette(&colours)"],
            actions: "`ColourAction::Changed(colour)` while picking, `ColourAction::Committed(colour)`.",
            tokens: &[
                "swatch.edge",
                "picker.mark",
                "menu.background",
                "menu.border",
                "menu.shadow",
            ],
            size: Size::new(280.0, 300.0),
            states: vec![
                st(
                    "normal",
                    |ui, r| {
                        let s = ColourSwatch::new(crate::theme::palette()[0])
                            .with_palette(&crate::theme::palette());
                        add(ui, r, s, (48.0, 24.0))
                    },
                    rest,
                ),
                st(
                    "open",
                    |ui, r| {
                        let s = ColourSwatch::new(crate::theme::palette()[0])
                            .with_palette(&crate::theme::palette());
                        add(ui, r, s, (48.0, 24.0))
                    },
                    click,
                ),
            ],
        },
        Entry {
            name: "ColourPopup",
            purpose: "The colour picker on its own, opened by the app wherever it wants one (a menu's \
                      \"Custom colour…\" on a clip): what a swatch opens, with the same rules.",
            api: &[
                "ColourPopup::new(colour)",
                ".with_palette(&colours)",
                "ui.open_popup(owner, popup, anchor, Placement::Below)  // or ctx.open_popup",
            ],
            actions: "`ColourAction::Changed(colour)` while picking, `Committed(colour)` once on close; \
                      Escape: `Changed` back to the first colour, no commit.",
            tokens: &[
                "picker.mark",
                "menu.background",
                "menu.border",
                "menu.shadow",
            ],
            size: Size::new(280.0, 300.0),
            states: vec![st(
                "opened-by-the-app",
                |ui, r| {
                    let lane = add(ui, r, Container::new(), (200.0, 8.0));
                    let popup = ColourPopup::new(crate::theme::palette()[2])
                        .with_palette(&crate::theme::palette());
                    let clip = Rect::new(16.0, 16.0, 120.0, 8.0);
                    ui.open_popup(lane, popup, clip, Placement::Below);
                    lane
                },
                rest,
            )],
        },
        Entry {
            name: "Prompt",
            purpose: "A popup asking for one line of text: a title, a message, the field with its text \
                      selected, OK and Cancel (a channel range typed as \"3-6\").",
            api: &[
                "Prompt::new(title, message, text)",
                "ctx.open_popup(prompt, anchor, placement)",
            ],
            actions: "`PromptAction::Committed(text)` on Enter or OK; `Cancelled` on Escape, Cancel or a \
                      press outside. Once; it then closes.",
            tokens: &["text.body", "menu.background", "menu.border", "menu.shadow"],
            size: Size::new(312.0, 168.0),
            states: vec![st(
                "opened-by-the-app",
                |ui, r| {
                    let lane = add(ui, r, Container::new(), (280.0, 8.0));
                    let prompt = Prompt::new("Channels", "First and last channel, e.g. 3-6", "1-2");
                    let at = Rect::new(16.0, 16.0, 0.0, 0.0);
                    ui.open_popup(lane, prompt, at, Placement::At);
                    lane
                },
                rest,
            )],
        },
        Entry {
            name: "MessageDialog",
            purpose: "The toolkit's own alert: a level, a title, wrapped text and one to three buttons, \
                      centred over the window on a scrim that takes every press and key until it \
                      answers. Return is the right (default) button, Escape none.",
            api: &[
                "MessageDialog::new(DialogLevel::Info | Warning | Error, title, text)",
                ".with_buttons(&[\"Don't Save\", \"Cancel\", \"Save\"])  // the last is the default",
                ".with_default(index)",
                "ui.show_dialog(window, dialog)",
            ],
            actions: "`DialogAction::Answered(Some(button) | None)`, once; it then closes.",
            tokens: &[
                "dialog.scrim",
                "dialog.info",
                "dialog.warning",
                "dialog.error",
                "menu.background",
                "menu.border",
                "menu.shadow",
                "button.latched",
            ],
            size: Size::new(460.0, 200.0),
            states: vec![
                st(
                    "info",
                    |ui, r| dialog(ui, r, DialogLevel::Info, &["OK"]),
                    rest,
                ),
                st(
                    "warning",
                    |ui, r| {
                        dialog(
                            ui,
                            r,
                            DialogLevel::Warning,
                            &["Don't Save", "Cancel", "Save"],
                        )
                    },
                    rest,
                ),
                st(
                    "error",
                    |ui, r| dialog(ui, r, DialogLevel::Error, &["OK"]),
                    rest,
                ),
            ],
        },
        Entry {
            name: "TextField",
            purpose: "A line of text, edited in place: a caret, a selection, an input method's composition.",
            api: &[
                "TextField::new(text)",
                ".with_options(FieldOptions { caption, placeholder, centred, max_length, allowed, .. })",
            ],
            actions: "`FieldAction::Edited(text)` as it changes; `Committed` by Return or by leaving it; `Cancelled` by Escape.",
            tokens: &[
                "field.background",
                "field.border",
                "field.text",
                "field.caption",
                "field.caret",
                "field.selection",
                "field.radius",
                "field.padding",
                "focus.ring",
            ],
            size: Size::new(232.0, 60.0),
            states: vec![
                st(
                    "empty",
                    |ui, r| add(ui, r, TextField::new(""), (200.0, 28.0)),
                    rest,
                ),
                st(
                    "text",
                    |ui, r| add(ui, r, TextField::new("Lead vocal"), (200.0, 28.0)),
                    rest,
                ),
                st(
                    "caption",
                    |ui, r| {
                        let f = TextField::new("Lead vocal").with_options(FieldOptions {
                            caption: Some("Name".into()),
                            ..FieldOptions::default()
                        });
                        add(ui, r, f, (200.0, 28.0))
                    },
                    rest,
                ),
                st(
                    "placeholder",
                    |ui, r| {
                        let f = TextField::new("").with_options(FieldOptions {
                            placeholder: Some("Search effects\u{2026}".into()),
                            ..FieldOptions::default()
                        });
                        add(ui, r, f, (200.0, 28.0))
                    },
                    rest,
                ),
                st(
                    "editing",
                    |ui, r| add(ui, r, TextField::new("Lead vocal"), (200.0, 28.0)),
                    click,
                ),
            ],
        },
        Entry {
            name: "Label",
            purpose: "A line of text in a text style token; turned a quarter turn, a mixer strip's \
                      caption, its glyphs as sharp as upright ones.",
            api: &[
                "Label::new(text)",
                ".with_token(text_style_token)",
                ".turned(TextTurn::Clockwise | CounterClockwise)",
                ".tabular()  // every digit as wide: a read-out that keeps its width",
            ],
            actions: "nothing.",
            tokens: &["text.body"],
            size: Size::new(232.0, 96.0),
            states: vec![
                st(
                    "normal",
                    |ui, r| {
                        ui.add_child(r, Label::new("Žluťoučký kůň úpěl"))
                            .expect("alive")
                    },
                    rest,
                ),
                st(
                    "turned",
                    |ui, r| {
                        let row = ui
                            .add_child_styled(
                                r,
                                Container::new(),
                                Style {
                                    gap: taffy::Size {
                                        width: length(16.0),
                                        height: length(0.0),
                                    },
                                    ..Style::DEFAULT
                                },
                            )
                            .expect("alive");
                        for turn in [TextTurn::Clockwise, TextTurn::CounterClockwise] {
                            ui.add_child(row, Label::new("Drums bus").turned(turn))
                                .expect("alive");
                        }
                        row
                    },
                    rest,
                ),
            ],
        },
        Entry {
            name: "Container",
            purpose: "A box that lays its children out (taffy's flex and grid), with an optional background \
                      token, clipped or not.",
            api: &[
                "Container::new()",
                "Container::with_background(token)",
                ".clipped()",
            ],
            actions: "nothing.",
            tokens: &["the background token it is given"],
            size: Size::new(232.0, 92.0),
            states: vec![st(
                "with-background",
                |ui, r| {
                    let c = add(
                        ui,
                        r,
                        Container::with_background(tokens::WINDOW),
                        (200.0, 60.0),
                    );
                    ui.set_style(
                        c,
                        Style {
                            padding: taffy::Rect {
                                left: length(8.0),
                                right: length(8.0),
                                top: length(8.0),
                                bottom: length(8.0),
                            },
                            ..fixed(200.0, 60.0)
                        },
                    );
                    ui.add_child(c, Label::new("in a window-coloured box"))
                        .expect("alive");
                    c
                },
                rest,
            )],
        },
    ]
}
