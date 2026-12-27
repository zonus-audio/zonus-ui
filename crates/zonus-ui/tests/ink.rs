//! The ink a text over an app-picked fill is drawn in (`readable_ink`).

use zonus_ui::{Colour, readable_ink};

#[test]
fn the_ink_that_reads_better_is_chosen() {
    let (dark, light) = (Colour::rgb(0x121316), Colour::rgb(0xffffff));
    assert_eq!(
        readable_ink(Colour::rgb(0xffff00), dark, light),
        dark,
        "yellow takes the dark"
    );
    assert_eq!(
        readable_ink(Colour::rgb(0xd2be3c), dark, light),
        dark,
        "a pale gold too"
    );
    assert_eq!(
        readable_ink(Colour::rgb(0x1e3a8a), dark, light),
        light,
        "dark blue the light"
    );
    assert_eq!(readable_ink(Colour::rgb(0x3c3e46), dark, light), light);
}
