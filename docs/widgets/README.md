# The widgets of zonus-ui

Every public widget of the toolkit, in each state it has, in each built-in theme of the gallery, rendered headless at scale 2. **Generated**: do not edit by hand. `scripts/catalog.sh` writes this file and `img/` from `crates/zonus-ui-gallery/src/catalog/`; it is run in the same commit as every change to how a widget looks.

## Changed in

- **v0.65.0**: `Slider`: a colour of its own for the fill and the thumb (`SliderColours`, `with_colours`, `paint_slider_in`), each the theme's token when unset; a state `tinted` in the catalog. `Dock`: a secondary click on a tab reports `DockAction::TabMenu` (no picture changed).
- **v0.62.0**: `Fader` (new): a mixing console's channel fader for a view that paints its strips itself (`paint_fader`, `paint_fader_in`, the C++ `faderlook` geometry): its groove lit to the value and its default's mark lit on it in the knob's lit ring (`fader.fill` = `knob.ring.lit`), a console cap with its index line, a scale with numbers, and a second value's mark.
- **v0.61.0**: `Slider`: a narrower thumb (8 px) on a wider groove (6 px), the fill in the knob's lit ring (`slider.fill` = `knob.ring.lit`, disabled too, in every theme), and a scale beside the groove (`with_scale`, `slider.scale`) whose default's mark is lit on the value and dimmed off it (`slider.detent.off`), as a knob's default dot is; `paint_slider` with a `SliderLook` (its scale below or `before` the groove) and `slider_proportion_at` for a view that paints its cells itself. `Knob`: `knob_rect_for_ring`, a compact knob sized by its ring (no picture changed).
- **v0.59.0**: `Knob`: turned off by the app (`set_enabled`), its lit ring in `knob.ring.lit:disabled`; a read-out from any closure (`with_format_fn`, `set_format`), a tempo-synced rate showing its period.
- **v0.45.0**: `Table`: cells typed into in place (`editable`, `edit_cell`), the others drawn muted.
- **v0.42.0**: `RadioGroup`: a muted detail line under an option (`with_details`, `set_detail`), and an option the app turns off (`set_option_enabled`).
- **v0.40.0**: `Button`: the icon swapped while the app runs (`set_icon`), and the icon and label in an ink token of their own (`set_ink_token`), the face as it is.
- **v0.25.0**: `Button`: held (`set_held`), drawn pressed while the menu it opened is open.
- **v0.22.0**: `Prompt`: a popup asking for one line of text. Popups over a native view (a plug-in's editor) show on a window of their own, above it (not in these pictures).
- **v0.21.0**: `Tabs`: titles that do not fit wait behind a » button with a menu of them, the selected one always in the strip.
- **v0.19.0**: `Dock` floating: its window in the theme's `floating` variant, a step lighter (`Ui::set_window_variant`); on macOS the window's rounded corners, edge and shadow are the platform's and not in these pictures.
- **v0.18.0**: `Knob`: the compact knob (`Knob::compact`, `paint_knob`, `KnobLook::COMPACT`), 18–32 px, 15 dots on its edge and a pointer of 4. `List` and `Table` chosen by the app (`set_selected`); no picture of them changed.
- **v0.10.0**: `MenuPopup`: one column for ticks, icons and swatches: a checked swatch ringed, a checked icon on a chip, a checked row with neither ticked in the slot.
- **v0.9.1**: `MenuPopup`: the tick's column only in a menu with a checkable row (a menu of icons and no ticks starts them at the edge).
- **v0.9.0**: `MenuPopup` (and the menu bar's menus): an icon or a colour swatch before a row's label (`MenuCommand::icon`, `swatch`, `Menu::submenu_with`).
- **v0.8.0**: `ColourPopup`: the colour picker opened by the app on its own (no picture of a swatch changed).
- **v0.7.0**: `Dock`: a floating dock (`Dock::floating`), its header with a pin (lit in `dock.pin` while pinned) and the float button docking back (↙).
- **v0.5.3**: `Combo`, `Meter`, `NumberEntry`, `VirtualList`: `.with_label(text)`, the name assistive technologies hear; `Dock` and `NativeHost` are groups to them. No picture changed.
- **v0.5.2**: The first catalog: every widget, every state, in the three built-in themes. `Button`: the label centred in the face; `compact()`; `face_token(token)`.
- **v0.5.1**: `Button`: the latching button (`Button::latching`, `on_token`).

## Widgets

- [Button](#button)
- [Toggle](#toggle)
- [Checkbox](#checkbox)
- [RadioGroup](#radiogroup)
- [Combo](#combo)
- [ColourSwatch](#colourswatch)
- [ColourPopup](#colourpopup)
- [Prompt](#prompt)
- [MessageDialog](#messagedialog)
- [TextField](#textfield)
- [Label](#label)
- [Container](#container)
- [Slider](#slider)
- [Fader](#fader)
- [Knob](#knob)
- [NumberEntry](#numberentry)
- [Progress](#progress)
- [Meter](#meter)
- [List](#list)
- [VirtualList](#virtuallist)
- [Table](#table)
- [Tree](#tree)
- [Tabs](#tabs)
- [ScrollView](#scrollview)
- [ScrollBar](#scrollbar)
- [MenuBar](#menubar)
- [MenuPopup](#menupopup)
- [Tooltip](#tooltip)
- [Dock](#dock)
- [NativeHost](#nativehost)
- [SurfaceView](#surfaceview)

## Button

A push button: a label, an optional icon tinted like the text, an optional tooltip. Raised by default, flat in a toolbar, or latching: on until pressed again. Compact for a dense panel; a face colour of its own when it must stand out. The label is centred in a face wider than it.

**Made with**

- `Button::new(label)`
- `.with_icon(image)  // in the ink; Ui::set_image_keeps_colours for a picture's own`
- `.icon_only()  // the icon alone, square; the label names it`
- `.flat()  // no face at rest`
- `.latching(on)  // stays on, reports ToggleAction`
- `.on_token(token)  // a latching button's face while on`
- `.compact()  // the label at button.compact.size, less padding, no minimum height`
- `.face_token(token)  // a face colour of its own`
- `.with_tooltip(text)`
- `.disabled()`
- `button.set_held(ctx, on)  // drawn pressed while its menu is open`
- `button.set_icon(ctx, Some(image) | None)  // another icon while the app runs`
- `button.set_ink_token(ctx, Some(token) | None)  // icon and label in a token's ink`
- `button.set_badge(ctx, text)  // drawn on the icon, centred; "" for none`

**Reports** `ButtonAction::Pressed { clicks }`; a latching one `ToggleAction::Changed(bool)`.

**Theme tokens**: `button.top`, `button.bottom`, `button.edge`, `button.text`, `button.icon`, `button.shadow`, `button.radius`, `button.flat`, `button.latched`, `button.compact.size`, `window`, `focus.ring`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| normal | <img src="img/button-normal-dark.png" width="176"> | <img src="img/button-normal-light.png" width="176"> | <img src="img/button-normal-high-contrast.png" width="176"> |
| hover | <img src="img/button-hover-dark.png" width="176"> | <img src="img/button-hover-light.png" width="176"> | <img src="img/button-hover-high-contrast.png" width="176"> |
| pressed | <img src="img/button-pressed-dark.png" width="176"> | <img src="img/button-pressed-light.png" width="176"> | <img src="img/button-pressed-high-contrast.png" width="176"> |
| held | <img src="img/button-held-dark.png" width="176"> | <img src="img/button-held-light.png" width="176"> | <img src="img/button-held-high-contrast.png" width="176"> |
| focused | <img src="img/button-focused-dark.png" width="176"> | <img src="img/button-focused-light.png" width="176"> | <img src="img/button-focused-high-contrast.png" width="176"> |
| disabled | <img src="img/button-disabled-dark.png" width="176"> | <img src="img/button-disabled-light.png" width="176"> | <img src="img/button-disabled-high-contrast.png" width="176"> |
| icon | <img src="img/button-icon-dark.png" width="176"> | <img src="img/button-icon-light.png" width="176"> | <img src="img/button-icon-high-contrast.png" width="176"> |
| ink-token | <img src="img/button-ink-token-dark.png" width="176"> | <img src="img/button-ink-token-light.png" width="176"> | <img src="img/button-ink-token-high-contrast.png" width="176"> |
| own-colours | <img src="img/button-own-colours-dark.png" width="176"> | <img src="img/button-own-colours-light.png" width="176"> | <img src="img/button-own-colours-high-contrast.png" width="176"> |
| icon-only | <img src="img/button-icon-only-dark.png" width="176"> | <img src="img/button-icon-only-light.png" width="176"> | <img src="img/button-icon-only-high-contrast.png" width="176"> |
| badge | <img src="img/button-badge-dark.png" width="176"> | <img src="img/button-badge-light.png" width="176"> | <img src="img/button-badge-high-contrast.png" width="176"> |
| flat | <img src="img/button-flat-dark.png" width="176"> | <img src="img/button-flat-light.png" width="176"> | <img src="img/button-flat-high-contrast.png" width="176"> |
| flat-hover | <img src="img/button-flat-hover-dark.png" width="176"> | <img src="img/button-flat-hover-light.png" width="176"> | <img src="img/button-flat-hover-high-contrast.png" width="176"> |
| latching-off | <img src="img/button-latching-off-dark.png" width="176"> | <img src="img/button-latching-off-light.png" width="176"> | <img src="img/button-latching-off-high-contrast.png" width="176"> |
| latching-on | <img src="img/button-latching-on-dark.png" width="176"> | <img src="img/button-latching-on-light.png" width="176"> | <img src="img/button-latching-on-high-contrast.png" width="176"> |
| compact | <img src="img/button-compact-dark.png" width="176"> | <img src="img/button-compact-light.png" width="176"> | <img src="img/button-compact-high-contrast.png" width="176"> |
| compact-latching-on | <img src="img/button-compact-latching-on-dark.png" width="176"> | <img src="img/button-compact-latching-on-light.png" width="176"> | <img src="img/button-compact-latching-on-high-contrast.png" width="176"> |
| face-token | <img src="img/button-face-token-dark.png" width="176"> | <img src="img/button-face-token-light.png" width="176"> | <img src="img/button-face-token-high-contrast.png" width="176"> |
| latching-on-own-token | <img src="img/button-latching-on-own-token-dark.png" width="176"> | <img src="img/button-latching-on-own-token-light.png" width="176"> | <img src="img/button-latching-on-own-token-high-contrast.png" width="176"> |

## Toggle

A switch with a label beside it: on or off.

**Made with**

- `Toggle::new(label, on)`
- `.disabled()`

**Reports** `ToggleAction::Changed(bool)`.

**Theme tokens**: `toggle.track`, `toggle.thumb`, `control.text`, `focus.ring`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| off | <img src="img/toggle-off-dark.png" width="176"> | <img src="img/toggle-off-light.png" width="176"> | <img src="img/toggle-off-high-contrast.png" width="176"> |
| on | <img src="img/toggle-on-dark.png" width="176"> | <img src="img/toggle-on-light.png" width="176"> | <img src="img/toggle-on-high-contrast.png" width="176"> |
| hover | <img src="img/toggle-hover-dark.png" width="176"> | <img src="img/toggle-hover-light.png" width="176"> | <img src="img/toggle-hover-high-contrast.png" width="176"> |
| focused | <img src="img/toggle-focused-dark.png" width="176"> | <img src="img/toggle-focused-light.png" width="176"> | <img src="img/toggle-focused-high-contrast.png" width="176"> |
| disabled | <img src="img/toggle-disabled-dark.png" width="176"> | <img src="img/toggle-disabled-light.png" width="176"> | <img src="img/toggle-disabled-high-contrast.png" width="176"> |

## Checkbox

A box with a label: off, on, or mixed (some of a selection on).

**Made with**

- `Checkbox::new(label, CheckState::Off | On | Mixed)`
- `.disabled()`

**Reports** `CheckAction::Changed(CheckState)`.

**Theme tokens**: `check.box`, `check.border`, `check.mark`, `control.text`, `focus.ring`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| off | <img src="img/checkbox-off-dark.png" width="176"> | <img src="img/checkbox-off-light.png" width="176"> | <img src="img/checkbox-off-high-contrast.png" width="176"> |
| on | <img src="img/checkbox-on-dark.png" width="176"> | <img src="img/checkbox-on-light.png" width="176"> | <img src="img/checkbox-on-high-contrast.png" width="176"> |
| mixed | <img src="img/checkbox-mixed-dark.png" width="176"> | <img src="img/checkbox-mixed-light.png" width="176"> | <img src="img/checkbox-mixed-high-contrast.png" width="176"> |
| hover | <img src="img/checkbox-hover-dark.png" width="176"> | <img src="img/checkbox-hover-light.png" width="176"> | <img src="img/checkbox-hover-high-contrast.png" width="176"> |
| focused | <img src="img/checkbox-focused-dark.png" width="176"> | <img src="img/checkbox-focused-light.png" width="176"> | <img src="img/checkbox-focused-high-contrast.png" width="176"> |
| disabled | <img src="img/checkbox-disabled-dark.png" width="176"> | <img src="img/checkbox-disabled-light.png" width="176"> | <img src="img/checkbox-disabled-high-contrast.png" width="176"> |

## RadioGroup

One choice of several, as a column of options. An option may carry a muted detail line under its label; one the app turns off is greyed, takes no press, and the arrows pass over it.

**Made with**

- `RadioGroup::new(&labels, selected)`
- `.with_details(&details)  // a muted line under each label; empty for none`
- `group.set_detail(ctx, index, text)`
- `group.set_option_enabled(ctx, index, on)`

**Reports** `RadioAction::Selected(index)`.

**Theme tokens**: `check.box`, `check.border`, `radio.dot`, `control.text`, `control.detail`, `focus.ring`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| normal | <img src="img/radiogroup-normal-dark.png" width="176"> | <img src="img/radiogroup-normal-light.png" width="176"> | <img src="img/radiogroup-normal-high-contrast.png" width="176"> |
| focused | <img src="img/radiogroup-focused-dark.png" width="176"> | <img src="img/radiogroup-focused-light.png" width="176"> | <img src="img/radiogroup-focused-high-contrast.png" width="176"> |
| details | <img src="img/radiogroup-details-dark.png" width="176"> | <img src="img/radiogroup-details-light.png" width="176"> | <img src="img/radiogroup-details-high-contrast.png" width="176"> |
| option-off | <img src="img/radiogroup-option-off-dark.png" width="176"> | <img src="img/radiogroup-option-off-light.png" width="176"> | <img src="img/radiogroup-option-off-high-contrast.png" width="176"> |

## Combo

A drop-down: one item of a list, the list opened as a menu.

**Made with**

- `Combo::new(&items, selected)`
- `.with_label(text)  // what assistive technologies hear`
- `.with_tooltip(text)`
- `.disabled() / set_enabled(ctx, on)`

**Reports** `ComboAction::Selected(index)`.

**Theme tokens**: `button.top`, `button.bottom`, `button.edge`, `button.text`, `button.radius`, `menu.*`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| normal | <img src="img/combo-normal-dark.png" width="200"> | <img src="img/combo-normal-light.png" width="200"> | <img src="img/combo-normal-high-contrast.png" width="200"> |
| hover | <img src="img/combo-hover-dark.png" width="200"> | <img src="img/combo-hover-light.png" width="200"> | <img src="img/combo-hover-high-contrast.png" width="200"> |
| disabled | <img src="img/combo-disabled-dark.png" width="200"> | <img src="img/combo-disabled-light.png" width="200"> | <img src="img/combo-disabled-high-contrast.png" width="200"> |
| open | <img src="img/combo-open-dark.png" width="200"> | <img src="img/combo-open-light.png" width="200"> | <img src="img/combo-open-high-contrast.png" width="200"> |

## ColourSwatch

A colour, shown as a swatch; a click opens the picker (a palette, a saturation and value square, a hue strip).

**Made with**

- `ColourSwatch::new(colour)`
- `.with_palette(&colours)`

**Reports** `ColourAction::Changed(colour)` while picking, `ColourAction::Committed(colour)`.

**Theme tokens**: `swatch.edge`, `picker.mark`, `menu.background`, `menu.border`, `menu.shadow`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| normal | <img src="img/colourswatch-normal-dark.png" width="280"> | <img src="img/colourswatch-normal-light.png" width="280"> | <img src="img/colourswatch-normal-high-contrast.png" width="280"> |
| open | <img src="img/colourswatch-open-dark.png" width="280"> | <img src="img/colourswatch-open-light.png" width="280"> | <img src="img/colourswatch-open-high-contrast.png" width="280"> |

## ColourPopup

The colour picker on its own, opened by the app wherever it wants one (a menu's "Custom colour…" on a clip): what a swatch opens, with the same rules.

**Made with**

- `ColourPopup::new(colour)`
- `.with_palette(&colours)`
- `ui.open_popup(owner, popup, anchor, Placement::Below)  // or ctx.open_popup`

**Reports** `ColourAction::Changed(colour)` while picking, `Committed(colour)` once on close; Escape: `Changed` back to the first colour, no commit.

**Theme tokens**: `picker.mark`, `menu.background`, `menu.border`, `menu.shadow`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| opened-by-the-app | <img src="img/colourpopup-opened-by-the-app-dark.png" width="280"> | <img src="img/colourpopup-opened-by-the-app-light.png" width="280"> | <img src="img/colourpopup-opened-by-the-app-high-contrast.png" width="280"> |

## Prompt

A popup asking for one line of text: a title, a message, the field with its text selected, OK and Cancel (a channel range typed as "3-6").

**Made with**

- `Prompt::new(title, message, text)`
- `ctx.open_popup(prompt, anchor, placement)`

**Reports** `PromptAction::Committed(text)` on Enter or OK; `Cancelled` on Escape, Cancel or a press outside. Once; it then closes.

**Theme tokens**: `text.body`, `menu.background`, `menu.border`, `menu.shadow`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| opened-by-the-app | <img src="img/prompt-opened-by-the-app-dark.png" width="312"> | <img src="img/prompt-opened-by-the-app-light.png" width="312"> | <img src="img/prompt-opened-by-the-app-high-contrast.png" width="312"> |

## MessageDialog

The toolkit's own alert: a level, a title, wrapped text and one to three buttons, centred over the window on a scrim that takes every press and key until it answers. Return is the right (default) button, Escape none.

**Made with**

- `MessageDialog::new(DialogLevel::Info | Warning | Error, title, text)`
- `.with_buttons(&["Don't Save", "Cancel", "Save"])  // the last is the default`
- `.with_default(index)`
- `ui.show_dialog(window, dialog)`

**Reports** `DialogAction::Answered(Some(button) | None)`, once; it then closes.

**Theme tokens**: `dialog.scrim`, `dialog.info`, `dialog.warning`, `dialog.error`, `menu.background`, `menu.border`, `menu.shadow`, `button.latched`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| info | <img src="img/messagedialog-info-dark.png" width="460"> | <img src="img/messagedialog-info-light.png" width="460"> | <img src="img/messagedialog-info-high-contrast.png" width="460"> |
| warning | <img src="img/messagedialog-warning-dark.png" width="460"> | <img src="img/messagedialog-warning-light.png" width="460"> | <img src="img/messagedialog-warning-high-contrast.png" width="460"> |
| error | <img src="img/messagedialog-error-dark.png" width="460"> | <img src="img/messagedialog-error-light.png" width="460"> | <img src="img/messagedialog-error-high-contrast.png" width="460"> |

## TextField

A line of text, edited in place: a caret, a selection, an input method's composition.

**Made with**

- `TextField::new(text)`
- `.with_options(FieldOptions { caption, placeholder, centred, max_length, allowed, .. })`

**Reports** `FieldAction::Edited(text)` as it changes; `Committed` by Return or by leaving it; `Cancelled` by Escape.

**Theme tokens**: `field.background`, `field.border`, `field.text`, `field.caption`, `field.caret`, `field.selection`, `field.radius`, `field.padding`, `focus.ring`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| empty | <img src="img/textfield-empty-dark.png" width="232"> | <img src="img/textfield-empty-light.png" width="232"> | <img src="img/textfield-empty-high-contrast.png" width="232"> |
| text | <img src="img/textfield-text-dark.png" width="232"> | <img src="img/textfield-text-light.png" width="232"> | <img src="img/textfield-text-high-contrast.png" width="232"> |
| caption | <img src="img/textfield-caption-dark.png" width="232"> | <img src="img/textfield-caption-light.png" width="232"> | <img src="img/textfield-caption-high-contrast.png" width="232"> |
| placeholder | <img src="img/textfield-placeholder-dark.png" width="232"> | <img src="img/textfield-placeholder-light.png" width="232"> | <img src="img/textfield-placeholder-high-contrast.png" width="232"> |
| editing | <img src="img/textfield-editing-dark.png" width="232"> | <img src="img/textfield-editing-light.png" width="232"> | <img src="img/textfield-editing-high-contrast.png" width="232"> |

## Label

A line of text in a text style token; turned a quarter turn, a mixer strip's caption, its glyphs as sharp as upright ones.

**Made with**

- `Label::new(text)`
- `.with_token(text_style_token)`
- `.turned(TextTurn::Clockwise | CounterClockwise)`
- `.tabular()  // every digit as wide: a read-out that keeps its width`

**Reports** nothing.

**Theme tokens**: `text.body`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| normal | <img src="img/label-normal-dark.png" width="232"> | <img src="img/label-normal-light.png" width="232"> | <img src="img/label-normal-high-contrast.png" width="232"> |
| turned | <img src="img/label-turned-dark.png" width="232"> | <img src="img/label-turned-light.png" width="232"> | <img src="img/label-turned-high-contrast.png" width="232"> |

## Container

A box that lays its children out (taffy's flex and grid), with an optional background token, clipped or not.

**Made with**

- `Container::new()`
- `Container::with_background(token)`
- `.clipped()`

**Reports** nothing.

**Theme tokens**: `the background token it is given`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| with-background | <img src="img/container-with-background-dark.png" width="232"> | <img src="img/container-with-background-light.png" width="232"> | <img src="img/container-with-background-high-contrast.png" width="232"> |

## Slider

A value along a groove, dragged, stepped by keys, or typed.

**Made with**

- `Slider::horizontal(label, ValueRange::new(min, max, default), value)`
- `Slider::vertical(...)`
- `.with_tooltip(text)`
- `.disabled() / set_enabled(ctx, on)`
- `.with_scale(&[values])`
- `.with_colours(SliderColours { fill, thumb })  // the app's tint, None = the theme's`
- `slider.set_colours(ctx, SliderColours { .. })`
- `paint_slider_in(ctx, rect, Axis, proportion, SliderLook, state, &SliderColours)`
- `paint_slider(ctx, rect, Axis, proportion, SliderLook, state)`
- `slider_proportion_at(rect, Axis, point)`

**Reports** `ValueAction::Touch(bool)`, `Changed(value)`, `Committed(value)`.

**Theme tokens**: `slider.groove`, `slider.fill`, `slider.thumb`, `slider.thumb.edge`, `slider.scale`, `slider.detent.off`, `focus.ring`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| normal | <img src="img/slider-normal-dark.png" width="232"> | <img src="img/slider-normal-light.png" width="232"> | <img src="img/slider-normal-high-contrast.png" width="232"> |
| disabled | <img src="img/slider-disabled-dark.png" width="232"> | <img src="img/slider-disabled-light.png" width="232"> | <img src="img/slider-disabled-high-contrast.png" width="232"> |
| hover | <img src="img/slider-hover-dark.png" width="232"> | <img src="img/slider-hover-light.png" width="232"> | <img src="img/slider-hover-high-contrast.png" width="232"> |
| pressed | <img src="img/slider-pressed-dark.png" width="232"> | <img src="img/slider-pressed-light.png" width="232"> | <img src="img/slider-pressed-high-contrast.png" width="232"> |
| focused | <img src="img/slider-focused-dark.png" width="232"> | <img src="img/slider-focused-light.png" width="232"> | <img src="img/slider-focused-high-contrast.png" width="232"> |
| tinted | <img src="img/slider-tinted-dark.png" width="232"> | <img src="img/slider-tinted-light.png" width="232"> | <img src="img/slider-tinted-high-contrast.png" width="232"> |
| scale-on-default | <img src="img/slider-scale-on-default-dark.png" width="232"> | <img src="img/slider-scale-on-default-light.png" width="232"> | <img src="img/slider-scale-on-default-high-contrast.png" width="232"> |
| scale-off-default | <img src="img/slider-scale-off-default-dark.png" width="232"> | <img src="img/slider-scale-off-default-light.png" width="232"> | <img src="img/slider-scale-off-default-high-contrast.png" width="232"> |

## Fader

A mixing console's channel fader, painted by a view that paints its strips itself and does its own gesture (no widget): a groove lit to the value, a console cap, a scale with numbers whose default's mark is lit on the value, and a second value's mark (what a VCA makes of the level).

**Made with**

- `paint_fader(ctx, rect, proportion, FaderLook, state)`
- `paint_fader_in(ctx, rect, proportion, FaderLook, &FaderColours)`
- `FaderLook { scale: &[FaderMark { proportion, label }], default, second, fill }`
- `fader_layout(rect, proportion, second)`
- `fader_y(rect, proportion) / fader_proportion_at(rect, y)`

**Reports** nothing: the view does its own gesture.

**Theme tokens**: `fader.groove`, `fader.groove.edge`, `fader.fill`, `fader.tick`, `fader.detent.off`, `fader.cap`, `fader.cap.edge`, `fader.index`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| on-default | <img src="img/fader-on-default-dark.png" width="96"> | <img src="img/fader-on-default-light.png" width="96"> | <img src="img/fader-on-default-high-contrast.png" width="96"> |
| off-default | <img src="img/fader-off-default-dark.png" width="96"> | <img src="img/fader-off-default-light.png" width="96"> | <img src="img/fader-off-default-high-contrast.png" width="96"> |
| second-value | <img src="img/fader-second-value-dark.png" width="96"> | <img src="img/fader-second-value-light.png" width="96"> | <img src="img/fader-second-value-high-contrast.png" width="96"> |

## Knob

A rotary value: an arc from the minimum (or the centre, bipolar) to the value, a caption and its read-out; compact, the app's small one (a send's level and pan), its size alone with dots on its edge, a read-out only when asked.

**Made with**

- `Knob::new(caption, ValueRange, value)`
- `.bipolar()`
- `.with_format(f)`
- `.with_format_fn(closure)`
- `set_format(ctx, closure)`
- `.with_parse(f)`
- `set_enabled(ctx, on)`
- `Knob::compact(ValueRange, value)`
- `.size(px)`
- `.with_read_out()`
- `.lit(token)`
- `.travel(px)`
- `.with_label(name)`
- `paint_knob(ctx, rect, proportion, KnobLook, state)`
- `paint_knob_in(ctx, rect, proportion, KnobLook, &KnobColours)`
- `knob_rect_for_ring(ring)`

**Reports** `ValueAction::Touch(bool)`, `Changed(value)`, `Committed(value)`.

**Theme tokens**: `knob.well`, `knob.ring`, `knob.ring.lit`, `knob.gap`, `knob.cap`, `knob.cap.shade`, `knob.needle`, `knob.detent.off`, `control.text`, `focus.ring`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| normal | <img src="img/knob-normal-dark.png" width="112"> | <img src="img/knob-normal-light.png" width="112"> | <img src="img/knob-normal-high-contrast.png" width="112"> |
| bipolar | <img src="img/knob-bipolar-dark.png" width="112"> | <img src="img/knob-bipolar-light.png" width="112"> | <img src="img/knob-bipolar-high-contrast.png" width="112"> |
| hover | <img src="img/knob-hover-dark.png" width="112"> | <img src="img/knob-hover-light.png" width="112"> | <img src="img/knob-hover-high-contrast.png" width="112"> |
| pressed | <img src="img/knob-pressed-dark.png" width="112"> | <img src="img/knob-pressed-light.png" width="112"> | <img src="img/knob-pressed-high-contrast.png" width="112"> |
| focused | <img src="img/knob-focused-dark.png" width="112"> | <img src="img/knob-focused-light.png" width="112"> | <img src="img/knob-focused-high-contrast.png" width="112"> |
| disabled | <img src="img/knob-disabled-dark.png" width="112"> | <img src="img/knob-disabled-light.png" width="112"> | <img src="img/knob-disabled-high-contrast.png" width="112"> |
| compact | <img src="img/knob-compact-dark.png" width="112"> | <img src="img/knob-compact-light.png" width="112"> | <img src="img/knob-compact-high-contrast.png" width="112"> |
| compact-bipolar | <img src="img/knob-compact-bipolar-dark.png" width="112"> | <img src="img/knob-compact-bipolar-light.png" width="112"> | <img src="img/knob-compact-bipolar-high-contrast.png" width="112"> |
| compact-read-out | <img src="img/knob-compact-read-out-dark.png" width="112"> | <img src="img/knob-compact-read-out-light.png" width="112"> | <img src="img/knob-compact-read-out-high-contrast.png" width="112"> |
| compact-18 | <img src="img/knob-compact-18-dark.png" width="112"> | <img src="img/knob-compact-18-light.png" width="112"> | <img src="img/knob-compact-18-high-contrast.png" width="112"> |

## NumberEntry

A number, dragged up and down or typed in place.

**Made with**

- `NumberEntry::new(value, min, max)`
- `.with_drag_step(per_pixel)`
- `.with_key_step(step)`
- `.with_format(f)`
- `.with_parse(f)`
- `.with_text_token(token)`
- `.with_label(text)  // what assistive technologies hear`
- `.disabled() / set_enabled(ctx, on)  // shows its value, takes nothing`

**Reports** `NumberAction::Changed(value)` while dragged, `NumberAction::Committed(value)`.

**Theme tokens**: `number.background`, `number.border`, `number.text`, `field.radius`, `field.*`, `focus.ring`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| normal | <img src="img/numberentry-normal-dark.png" width="128"> | <img src="img/numberentry-normal-light.png" width="128"> | <img src="img/numberentry-normal-high-contrast.png" width="128"> |
| hover | <img src="img/numberentry-hover-dark.png" width="128"> | <img src="img/numberentry-hover-light.png" width="128"> | <img src="img/numberentry-hover-high-contrast.png" width="128"> |
| focused | <img src="img/numberentry-focused-dark.png" width="128"> | <img src="img/numberentry-focused-light.png" width="128"> | <img src="img/numberentry-focused-high-contrast.png" width="128"> |
| disabled | <img src="img/numberentry-disabled-dark.png" width="128"> | <img src="img/numberentry-disabled-light.png" width="128"> | <img src="img/numberentry-disabled-high-contrast.png" width="128"> |

## Progress

How far a job is: a bar filled to its fraction, or running when the fraction is unknown.

**Made with**

- `Progress::new(Some(fraction) | None)`

**Reports** nothing.

**Theme tokens**: `progress.track`, `progress.fill`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| fraction | <img src="img/progress-fraction-dark.png" width="232"> | <img src="img/progress-fraction-light.png" width="232"> | <img src="img/progress-fraction-high-contrast.png" width="232"> |
| indeterminate | <img src="img/progress-indeterminate-dark.png" width="232"> | <img src="img/progress-indeterminate-light.png" width="232"> | <img src="img/progress-indeterminate-high-contrast.png" width="232"> |

## Meter

A level meter fed from another thread (`MeterSource::push`, lock-free): the level, its held peak, and a clip light.

**Made with**

- `Meter::new(MeterSource::new())`
- `.with_label(text)  // what assistive technologies hear`
- `meter.set_active(ctx, on)`

**Reports** nothing.

**Theme tokens**: `meter.background`, `meter.low`, `meter.high`, `meter.hold`, `meter.clip`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| level | <img src="img/meter-level-dark.png" width="56"> | <img src="img/meter-level-light.png" width="56"> | <img src="img/meter-level-high-contrast.png" width="56"> |
| loud | <img src="img/meter-loud-dark.png" width="56"> | <img src="img/meter-loud-light.png" width="56"> | <img src="img/meter-loud-high-contrast.png" width="56"> |
| clipped | <img src="img/meter-clipped-dark.png" width="56"> | <img src="img/meter-clipped-light.png" width="56"> | <img src="img/meter-clipped-high-contrast.png" width="56"> |

## List

Rows of text, chosen by click, Shift and Cmd/Ctrl, and the arrows; virtualised.

**Made with**

- `List::new(count, |i| label)`
- `.multi()`
- `.with_icons(|i| Option<ImageId>)  // set_icons to change them`

**Reports** `ListAction::Selected(indices)`, `ListAction::Activated(index)`.

**Theme tokens**: `row.text`, `row.selected`, `row.alt`, `focus.ring`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| normal | <img src="img/list-normal-dark.png" width="212"> | <img src="img/list-normal-light.png" width="212"> | <img src="img/list-normal-high-contrast.png" width="212"> |
| selected | <img src="img/list-selected-dark.png" width="212"> | <img src="img/list-selected-light.png" width="212"> | <img src="img/list-selected-high-contrast.png" width="212"> |
| icons | <img src="img/list-icons-dark.png" width="212"> | <img src="img/list-icons-light.png" width="212"> | <img src="img/list-icons-high-contrast.png" width="212"> |

## VirtualList

Rows of any widget, made only while they are on screen (`RowMaker`), for long lists in a `ScrollView`.

**Made with**

- `VirtualList::new(count, row_height, Box::new(|i| widget))`
- `.with_width(w)`
- `.with_label(text)  // what assistive technologies hear`

**Reports** what its rows report.

**Theme tokens**: none of its own.

| state | Dark | Light | High Contrast |
|---|---|---|---|
| normal | <img src="img/virtuallist-normal-dark.png" width="212"> | <img src="img/virtuallist-normal-light.png" width="212"> | <img src="img/virtuallist-normal-high-contrast.png" width="212"> |

## Table

Rows in columns under a header; columns resized by their edges, sorted by their titles. Cells may be typed into in place, the others drawn muted.

**Made with**

- `Table::new(vec![Column::new(title, width), ..], count, |row, column| text)`
- `.multi()`
- `.editable(|row, column| bool)  // a double click opens a field over the cell`
- `table.edit_cell(ctx, row, column)`
- `table.refresh(ctx)  // new content, the same count`

**Reports** `TableAction::Selected(indices)`, `Activated(index)`, `CellClicked { row, column }`, `CellActivated { row, column }`, `CellEdited { row, column, text }`, `Context { row, at }`, sorting by a title.

**Theme tokens**: `table.header`, `table.header.text`, `table.rule`, `row.text`, `row.selected`, `row.alt`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| normal | <img src="img/table-normal-dark.png" width="232"> | <img src="img/table-normal-light.png" width="232"> | <img src="img/table-normal-high-contrast.png" width="232"> |
| selected | <img src="img/table-selected-dark.png" width="232"> | <img src="img/table-selected-light.png" width="232"> | <img src="img/table-selected-high-contrast.png" width="232"> |
| editable | <img src="img/table-editable-dark.png" width="232"> | <img src="img/table-editable-light.png" width="232"> | <img src="img/table-editable-high-contrast.png" width="232"> |
| editing | <img src="img/table-editing-dark.png" width="232"> | <img src="img/table-editing-light.png" width="232"> | <img src="img/table-editing-high-contrast.png" width="232"> |

## Tree

Items under items, folded and unfolded by their disclosure.

**Made with**

- `Tree::new(vec![TreeItem { id, label, children }, ..])`
- `.multi()`

**Reports** `TreeAction::Selected(ids)`, `Activated(id)`, `Expanded(id, open)`.

**Theme tokens**: `row.text`, `row.selected`, `row.alt`, `focus.ring`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| normal | <img src="img/tree-normal-dark.png" width="212"> | <img src="img/tree-normal-light.png" width="212"> | <img src="img/tree-normal-high-contrast.png" width="212"> |
| selected | <img src="img/tree-selected-dark.png" width="212"> | <img src="img/tree-selected-light.png" width="212"> | <img src="img/tree-selected-high-contrast.png" width="212"> |

## Tabs

A strip of titles over pages, one page shown; titles that do not fit wait behind a » button whose menu lists them.

**Made with**

- `Tabs::new(&titles, selected)`

**Reports** `TabsAction::Selected(index)`.

**Theme tokens**: `tab`, `tab.text`, `tab.strip`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| normal | <img src="img/tabs-normal-dark.png" width="292"> | <img src="img/tabs-normal-light.png" width="292"> | <img src="img/tabs-normal-high-contrast.png" width="292"> |
| overflow | <img src="img/tabs-overflow-dark.png" width="292"> | <img src="img/tabs-overflow-light.png" width="292"> | <img src="img/tabs-overflow-high-contrast.png" width="292"> |
| hover | <img src="img/tabs-hover-dark.png" width="292"> | <img src="img/tabs-hover-light.png" width="292"> | <img src="img/tabs-hover-high-contrast.png" width="292"> |

## ScrollView

A viewport over larger content, with bars that appear when it overflows; views can be synced along an axis.

**Made with**

- `ScrollView::new()`
- `.with_zoom_grips()`
- `.synced(group, axis)`
- `.without_bar(axis)`

**Reports** `ScrollAction::Scrolled(offset)`.

**Theme tokens**: `scroll.track`, `scroll.size`, `scroll.line`, `scroll.thumb`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| overflowing | <img src="img/scrollview-overflowing-dark.png" width="232"> | <img src="img/scrollview-overflowing-light.png" width="232"> | <img src="img/scrollview-overflowing-high-contrast.png" width="232"> |
| hover | <img src="img/scrollview-hover-dark.png" width="232"> | <img src="img/scrollview-hover-light.png" width="232"> | <img src="img/scrollview-hover-high-contrast.png" width="232"> |

## ScrollBar

A bar on its own: the visible part of a range as a thumb, optionally with grips at its ends that zoom.

**Made with**

- `ScrollBar::new(Axis::Horizontal | Vertical)`
- `.with_metrics(content, visible, offset)`
- `.with_zoom_grips()`

**Reports** `ScrollBarAction::Scrolled(offset)`, `ScrollBarAction::Zoom { factor, anchor_start }`.

**Theme tokens**: `scroll.track`, `scroll.thumb`, `scroll.grip`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| normal | <img src="img/scrollbar-normal-dark.png" width="232"> | <img src="img/scrollbar-normal-light.png" width="232"> | <img src="img/scrollbar-normal-high-contrast.png" width="232"> |
| zoom-grips | <img src="img/scrollbar-zoom-grips-dark.png" width="232"> | <img src="img/scrollbar-zoom-grips-light.png" width="232"> | <img src="img/scrollbar-zoom-grips-high-contrast.png" width="232"> |
| hover | <img src="img/scrollbar-hover-dark.png" width="232"> | <img src="img/scrollbar-hover-light.png" width="232"> | <img src="img/scrollbar-hover-high-contrast.png" width="232"> |

## MenuBar

A window's row of menu titles, drawn by the toolkit; a title opens the menu the app gives it.

**Made with**

- `MenuBar::new(&titles)`
- `bar.open(ctx, index, menu)  // on `Opening(index)``

**Reports** `MenuBarAction::Opening(index)`; the menu's `MenuAction::Chosen(id)`.

**Theme tokens**: `menu.text`, `menu.bar.hover`, `menu.highlight`, `menu.radius`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| normal | <img src="img/menubar-normal-dark.png" width="440"> | <img src="img/menubar-normal-light.png" width="440"> | <img src="img/menubar-normal-high-contrast.png" width="440"> |
| hover | <img src="img/menubar-hover-dark.png" width="440"> | <img src="img/menubar-hover-light.png" width="440"> | <img src="img/menubar-hover-high-contrast.png" width="440"> |
| open | <img src="img/menubar-open-dark.png" width="440"> | <img src="img/menubar-open-light.png" width="440"> | <img src="img/menubar-open-high-contrast.png" width="440"> |
| open-icons-and-swatches | <img src="img/menubar-open-icons-and-swatches-dark.png" width="440"> | <img src="img/menubar-open-icons-and-swatches-light.png" width="440"> | <img src="img/menubar-open-icons-and-swatches-high-contrast.png" width="440"> |

## MenuPopup

A menu (`Menu`, data: commands with shortcuts, ticks and disabled ones, separators, submenus) shown as a popup: a context menu, a bar's menu, a combo's list. Taller than its room, it scrolls by whole rows: the wheel, the keyboard, the arrow strips under a resting pointer.

**Made with**

- `Menu::new().command(MenuCommand::new(id, label).shortcut(s).checked(on).disabled()).separator().submenu(label, menu)`
- `MenuCommand::new(id, label).icon(image) | .swatch(colour)`
- `menu.submenu_with(label, MenuDecor::Icon(image) | MenuDecor::Swatch(colour), menu)`
- `ctx.show_menu(menu, anchor, Placement::At | Below | ..)`
- `ui.modifiers()  // held at the choice`

**Reports** `MenuAction::Chosen(id)`, to the widget that opened it.

**Theme tokens**: `menu.background`, `menu.border`, `menu.shadow`, `menu.highlight`, `menu.text`, `menu.shortcut`, `menu.swatch.edge`, `menu.separator`, `menu.separator.line`, `menu.row`, `menu.radius`, `menu.padding`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| open | <img src="img/menupopup-open-dark.png" width="260"> | <img src="img/menupopup-open-light.png" width="260"> | <img src="img/menupopup-open-high-contrast.png" width="260"> |
| swatches-ticked | <img src="img/menupopup-swatches-ticked-dark.png" width="260"> | <img src="img/menupopup-swatches-ticked-light.png" width="260"> | <img src="img/menupopup-swatches-ticked-high-contrast.png" width="260"> |
| icons-and-swatches | <img src="img/menupopup-icons-and-swatches-dark.png" width="260"> | <img src="img/menupopup-icons-and-swatches-light.png" width="260"> | <img src="img/menupopup-icons-and-swatches-high-contrast.png" width="260"> |
| scrolling | <img src="img/menupopup-scrolling-dark.png" width="260"> | <img src="img/menupopup-scrolling-light.png" width="260"> | <img src="img/menupopup-scrolling-high-contrast.png" width="260"> |

## Tooltip

The text a widget gives (`Widget::tooltip`), shown by the toolkit after the pointer rests on it, beside the pointer, inside the window.

**Made with**

- `Button::new(..).with_tooltip(text)  // or any widget's `tooltip()``

**Reports** nothing.

**Theme tokens**: `tooltip.background`, `tooltip.border`, `tooltip.text`, `tooltip.radius`, `tooltip.padding`, `tooltip.delay`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| shown | <img src="img/tooltip-shown-dark.png" width="300"> | <img src="img/tooltip-shown-light.png" width="300"> | <img src="img/tooltip-shown-high-contrast.png" width="300"> |

## Dock

The app's panels in splits and tab groups, dragged between them, floated into windows and back; the app owns the tree (`DockNode`).

**Made with**

- `Dock::new(name)`
- `.floating()  // a frameless window's dock: its headers move it, pin it, dock back`
- `ui.add_dock_panel(dock, id, widget, PanelInfo::new(title))`
- `ui.set_dock_tree(dock, DockNode::Split { .. } | DockNode::Tabs { .. })`
- `ui.set_dock_pinned(dock, on)  // a floating dock's pin lit`

**Reports** `DockAction` (tabs chosen, dividers dragged, drops on zones and walls, close, float, `TabMenu { panel, at }` on a tab's secondary click without selecting it; in a floating dock, float docks back and `Pin { dock, on }`).

**Theme tokens**: `dock.divider`, `dock.header`, `dock.tab`, `dock.tab.text`, `dock.button`, `dock.button.text`, `dock.pin`, `dock.overlay`, `dock.overlay.edge`

| state | Dark | Light | High Contrast |
|---|---|---|---|
| split | <img src="img/dock-split-dark.png" width="392"> | <img src="img/dock-split-light.png" width="392"> | <img src="img/dock-split-high-contrast.png" width="392"> |
| floating | <img src="img/dock-floating-dark.png" width="392"> | <img src="img/dock-floating-light.png" width="392"> | <img src="img/dock-floating-high-contrast.png" width="392"> |
| floating-pinned | <img src="img/dock-floating-pinned-dark.png" width="392"> | <img src="img/dock-floating-pinned-light.png" width="392"> | <img src="img/dock-floating-pinned-high-contrast.png" width="392"> |

## NativeHost

A place for a native child view (a plug-in's or a device's editor) that the platform adapter moves, clips and hides with it. It draws nothing itself: the picture is the empty place.

**Made with**

- `NativeHost::new()`
- `shell.attach_native(host, raw_window_handle)`

**Reports** nothing; the `Ui` reports where it is (`NativeChange`).

**Theme tokens**: none of its own.

| state | Dark | Light | High Contrast |
|---|---|---|---|
| empty | <img src="img/nativehost-empty-dark.png" width="232"> | <img src="img/nativehost-empty-light.png" width="232"> | <img src="img/nativehost-empty-high-contrast.png" width="232"> |

## SurfaceView

A rectangle the app draws into with the GPU (`SurfacePainter`), composited with the widgets: a waveform, a spectrum. Without a painter it shows nothing but its place.

**Made with**

- `SurfaceView::new(ui.new_surface())`
- `.with_label(text)  // what assistive technologies hear`

**Reports** nothing.

**Theme tokens**: none of its own.

| state | Dark | Light | High Contrast |
|---|---|---|---|
| unpainted | <img src="img/surfaceview-unpainted-dark.png" width="232"> | <img src="img/surfaceview-unpainted-light.png" width="232"> | <img src="img/surfaceview-unpainted-high-contrast.png" width="232"> |

