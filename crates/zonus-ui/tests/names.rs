//! What assistive technologies call a control: a combo, a meter and a number field read their value
//! without saying what it is, unless the app names them.

use zonus_ui::{Combo, Meter, MeterSource, NumberEntry, Size};
use zonus_ui_testkit::{Harness, fixed};

#[test]
fn a_combo_a_meter_and_a_number_field_take_a_name() {
    let mut h = Harness::new(Size::new(400.0, 200.0));
    let combo = h.add_styled(
        Combo::new(&["Dark", "Light"], 0).with_label("Theme"),
        fixed(120.0, 28.0),
    );
    let meter = h.add_styled(
        Meter::new(MeterSource::new()).with_label("Track 1 level"),
        fixed(8.0, 100.0),
    );
    let number = h.add_styled(
        NumberEntry::new(120.0, 20.0, 300.0).with_label("Tempo"),
        fixed(80.0, 28.0),
    );
    let tree = h.access();
    let name = |id| tree.of(id).and_then(|n| n.label().map(str::to_owned));
    assert_eq!(name(combo).as_deref(), Some("Theme"));
    assert_eq!(name(meter).as_deref(), Some("Track 1 level"));
    assert_eq!(name(number).as_deref(), Some("Tempo"));
    // The value is still the value, beside the name.
    assert_eq!(tree.of(combo).unwrap().node.value(), Some("Dark"));
}

#[test]
fn a_list_takes_a_name_and_containers_are_groups_every_platform_knows() {
    use zonus_ui::accesskit::Role;
    use zonus_ui::{Dock, Label, NativeHost, VirtualList};
    let mut h = Harness::new(Size::new(400.0, 300.0));
    let list = h.add_styled(
        VirtualList::new(
            3,
            20.0,
            Box::new(|i| Box::new(Label::new(format!("row {i}")))),
        )
        .with_label("Track names"),
        fixed(200.0, 60.0),
    );
    let dock = h.add_styled(Dock::new("main"), fixed(200.0, 100.0));
    let host = h.add_styled(NativeHost::new(), fixed(100.0, 100.0));
    let tree = h.access();
    assert_eq!(
        tree.of(list)
            .and_then(|n| n.label().map(str::to_owned))
            .as_deref(),
        Some("Track names")
    );
    // AccessKit for macOS has no role for a pane: it would be AXUnknown, a role VoiceOver does not know.
    assert_eq!(tree.of(dock).map(|n| n.role()), Some(Role::Group));
    assert_eq!(tree.of(host).map(|n| n.role()), Some(Role::Group));
}
