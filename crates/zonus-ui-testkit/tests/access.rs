//! AccessKit queries and text snapshots: a test finds what a screen reader would name, presses
//! it where it is on the screen, at any scale, and compares the whole tree with a reference.

use std::path::PathBuf;

use zonus_ui::accesskit::{Action, Role};
use zonus_ui::{Button, ButtonAction, CheckState, Checkbox, Container, Size, Toggle, ToggleAction};
use zonus_ui_testkit::snapshot::{check_text_as, new_path};
use zonus_ui_testkit::{Harness, assert_text_snapshot, fixed};

fn panel(scale: f32) -> Harness {
    let mut h = Harness::with_root(Container::new(), Size::new(300.0, 200.0), scale);
    h.add_styled(Button::new("Play"), fixed(100.0, 30.0));
    h.add_styled(Button::new("Stop").disabled(), fixed(100.0, 30.0));
    h.add_styled(Toggle::new("Loop", true), fixed(120.0, 24.0));
    h.add_styled(Checkbox::new("Snap", CheckState::Mixed), fixed(120.0, 24.0));
    h
}

#[test]
fn a_node_found_by_its_name_is_pressed_where_it_is_at_any_scale() {
    for (scale, ui_scale) in [(1.0, 1.0), (2.0, 1.0), (2.0, 1.5)] {
        let mut h = panel(scale);
        h.ui.set_ui_scale(ui_scale);
        h.frame();
        let play = h.access().get(Role::Button, Some("Play"));
        let b = play.bounds.unwrap();
        assert!(
            (b.w - 100.0 * ui_scale).abs() < 0.01,
            "bounds in the platform's pixels at {scale}x, UI {ui_scale}: {b:?}"
        );
        h.click_on(Role::Button, Some("Play"));
        assert_eq!(
            h.actions_from::<ButtonAction>(),
            [(play.widget(), ButtonAction::Pressed { clicks: 1 })],
            "at {scale}x, UI {ui_scale}"
        );
    }
}

#[test]
fn queries_find_by_role_label_and_widget() {
    let mut h = panel(1.0);
    let tree = h.access();
    assert_eq!(tree.all(Role::Button).len(), 2);
    assert!(tree.find(Role::Button, Some("Rewind")).is_none());
    let toggle = tree.get(Role::Switch, None);
    assert_eq!(toggle.label(), Some("Loop"));
    assert_eq!(
        tree.of(toggle.widget()).map(|n| n.role()),
        Some(Role::Switch)
    );
    assert_eq!(tree.focus().role(), Role::Window, "nothing has the focus");
}

#[test]
fn an_assistive_technologys_action_reaches_the_widget() {
    let mut h = panel(1.0);
    assert!(h.access_action(Role::Switch, Some("Loop"), Action::Click, None));
    assert_eq!(h.actions::<ToggleAction>(), [ToggleAction::Changed(false)]);
}

#[test]
fn the_tree_reads_as_its_reference() {
    let mut h = panel(1.0);
    assert_text_snapshot!("panel_outline", h.access().outline());
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("snapshots");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.txt"));
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(new_path(&path));
    path
}

#[test]
fn a_missing_or_different_reference_fails_and_leaves_what_the_test_got() {
    let path = scratch("mechanism");
    let e = check_text_as(&path, "a\nb\n", false).unwrap_err();
    assert!(e.contains("no reference"), "{e}");
    assert_eq!(std::fs::read_to_string(new_path(&path)).unwrap(), "a\nb\n");
    check_text_as(&path, "a\nb\n", true).unwrap();
    assert!(!new_path(&path).exists(), "accepting clears the fresh file");
    check_text_as(&path, "a\nb\n", false).unwrap();
    let e = check_text_as(&path, "a\nc\n", false).unwrap_err();
    assert!(
        e.contains("line 2") && e.contains("\"b\"") && e.contains("\"c\""),
        "{e}"
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "a\nb\n",
        "the reference is kept"
    );
}

#[test]
fn an_image_within_the_tolerance_passes_and_one_beyond_fails() {
    use zonus_ui_testkit::snapshot::{check_image_as, diff_rgba};
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("snapshots");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("square.png");
    let _ = std::fs::remove_file(&path);
    let grey = vec![0x80u8; 10 * 10 * 4];
    assert!(
        check_image_as(&path, 10, 10, &grey, false).is_err(),
        "no reference yet"
    );
    check_image_as(&path, 10, 10, &grey, true).unwrap();
    let mut close = grey.clone();
    close[0] = 0x82;
    let d = check_image_as(&path, 10, 10, &close, false).unwrap();
    assert_eq!((d.worst, d.differing), (2, 0), "{d:?}");
    let mut far = grey.clone();
    far[0] = 0x90;
    let e = check_image_as(&path, 10, 10, &far, false).unwrap_err();
    assert!(e.contains("1 of 100 pixels"), "{e}");
    assert_eq!(diff_rgba(&grey, &far).worst, 0x10);
    assert!(
        check_image_as(&path, 5, 5, &grey[..100], false).is_err(),
        "another size"
    );
}
