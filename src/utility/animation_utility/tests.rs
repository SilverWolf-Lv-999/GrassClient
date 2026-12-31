use super::*;

#[test]
fn spring_recoils_without_selecting_an_extra_card() {
    let mut pager = Pager::default();
    let start = Instant::now();
    for (target, ms) in [(1, 0), (0, 400)] {
        let now = start + Duration::from_millis(ms);
        pager.index = target;
        assert!(pager.advance(now));
        assert!(pager.advance(now + Duration::from_millis(200)));
        assert_eq!(pager.position, target as f32);
        let overshoot =
            (pager.visual_position() - target as f32) * if target == 0 { -1. } else { 1. };
        assert!((0.03..0.08).contains(&overshoot));
        assert!(!pager.advance(now + Duration::from_millis(310)));
        assert_eq!(pager.visual_position(), target as f32);
    }
}

#[test]
fn opposite_panel_turns_mirror_each_other_and_fit_the_stage() {
    let start = Instant::now();
    let duration = Duration::from_millis(300);
    for height in [108., 220., 576.] {
        let face = Rect::from_xywh(66., 30., 528., height);
        let mut left = Flip::default();
        let mut right = Flip::default();
        for ms in 0..=300 {
            let now = start + Duration::from_millis(ms);
            left.flip_to(true, now, duration, Direction::Left);
            right.flip_to(true, now, duration, Direction::Right);
            let a = left.panel_transform(face).map_rect(face).0;
            let b = right.panel_transform(face).map_rect(face).0;
            assert!((a.left + b.right - 660.).abs() < 0.002);
            assert!(a.left >= 0. && a.top >= 0. && a.right < 660. && a.bottom < 684.);
            assert_eq!(left.visible, ms >= 150);
            if ms == 150 {
                assert!(a.width() < 3.);
            }
        }
    }
}

#[test]
fn adjoining_pages_meet_during_every_frame_of_the_turn() {
    let mut pager = Pager::default();
    let face = Rect::from_xywh(256., 30., 448., 92.);
    for step in 0..=100 {
        pager.position = step as f32 / 100.;
        let outgoing = pager.transform(face, 0);
        let incoming = pager.transform(face, 1);
        for x in [face.left, face.center_x(), face.right] {
            let upper = outgoing.map_point((x, face.bottom));
            let lower = incoming.map_point((x, face.top));
            assert!((upper.y - lower.y).abs() < 0.001);
            assert!((upper.x - lower.x).abs() < 0.001);
        }
    }
}

#[test]
fn consecutive_flips_turn_left_and_change_faces_at_the_edge() {
    let mut flip = Flip::<u8>::default();
    let start = Instant::now();
    let duration = Duration::from_millis(440);
    let face = Rect::from_wh(360., 46.);
    for target in 1..=3 {
        let from = target - 1;
        for i in 0..=22 {
            let now = start + duration * from as u32 + Duration::from_millis(i * 20);
            assert_eq!(flip.flip_to(target, now, duration, Direction::Left), i < 22);
            assert_eq!(flip.visible, if i < 11 { from } else { target });
            let matrix = flip.transform(face);
            let projected = matrix.map_rect(face).0;
            match i {
                0 | 22 => assert!(matrix.is_identity()),
                20 => assert!(projected.width() < face.width() * 0.99),
                4 => {
                    assert!(projected.width() > face.width() && projected.height() > face.height());
                    assert!(matrix.map_point((180., 23.)).x < 180.);
                }
                11 => assert!(projected.width() < 3.),
                16 => assert!(matrix.map_point((180., 23.)).x > 180.),
                _ => {}
            }
        }
    }
}

#[test]
fn rapid_changes_reverse_from_the_current_angle() {
    let mut flip = Flip::default();
    let face = Rect::from_wh(170., 36.);
    let start = Instant::now();
    let duration = Duration::from_millis(400);
    for (ms, target, visible) in [(0, true, false), (120, true, false), (280, true, true)] {
        let now = start + Duration::from_millis(ms);
        assert!(flip.flip_to(target, now, duration, Direction::Left));
        assert_eq!(flip.visible, visible);
        if ms > 0 {
            let matrix = flip.transform(face);
            assert!(flip.flip_to(false, now, duration, Direction::Left));
            assert_eq!(matrix, flip.transform(face));
        }
    }
    assert!(!flip.flip_to(
        false,
        start + Duration::from_millis(560),
        duration,
        Direction::Left
    ));
    assert!(!flip.visible && flip.transform(face).is_identity());
    assert!(!flip.flip_to(true, start + duration * 2, Duration::ZERO, Direction::Left));
    assert!(flip.visible);
}
