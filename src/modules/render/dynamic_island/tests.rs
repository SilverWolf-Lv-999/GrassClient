use super::*;

#[test]
fn notice_shell_and_stack_grow_and_retract_continuously_from_both_pages() {
    use crate::modules::{Module, ModulesManager};
    for playing in [false, true] {
        let mut modules = ModulesManager::default();
        modules.toggle(Module::DynamicIsLand);
        modules.lyrics.sample_text(playing);
        modules.post_tick(&mut false);
        let island = &mut modules.island;
        let start = Instant::now() + Duration::from_secs(1);
        island.tick(&modules.lyrics, start);
        let initial = island.frame(960.);
        island.sample_notifications(3);
        let mut frames: Vec<[f32; 5]> = vec![];
        for delay in [0, 2000] {
            for ms in (0..=380).step_by(2) {
                island.tick(&modules.lyrics, start + Duration::from_millis(delay + ms));
                let (face, matrix) = island.frame(960.);
                let front = matrix.map_rect(face).0;
                let back = matrix.map_rect(island.layer(face, island.depth()).0).0;
                assert!(front.width() >= initial.0.width() * 0.965);
                assert!(front.width() <= Page::Notice.size().0 * 1.05);
                let edges = [
                    front.left,
                    front.top,
                    front.right,
                    front.bottom,
                    back.bottom,
                ];
                if delay == 0 {
                    if let Some(previous) = frames.last() {
                        for (a, b) in edges.into_iter().zip(*previous) {
                            assert!((a - b).abs() < 1.5);
                        }
                    }
                    frames.push(edges);
                } else {
                    for (a, b) in edges.into_iter().zip(frames.pop().unwrap()) {
                        assert!((a - b).abs() < 0.002);
                    }
                }
            }
            if delay == 0 {
                assert!(
                    frames
                        .iter()
                        .any(|e| e[2] - e[0] > Page::Notice.size().0 + 10.)
                );
                assert!(frames.iter().any(|e| e[2] - e[0] < initial.0.width()));
            }
        }
        assert_eq!(island.frame(960.), initial);
    }
}

#[test]
fn blank_page_closes_only_after_a_continuous_absence() {
    use crate::modules::{Module, ModulesManager};
    for playing in [false, true] {
        let mut modules = ModulesManager::default();
        modules.toggle(Module::DynamicIsLand);
        modules.lyrics.sample_text(playing);
        modules.post_tick(&mut false);
        let island = &mut modules.island;
        let start = Instant::now() + Duration::from_secs(1);
        let at = |ms| start + Duration::from_millis(ms);
        island.tick(&modules.lyrics, start);
        let initial = island.frame(960.);
        island.pointer(true, false);
        island.double_click();
        island.tick(&modules.lyrics, start);
        island.tick(&modules.lyrics, at(3000));
        assert_eq!(island.flip.visible, Page::Blank);
        island.pointer(false, false);
        island.tick(&modules.lyrics, at(3100));
        assert!(!island.tick(&modules.lyrics, at(4599)));
        island.pointer(true, false);
        island.tick(&modules.lyrics, at(4599));
        assert!(!island.tick(&modules.lyrics, at(6000)));
        island.pointer(false, false);
        island.tick(&modules.lyrics, at(6100));
        assert!(!island.tick(&modules.lyrics, at(7599)));
        assert_eq!(island.flip.visible, Page::Blank);
        assert!(island.tick(&modules.lyrics, at(7600)));
        assert!(!island.tick(&modules.lyrics, at(8020)));
        assert_eq!(island.frame(960.), initial);
    }
}

#[test]
fn incoming_notification_outlasts_the_blank_page_deadline() {
    let mut island = DynamicIsLand::new();
    let lyrics = Lyrics::new();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    island.pointer(true, false);
    island.double_click();
    island.tick(&lyrics, start);
    island.tick(&lyrics, at(420));
    island.pointer(false, false);
    island.tick(&lyrics, at(500));
    island.sample_notifications(1);
    for ms in [1000, 1400, 2000, 2999] {
        island.tick(&lyrics, at(ms));
    }
    assert_eq!(island.flip.visible, Page::Notice);
    assert!(island.tick(&lyrics, at(3000)));
    assert!(!island.tick(&lyrics, at(3380)));
    assert_eq!(island.flip.visible, Page::Idle);
}

#[test]
fn blank_page_returns_to_the_selected_notice_before_the_inbox_closes() {
    let mut island = DynamicIsLand::new();
    let lyrics = Lyrics::new();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    island.sample_notifications(3);
    island.pointer(true, false);
    island.tick(&lyrics, start);
    island.scroll(-120);
    island.tick(&lyrics, at(400));
    island.tick(&lyrics, at(750));
    island.double_click();
    island.tick(&lyrics, at(800));
    island.tick(&lyrics, at(1200));
    island.pointer(false, false);
    island.tick(&lyrics, at(1300));
    assert!(!island.tick(&lyrics, at(2799)));
    assert_eq!(island.flip.visible, Page::Blank);
    assert!(island.tick(&lyrics, at(2800)));
    assert!(!island.tick(&lyrics, at(3200)));
    assert_eq!(island.flip.visible, Page::Notice);
    assert_eq!(island.inbox.pager.position, 1.);
    assert!(!island.tick(&lyrics, at(4099)));
    assert!(island.tick(&lyrics, at(4100)));
    island.tick(&lyrics, at(4500));
    assert_eq!(island.flip.visible, Page::Idle);
}

#[test]
fn blank_page_stays_empty_across_hover_and_temporary_notifications() {
    let mut island = DynamicIsLand::new();
    let lyrics = Lyrics::new();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    island.sample_notifications(3);
    island.hovered = true;
    island.tick(&lyrics, start);
    island.tick(&lyrics, at(400));
    assert_eq!(island.flip.visible, Page::Notice);
    island.double_click();
    island.tick(&lyrics, at(450));
    assert!(!island.tick(&lyrics, at(850)));
    assert_eq!(island.flip.visible, Page::Blank);
    assert_eq!(island.depth(), 0);
    let blank = island.frame(960.);
    island.scroll(-120);
    island.tick(&lyrics, at(900));
    assert_eq!(island.inbox.index, 0);
    island.hovered = false;
    island.tick(&lyrics, at(1000));
    island.pointer(true, false);
    island.tick(&lyrics, at(2499));
    assert!(!island.tick(&lyrics, at(2500)));
    assert_eq!(island.frame(960.), blank);
    island.sample_notifications(1);
    for ms in [2600, 3000] {
        island.tick(&lyrics, at(ms));
    }
    assert_eq!(island.flip.visible, Page::Notice);
    island.pointer(false, false);
    island.tick(&lyrics, at(3100));
    island.tick(&lyrics, at(4400));
    island.pointer(true, false);
    island.tick(&lyrics, at(4500));
    island.tick(&lyrics, at(5000));
    assert_eq!(island.frame(960.), blank);
    island.pointer(false, false);
    island.double_click();
    island.tick(&lyrics, at(5100));
    assert!(!island.tick(&lyrics, at(5550)));
    assert_eq!(island.flip.visible, Page::Idle);
}

#[test]
fn blank_page_reverses_in_place_and_returns_to_current_music() {
    use crate::modules::{Module, ModulesManager};
    let mut modules = ModulesManager::default();
    modules.toggle(Module::DynamicIsLand);
    let start = Instant::now() + Duration::from_secs(1);
    let at = |ms| start + Duration::from_millis(ms);
    let island = &mut modules.island;
    island.double_click();
    island.tick(&modules.lyrics, start);
    island.tick(&modules.lyrics, at(180));
    let partial = island.frame(960.);
    island.double_click();
    island.tick(&modules.lyrics, at(180));
    assert_eq!(island.frame(960.), partial);
    island.tick(&modules.lyrics, at(380));
    assert_eq!(island.flip.visible, Page::Idle);
    island.double_click();
    for ms in [400, 780] {
        island.tick(&modules.lyrics, at(ms));
    }
    let (face, transform) = island.frame(960.);
    assert!(transform.map_rect(face).0.width() > Page::Blank.size().0);
    assert!(!island.tick(&modules.lyrics, at(820)));
    assert_eq!(island.flip.visible, Page::Blank);
    modules.lyrics.sample_text(true);
    modules.post_tick(&mut false);
    assert_eq!(modules.island.flip.visible, Page::Blank);
    modules.island.double_click();
    for ms in [900, 1320] {
        modules.island.tick(&modules.lyrics, at(ms));
    }
    assert_eq!(modules.island.flip.visible, Page::Music);
}

#[test]
fn playback_changes_behind_the_notice_choose_the_correct_return_page() {
    use crate::modules::{Module, ModulesManager};
    for playing in [false, true] {
        let mut modules = ModulesManager::default();
        modules.toggle(Module::DynamicIsLand);
        modules.lyrics.sample_text(playing);
        modules.post_tick(&mut false);
        let start = Instant::now() + Duration::from_secs(1);
        let at = |ms| start + Duration::from_millis(ms);
        modules.island.tick(&modules.lyrics, start);
        modules.island.hovered = true;
        modules.island.sample_notifications(3);
        modules.island.tick(&modules.lyrics, start);
        modules.island.tick(&modules.lyrics, at(380));
        let expanded = modules.island.frame(960.);
        modules.lyrics.sample_text(!playing);
        modules.post_tick(&mut false);
        assert_eq!(modules.island.frame(960.), expanded);
        modules.island.hovered = false;
        for ms in [500, 1800, 1990, 2180] {
            modules.island.tick(&modules.lyrics, at(ms));
        }
        let expected = if playing { Page::Idle } else { Page::Music };
        assert_eq!(modules.island.flip.visible, expected);
        let (face, transform) = modules.island.frame(960.);
        assert_eq!((face.width(), face.height()), expected.size());
        assert!(transform.is_identity());
    }
}

#[test]
fn hover_during_collapse_reverses_without_changing_either_face() {
    let mut island = DynamicIsLand::new();
    let lyrics = Lyrics::new();
    let start = Instant::now();
    island.sample_notifications(3);
    for ms in [0, 400, 2000, 2120, 2240] {
        island.tick(&lyrics, start + Duration::from_millis(ms));
    }
    let previous = island.frame(960.);
    island.hovered = true;
    assert!(island.tick(&lyrics, start + Duration::from_millis(2240)));
    assert_eq!(island.frame(960.), previous);
    island.tick(&lyrics, start + Duration::from_millis(2280));
    assert!(island.frame(960.).0.width() > previous.0.width());
    assert!(!island.tick(&lyrics, start + Duration::from_millis(2480)));
    assert_eq!(island.flip.visible, Page::Notice);
}

#[test]
fn rapid_wheel_input_preserves_motion_and_reverses_without_replaying_the_queue() {
    let mut island = DynamicIsLand::new();
    let lyrics = Lyrics::new();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    island.sample_notifications(10);
    island.hovered = true;
    island.tick(&lyrics, start);
    island.tick(&lyrics, at(400));
    let frame = island.frame(960.);
    let mut previous = 0.;
    for ms in (500..=736).step_by(4) {
        if matches!(ms, 500 | 552 | 608 | 652 | 700) {
            island.scroll(-120);
        }
        assert!(island.tick(&lyrics, at(ms)));
        assert_eq!(island.frame(960.), frame);
        let position = island.inbox.pager.position;
        assert!((0.0..=0.033).contains(&(position - previous)));
        previous = position;
    }
    assert!((1.0..2.0).contains(&previous));
    island.scroll(120);
    island.tick(&lyrics, at(736));
    assert_eq!(island.inbox.pager.position, previous);
    assert_eq!(island.inbox.index, 1);
    island.tick(&lyrics, at(776));
    assert!(island.inbox.pager.position >= previous);
    island.tick(&lyrics, at(900));
    assert!(island.inbox.pager.position < previous);
    assert!(!island.tick(&lyrics, at(1150)));
    assert_eq!(island.inbox.pager.position, 1.);
}

#[test]
fn notifications_return_to_current_playback_and_keep_the_selected_card_on_overflow() {
    use crate::modules::{Module, ModulesManager};
    let mut modules = ModulesManager::default();
    modules.toggle(Module::DynamicIsLand);
    modules.lyrics.sample_text(true);
    modules.post_tick(&mut false);
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    let island = &mut modules.island;
    island.tick(&modules.lyrics, at(500));
    assert_eq!(island.flip.visible, Page::Music);
    island.sample_notifications(32);
    island.tick(&modules.lyrics, at(600));
    island.tick(&modules.lyrics, at(1000));
    island.scroll(-240);
    island.tick(&modules.lyrics, at(1100));
    island.tick(&modules.lyrics, at(1500));
    assert_eq!(island.flip.visible, Page::Notice);
    assert_eq!(island.inbox.pager.position, 2.);
    island.sample_notifications(1);
    assert!(!island.tick(&modules.lyrics, at(1550)));
    assert_eq!(island.inbox.pager.position, 1.);
    assert!(island.tick(&modules.lyrics, at(2600)));
    island.tick(&modules.lyrics, at(3000));
    assert_eq!(island.flip.visible, Page::Music);
}

#[test]
fn burst_keeps_the_first_card_and_deadline_then_hover_reopens() {
    let mut island = DynamicIsLand::new();
    let lyrics = Lyrics::new();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    island.sample_notifications(1);
    assert!(island.tick(&lyrics, start));
    island.tick(&lyrics, at(130));
    let (face, matrix) = island.frame(960.);
    assert!(matrix.map_point((480., face.center_y())).x > 480.);
    assert!(!island.tick(&lyrics, at(380)));
    assert_eq!(island.flip.visible, Page::Notice);
    island.sample_notifications(2);
    assert!(!island.tick(&lyrics, at(850)));
    assert_eq!(island.depth(), 2);
    assert_eq!(island.inbox.pager.position, 0.);
    assert!(!island.tick(&lyrics, at(1999)));
    assert!(island.tick(&lyrics, at(2000)));
    island.tick(&lyrics, at(2400));
    assert_eq!(island.flip.visible, Page::Idle);
    island.hovered = true;
    island.tick(&lyrics, at(2600));
    island.tick(&lyrics, at(3000));
    assert_eq!(island.flip.visible, Page::Notice);
    assert!(!island.tick(&lyrics, at(6000)));
    island.hovered = false;
    island.tick(&lyrics, at(6100));
    assert!(!island.tick(&lyrics, at(7399)));
    assert!(island.tick(&lyrics, at(7400)));
    island.hovered = true;
    island.tick(&lyrics, at(7500));
    island.tick(&lyrics, at(8000));
    assert_eq!(island.flip.visible, Page::Notice);
    island.noti.set(false);
    island.tick(&lyrics, at(8100));
    assert!(!island.listening() && island.inbox.source.is_none());
    assert_eq!(island.flip.visible, Page::Idle);
}

#[test]
fn wheel_accumulates_partial_steps_and_turns_both_ways() {
    let mut island = DynamicIsLand::new();
    let lyrics = Lyrics::new();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    island.sample_notifications(2);
    island.hovered = true;
    island.tick(&lyrics, start);
    island.tick(&lyrics, at(400));
    island.scroll(-60);
    assert!(!island.tick(&lyrics, at(440)));
    island.scroll(-60);
    for (ms, delta, target) in [(500, -120, 1), (1000, 120, 0)] {
        assert!(island.tick(&lyrics, at(ms)));
        island.tick(&lyrics, at(ms + 100));
        let (face, matrix) = island.frame(960.);
        assert!(matrix.is_identity());
        let center = island
            .inbox
            .pager
            .transform(face, 1 - target)
            .map_point((480., face.center_y()));
        assert_eq!(center.y < face.center_y(), delta < 0);
        assert!(!island.tick(&lyrics, at(ms + 300)));
        assert_eq!(island.inbox.pager.position, target as f32);
        island.scroll(delta);
        assert!(!island.tick(&lyrics, at(ms + 320)));
        island.scroll(-delta);
    }
}
