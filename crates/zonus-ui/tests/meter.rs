//! The catalogue's meter: the audio side writes peaks into a lock-free `MeterSource` from its own
//! thread; the meter reads it once per frame while active, falls at its release rate, holds the
//! peak for a while, latches a clip until clicked, and costs nothing while inactive.

use std::sync::Arc;
use std::time::Duration;

use zonus_ui::{Meter, MeterSource, Point, Size, WidgetId, accesskit};
use zonus_ui_testkit::{Harness, fixed};

fn fx() -> (Harness, WidgetId, Arc<MeterSource>) {
    let source = MeterSource::new();
    let (h, id) = Harness::single(
        Meter::new(source.clone()),
        Size::new(100.0, 200.0),
        fixed(12.0, 132.0),
    );
    (h, id, source)
}

/// A frame `ms` after the start, on the harness's clock.
fn frame(h: &mut Harness, ms: u64) {
    let by = Duration::from_millis(ms)
        .checked_sub(h.elapsed())
        .expect("frames go forward in time");
    h.advance(by);
}

fn meter(h: &Harness, id: WidgetId) -> &Meter {
    h.ui.widget::<Meter>(id).unwrap()
}

fn activate(h: &mut Harness, id: WidgetId) {
    h.ui.with_widget::<Meter, _>(id, |m, ctx| m.set_active(ctx, true));
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.05
}

#[test]
fn an_active_meter_reads_the_loudest_peak_since_its_last_frame() {
    let (mut h, id, source) = fx();
    activate(&mut h, id);
    frame(&mut h, 16);
    let s = source.clone();
    // From another thread, as the audio callback would.
    std::thread::spawn(move || {
        s.push(0.25);
        s.push(0.5);
        s.push(0.1);
    })
    .join()
    .unwrap();
    frame(&mut h, 32);
    assert!(
        close(meter(&h, id).level_db(), -6.02),
        "the loudest of the three: {}",
        meter(&h, id).level_db()
    );
    assert!(h.ui.needs_frame(h.window), "and it keeps reading");
}

#[test]
fn a_meter_falls_at_its_release_rate_and_holds_the_peak_a_while() {
    let (mut h, id, source) = fx();
    activate(&mut h, id);
    frame(&mut h, 0);
    source.push(0.5);
    frame(&mut h, 16);
    let peak = meter(&h, id).level_db();
    // Half a second of silence: 24 dB/s down.
    for ms in (32..=516).step_by(16) {
        frame(&mut h, ms);
    }
    let fell = meter(&h, id).level_db();
    assert!(
        (peak - fell - 12.0).abs() < 0.5,
        "12 dB in half a second: {peak} -> {fell}"
    );
    assert!(
        close(meter(&h, id).hold_db(), peak),
        "the hold stays: {}",
        meter(&h, id).hold_db()
    );
    for ms in (532..=2000).step_by(16) {
        frame(&mut h, ms);
    }
    assert!(
        meter(&h, id).hold_db() < peak - 1.0,
        "after 1.5 s the hold falls too: {}",
        meter(&h, id).hold_db()
    );
}

#[test]
fn a_clip_stays_lit_until_clicked() {
    let (mut h, id, source) = fx();
    activate(&mut h, id);
    frame(&mut h, 0);
    source.push(1.2);
    frame(&mut h, 16);
    for ms in (32..=3000).step_by(16) {
        frame(&mut h, ms);
    }
    assert!(meter(&h, id).clipped(), "long after the overload");
    let r = h.ui.rect(id).unwrap();
    let at = Point::new(r.x + 6.0, r.y + 4.0);
    frame(&mut h, 3010);
    h.click(at);
    assert!(!meter(&h, id).clipped(), "a click clears it");
}

#[test]
fn an_inactive_meter_costs_nothing() {
    let (mut h, id, source) = fx();
    source.push(0.5);
    frame(&mut h, 16);
    assert!(!h.ui.needs_frame(h.window), "no frames while inactive");
    assert!(meter(&h, id).level_db() <= -59.0, "and nothing read");
    activate(&mut h, id);
    frame(&mut h, 32);
    h.ui.with_widget::<Meter, _>(id, |m, ctx| m.set_active(ctx, false));
    frame(&mut h, 48);
    assert!(!h.ui.needs_frame(h.window), "stopped again");
}

#[test]
fn assistive_technologies_read_the_level() {
    let (mut h, id, source) = fx();
    activate(&mut h, id);
    frame(&mut h, 0);
    source.push(0.5);
    frame(&mut h, 16);
    let n = h.access().of(id).unwrap().node;
    assert_eq!(n.role(), accesskit::Role::Meter);
    let v = n.numeric_value().unwrap();
    assert!((v + 6.02).abs() < 0.1, "{v}");
    assert_eq!(
        (n.min_numeric_value(), n.max_numeric_value()),
        (Some(-60.0), Some(6.0))
    );
}
