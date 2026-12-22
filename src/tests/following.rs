//! Between two drawings she keeps her pose, but not her distance from a moving
//! window or hand.
use super::*;

/// Where the middle of her face is on screen.
fn face(p: &Pet) -> Vec2 {
    let points = &p.drawing.points[rig().parts[rig::FACE].vertices.clone()];
    let sum: glam::Vec3 = points.iter().sum();
    p.drawing
        .screen_point((sum / points.len() as f32).truncate())
}

#[test]
fn a_moving_window_carries_the_current_drawing_without_a_jump_at_the_next() {
    let r = rig();
    let mut p = pet();
    let sill = ledge(7, -1.3, 1.1, 0.74);
    p.brain.set_ledges(vec![sill], 1.);
    let grip = grab_tie(&mut p);
    p.moved(r, grip + Vec2::Y * 1.34, 0.2);
    steps(&mut p, 14);
    p.button(r, false, 0.92);
    steps(&mut p, 60);
    let (_, from) = p.brain.seat().expect("on the window");
    let (shown, frame) = (face(&p), p.frame);
    let by = Vec2::new(0.05, 0.02);
    p.brain.set_ledges(
        vec![ledges::Ledge {
            anchor: sill.anchor + by.x,
            left: sill.left + by.x,
            right: sill.right + by.x,
            y: sill.y + by.y,
            ..sill
        }],
        1.,
    );
    let (id, to) = p.brain.seat().unwrap();
    assert_eq!(id, sill.id);
    assert!((to - from).distance(by) < 1e-5);
    p.ride(to - from);
    assert_eq!(p.frame, frame, "the pose waits for its turn");
    assert!((face(&p) - shown).distance(by) < 1e-5);
    p.step(r);
    // Only her own small movements may be left.
    assert!((face(&p) - shown).distance(by) < 0.03, "carried twice");
}

#[test]
fn the_held_point_stays_under_the_hand_between_drawings() {
    let r = rig();
    let mut p = pet();
    let grip = grab_tie(&mut p);
    p.moved(r, grip + Vec2::Y * 0.5, 0.2);
    steps(&mut p, 10);
    assert_eq!(p.brain.act, Hold);
    let hit = p.brain.hold.unwrap();
    let held = |p: &Pet| {
        p.drawing
            .screen_point(hit.position(r, &p.drawing.points).truncate())
    };
    let frame = p.frame;
    for i in 1..=5 {
        let q = grip + Vec2::new(0.04 * i as f32, 0.5);
        p.moved(r, q, 0.75 + i as f32 * 0.005);
        p.stick();
        assert!(held(&p).distance(q) < 1e-3, "{:?} {q:?}", held(&p));
    }
    assert_eq!(p.frame, frame);
    assert_eq!(p.stick().length(), 0., "nothing left to catch up");
}

#[test]
fn the_held_drawing_stays_inside_the_screen_between_poses() {
    let r = rig();
    let mut p = pet();
    let from = grab_tie(&mut p) + Vec2::Y * 0.6;
    p.moved(r, from, 0.2);
    steps(&mut p, 10);
    let edge = Vec2::new(p.brain.limits.x - 0.01, from.y);
    for i in 1..=48 {
        let t = 0.7 + i as f32 / 120.;
        p.moved(r, from.lerp(edge, (i as f32 / 42.).min(1.)), t);
        p.advance(r, 1. / 120., t);
        p.stick();
        check(&p);
    }
}

#[test]
fn a_flick_shows_the_last_touch_even_when_it_arrives_on_release() {
    use winit::event::TouchPhase::*;
    let r = rig();
    let view = View::new(1024, 704, 1.);
    let mut input = touch::TouchInput::default();
    let mut p = pet();
    let start = visible(&p, rig::TIE);
    let grip = start + Vec2::Y * 0.7;
    let end = grip + Vec2::new(0.16, 0.05);
    let mut send =
        |p: &mut Pet, phase, q, t| input.event(finger(&view, 1, phase, q), t, &view, 1., r, p);
    send(&mut p, Started, start, 0.);
    send(&mut p, Moved, grip, 0.2);
    steps(&mut p, 10);
    let hit = p.brain.hold.unwrap();
    let frame = p.frame;
    send(&mut p, Ended, end, 0.71);
    assert_eq!(p.brain.act, Drop);
    p.advance(r, 1. / 120., 0.71);
    let slide = p.stick();
    let held = p
        .drawing
        .screen_point(hit.position(r, &p.drawing.points).truncate());
    assert_eq!(p.frame, frame);
    assert!(held.distance(end) < 1e-4, "{held} {end}");
    assert!(slide.distance(end - grip) < 1e-4);
    assert_eq!(p.stick(), Vec2::ZERO);
}

#[test]
fn a_click_releases_the_latest_hanging_position_once() {
    let r = rig();
    let mut p = pet();
    let start = Vec2::new(0., 1.43);
    p.moved(r, start, 0.);
    p.brain.enter(Hang);
    steps(&mut p, 6);
    assert_eq!(p.stick(), Vec2::ZERO, "the pose already includes the grip");
    let by = Vec2::new(0.08, 0.06);
    p.moved(r, start + by * 0.5, 0.31);
    p.moved(r, start + by, 0.32);
    p.button(r, true, 0.32);
    assert_eq!(p.brain.act, Drop);
    assert!(p.stick().distance(by) < 1e-4);
    assert_eq!(p.stick(), Vec2::ZERO);
}
