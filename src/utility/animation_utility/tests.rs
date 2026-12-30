use super::*;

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
            assert_eq!(flip.flip_to(target, now, duration), i < 22);
            assert_eq!(flip.visible, if i < 11 { from } else { target });
            let matrix = flip.transform(face);
            let projected = matrix.map_rect(face).0;
            match i {
                0 | 22 => assert!(matrix.is_identity()),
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
        assert!(flip.flip_to(target, now, duration));
        assert_eq!(flip.visible, visible);
        if ms > 0 {
            let matrix = flip.transform(face);
            assert!(flip.flip_to(false, now, duration));
            assert_eq!(matrix, flip.transform(face));
        }
    }
    assert!(!flip.flip_to(false, start + Duration::from_millis(560), duration));
    assert!(!flip.visible && flip.transform(face).is_identity());
    assert!(!flip.flip_to(true, start + duration * 2, Duration::ZERO));
    assert!(flip.visible);
}
