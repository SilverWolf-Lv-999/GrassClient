use super::*;
use skia_safe::Contains;

fn expanded_face(width: f32, height: f32) -> Rect {
    let scale = pages::EXPANDED_SCALE;
    let (width, height) = (width * scale, height * scale);
    Rect::from_xywh((960. - width) * 0.5, 30., width, height)
}

#[test]
fn idle_capsule_draws_the_brand_and_schedules_the_local_clock() -> anyhow::Result<()> {
    use crate::modules::{Module, ModulesManager, events::ClientTick};
    let mut modules = ModulesManager::default();
    modules.toggle(Module::DynamicIsLand);
    let tick = modules.island.listeners().tick.unwrap();
    let wait = tick(
        &mut modules,
        &mut ClientTick {
            now: Instant::now(),
            redraw: &mut false,
        },
    );
    assert!((1..=60_000).contains(&wait));
    let island = &modules.island;
    assert!(island.dirty);
    let (hour, minute) = island.clock.text.split_once(':').unwrap();
    assert_eq!((hour.len(), minute.len()), (2, 2));
    assert!(hour.parse::<u8>()? < 24 && minute.parse::<u8>()? < 60);
    let fonts = crate::utility::drawing_utility::Fonts::load()?;
    for scale in [1., 1.25, 1.5, 2.] {
        let mut surface =
            skia_safe::surfaces::raster_n32_premul(((220. * scale) as i32, (80. * scale) as i32))
                .unwrap();
        let canvas = surface.canvas();
        canvas.clear(skia_safe::Color::from_argb(255, 39, 42, 54));
        canvas.scale((scale, scale));
        canvas.translate((0., -8.));
        let (face, _) = island.frame(220.);
        island.draw(
            &Drawing {
                canvas,
                fonts: &fonts,
            },
            face,
            &modules.lyrics,
            0xff66d6ac,
        );
        let pixels = canvas.peek_pixels().unwrap();
        let lit = |left: f32, right: f32| {
            ((left * scale) as i32..(right * scale) as i32).any(|x| {
                ((30. * scale) as i32..(50. * scale) as i32).any(|y| {
                    let c = pixels.get_color((x, y));
                    c.r().max(c.g()).max(c.b()) > 110
                })
            })
        };
        assert!(lit(36., 54.) && lit(59., 131.) && lit(145., 183.));
        assert!(!lit(34., 37.) && !lit(53., 57.));
        assert!(!lit(136., 143.));
    }
    Ok(())
}

#[test]
fn hover_reopens_the_track_after_leaving_another_page() {
    for index in [1, 2] {
        let mut island = DynamicIsLand::new();
        if index == 2 {
            island.sample_notifications(0);
        }
        let lyrics = Lyrics::new();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        island.pointer(true, false);
        island.tick(&lyrics, start);
        island.tick(&lyrics, at(210));
        let (face, matrix) = island.frame(960.);
        assert!(matrix.map_rect(face).0.width() < 3.);
        island.tick(&lyrics, at(420));
        assert_eq!(island.frame(960.).0, expanded_face(528., 220.));
        assert_eq!(island.panel.turn.visible, (0, false));
        island.scroll_horizontal(index as i32 * 120);
        island.tick(&lyrics, at(500));
        island.pointer(false, false);
        island.tick(&lyrics, at(650));
        island.pointer(true, false);
        island.tick(&lyrics, at(1000));
        assert_eq!(island.panel.turn.visible, (index, false));
        island.pointer(false, false);
        for ms in [1100, 2600, 3020] {
            island.tick(&lyrics, at(ms));
        }
        assert_eq!(island.flip.visible, Page::Idle);
        island.pointer(true, false);
        for ms in [3100, 3310, 3520] {
            island.tick(&lyrics, at(ms));
            assert_eq!(island.panel.turn.visible, (0, false));
        }
        assert_eq!(island.flip.visible, Page::Expanded);
        assert_eq!(island.frame(960.).0, expanded_face(528., 220.));
    }
}

#[test]
fn rapid_page_changes_switch_faces_only_at_the_edge() {
    let mut island = DynamicIsLand::new();
    let lyrics = Lyrics::new();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    island.pointer(true, false);
    island.tick(&lyrics, start);
    island.tick(&lyrics, at(420));
    island.scroll_horizontal(120);
    island.tick(&lyrics, at(500));
    island.tick(&lyrics, at(590));
    let partial = island.frame(960.);
    assert!(partial.1.map_point(partial.0.center()).x < 480.);
    island.scroll_horizontal(120);
    island.tick(&lyrics, at(590));
    assert_eq!(partial, island.frame(960.));
    for ms in 591..=800 {
        island.tick(&lyrics, at(ms));
        assert_eq!(island.panel.turn.visible.0, if ms < 650 { 0 } else { 2 });
        if ms == 650 {
            let (face, turn) = island.frame(960.);
            assert!(turn.map_rect(face).0.width() < 3.);
        }
    }
    island.scroll_horizontal(-240);
    island.tick(&lyrics, at(810));
    island.tick(&lyrics, at(900));
    let (face, turn) = island.frame(960.);
    assert!(turn.map_point(face.center()).x > 480.);
}

#[test]
fn shelf_highlight_fades_across_the_whole_island() -> anyhow::Result<()> {
    use crate::utility::drawing_utility::Fonts;
    let fonts = Fonts::load()?;
    let lyrics = Lyrics::new();
    let mut island = DynamicIsLand::new();
    let start = Instant::now();
    let mut surface = skia_safe::surfaces::raster_n32_premul((552, 164)).unwrap();
    let mut sample = |island: &mut DynamicIsLand, ms| {
        island.tick(&lyrics, start + Duration::from_millis(ms));
        let canvas = surface.canvas();
        canvas.clear(skia_safe::Color::TRANSPARENT);
        island.draw(
            &Drawing {
                canvas,
                fonts: &fonts,
            },
            Rect::from_wh(552., 164.),
            &lyrics,
            0xffffffff,
        );
        let pixels = canvas.peek_pixels().unwrap();
        let center = pixels.get_color((130, 82));
        for x in [18, 58, 60, 492, 494, 534] {
            assert_eq!(pixels.get_color((x, 82)), center);
        }
        assert_eq!(pixels.get_color((0, 0)).a(), 0);
        center.r()
    };
    island.file_drag(true, false, vec![]);
    island.tick(&lyrics, start);
    let dragging = sample(&mut island, 600);
    island.file_drag(true, true, vec![]);
    assert_eq!(sample(&mut island, 610), dragging);
    let entering = sample(&mut island, 690);
    let over = sample(&mut island, 1000);
    assert!(dragging < entering && entering < over);
    island.file_drag(false, false, vec![]);
    island.pointer(true, false);
    assert_eq!(sample(&mut island, 1010), over);
    let leaving = sample(&mut island, 1110);
    let hovered = sample(&mut island, 1500);
    assert!(over > leaving && leaving > hovered);
    island.pointer(false, false);
    assert_eq!(sample(&mut island, 1510), hovered);
    let resting = sample(&mut island, 2000);
    assert!(resting < hovered && resting < dragging);
    Ok(())
}

#[test]
fn file_shelf_opens_for_drag_and_keeps_references_across_pages() -> anyhow::Result<()> {
    let mut island = DynamicIsLand::new();
    let lyrics = Lyrics::new();
    let root = tempfile::tempdir()?;
    let paths: Vec<_> = (0..6)
        .map(|i| root.path().join(format!("文件夹{i}")))
        .collect();
    for path in &paths {
        std::fs::create_dir(path)?;
    }
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    island.file_drag(true, false, vec![]);
    island.tick(&lyrics, start);
    island.tick(&lyrics, at(500));
    island.tick(&lyrics, at(4000));
    assert_eq!(island.flip.visible, Page::Expanded);
    assert_eq!(island.pages.index, 1);
    assert_eq!(island.expandedUntil, None);
    island.file_drag(true, true, vec![]);
    island.file_drag(false, false, paths.clone());
    island.file_drag(false, false, paths.clone());
    island.pointer(true, false);
    island.tick(&lyrics, at(4100));
    let face = island.frame(960.).0;
    let scale = pages::EXPANDED_SCALE;
    let point = |x, y| (face.left + x * scale, face.top + y * scale).into();
    assert!(island.click_page(face, point(104., 82.), &lyrics));
    assert_eq!(island.take_drag_file().as_ref(), Some(&paths[0]));
    island.scroll(-120);
    island.tick(&lyrics, at(4200));
    island.tick(&lyrics, at(4700));
    assert_eq!(island.pages.index, 1);
    assert!(island.click_page(face, point(276., 82.), &lyrics));
    assert_eq!(island.take_drag_file().as_ref(), Some(&paths[5]));
    assert!(island.click_page(face, point(306., 55.), &lyrics));
    assert_eq!(island.take_drag_file(), None);
    assert_eq!(island.shelf.scroll.index, 0);
    assert!(paths[5].is_dir());
    island.pointer(false, false);
    island.tick(&lyrics, at(4800));
    island.tick(&lyrics, at(6299));
    assert_eq!(island.flip.visible, Page::Expanded);
    island.tick(&lyrics, at(6300));
    island.tick(&lyrics, at(6800));
    assert_eq!(island.flip.visible, Page::Idle);
    island.file_drag(true, false, vec![]);
    island.tick(&lyrics, at(7000));
    island.file_drag(false, false, vec![]);
    island.tick(&lyrics, at(7500));
    assert!(island.click_page(face, point(104., 82.), &lyrics));
    assert_eq!(island.take_drag_file().as_ref(), Some(&paths[0]));
    Ok(())
}

#[test]
fn music_page_controls_and_nested_queue_use_separate_navigation() {
    use crate::modules::{Module, ModulesManager, render::lyrics::Command};
    let mut modules = ModulesManager::default();
    modules.toggle(Module::DynamicIsLand);
    modules.lyrics.sample_text(false);
    modules.post_tick(&mut false);
    let lyrics = &mut modules.lyrics;
    let (tx, rx) = std::sync::mpsc::channel();
    lyrics.commands = Some(tx);
    lyrics.sample_queue(20);
    lyrics.track.as_mut().unwrap().id = 10;
    let island = &mut modules.island;
    let start = Instant::now() + Duration::from_secs(1);
    let at = |ms| start + Duration::from_millis(ms);
    island.pointer(true, false);
    island.double_click();
    island.tick(lyrics, start);
    island.tick(lyrics, at(420));
    let face = island.frame(960.).0;
    let scale = pages::EXPANDED_SCALE;
    assert!((face.width() - 528. * scale).abs() < 0.001);
    assert!((face.height() - 220. * scale).abs() < 0.001);
    assert_eq!(island.player.line.index, 0);
    let pt = |x, y| (face.left + x * scale, face.top + y * scale).into();
    for (x, cmd) in [
        (64., Command::Repeat),
        (164., Command::Previous),
        (264., Command::Toggle),
        (364., Command::Next),
    ] {
        assert!(island.click_page(face, pt(x, 166.), lyrics));
        assert_eq!(rx.try_recv(), Ok(cmd));
    }
    assert!(island.click_page(face, pt(264., 110.), lyrics));
    assert_eq!(rx.try_recv(), Ok(Command::Seek(2500)));
    assert!(island.click_page(face, pt(464., 166.), lyrics));
    assert_eq!(island.player.scroll.index, 5);
    assert!(island.tick(lyrics, at(450)));
    island.tick(lyrics, at(550));
    assert!((220.0 * scale..398.0 * scale).contains(&island.frame(960.).0.height()));
    assert_eq!(island.panel.turn.visible, (0, false));
    island.tick(lyrics, at(600));
    let (edge, transform) = island.frame(960.);
    assert_eq!(edge.height(), 398. * scale);
    assert!(transform.map_rect(edge).0.width() < 3.);
    assert_eq!(island.panel.turn.visible, (0, true));
    island.tick(lyrics, at(850));
    island.scroll(-120);
    assert_eq!(island.player.scroll.index, 6);
    assert_eq!(island.pages.index, 0);
    island.tick(lyrics, at(870));
    island.tick(lyrics, at(1250));
    lyrics.sample_queue(2);
    island.tick(lyrics, at(1300));
    assert_eq!(island.player.scroll.position, 0.);
    let queue = island.frame(960.).0;
    assert!((queue.height() - 576. * scale).abs() < 0.001);
    assert!(island.click_page(queue, pt(39., 43.), lyrics));
    island.tick(lyrics, at(1310));
    island.tick(lyrics, at(1710));
    assert_eq!(island.panel.turn.visible, (0, false));
    assert_eq!(island.frame(960.).0, face);
    island.scroll(-120);
    assert_eq!(island.pages.index, 1);
}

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
                assert!(front.width() >= 1.9);
                assert!(front.width() <= 420. * pages::EXPANDED_SCALE * 1.10);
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
                            assert!((a - b).abs() < 7.);
                        }
                    }
                    frames.push(edges);
                } else {
                    for (a, b) in edges.into_iter().zip(frames.pop().unwrap()) {
                        let tolerance = if ms == 190 { 0.35 } else { 0.002 };
                        assert!((a - b).abs() < tolerance, "{ms}: {a} {b}");
                    }
                }
            }
            if delay == 0 {
                assert!(
                    frames
                        .iter()
                        .any(|e| e[2] - e[0] > 420. * pages::EXPANDED_SCALE + 10.)
                );
                assert!(frames[95][2] - frames[95][0] < 3.);
            }
        }
        assert_eq!(island.frame(960.), initial);
    }
}

#[test]
fn third_page_expands_the_whole_list_and_scrolls_without_changing_the_preview() -> anyhow::Result<()>
{
    let fonts = crate::utility::drawing_utility::Fonts::load()?;
    let mut island = DynamicIsLand::new();
    let lyrics = Lyrics::new();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    let mut surface = skia_safe::surfaces::raster_n32_premul((480, 640)).unwrap();
    let mut render = |island: &DynamicIsLand| {
        let canvas = surface.canvas();
        canvas.clear(skia_safe::Color::TRANSPARENT);
        island.draw(
            &Drawing {
                canvas,
                fonts: &fonts,
            },
            island.frame(480.).0,
            &lyrics,
            0xff66d6ac,
        );
        let pixels = canvas.peek_pixels().unwrap();
        (72..556)
            .map(|y| pixels.get_color((155, y)))
            .collect::<Vec<_>>()
    };
    island.sample_notifications(4);
    island.pointer(true, false);
    island.tick(&lyrics, start);
    island.tick(&lyrics, at(400));
    island.scroll(-120);
    island.tick(&lyrics, at(410));
    island.tick(&lyrics, at(810));
    render(&island);
    let folded = island.frame(960.).0;
    assert_eq!(island.pages.index, 2);
    assert_eq!(island.inbox.pager.index, 1);
    assert!(island.click_page(folded, folded.center(), &lyrics));
    island.tick(&lyrics, at(820));
    island.tick(&lyrics, at(920));
    let intermediate = island.frame(960.).0;
    island.tick(&lyrics, at(1240));
    render(&island);
    let open = island.frame(960.).0;
    assert!(folded.height() < intermediate.height() && intermediate.height() < open.height());
    assert_eq!(open.width(), folded.width());
    assert_eq!(island.inbox.returnIndex, None);
    assert_eq!(island.depth(), 0);
    assert!(open.height() > 4. * 82.);
    assert!(island.stage(open).contains(open));
    island.scroll(-120);
    assert_eq!(island.inbox.listScroll.index, 0);
    island.sample_notifications(5);
    island.tick(&lyrics, at(1250));
    render(&island);
    island.tick(&lyrics, at(1660));
    let full = island.frame(960.).0;
    assert!(full.height() > open.height());
    assert_eq!(island.inbox.listScroll.index, 0);
    island.scroll(-120);
    island.tick(&lyrics, at(1670));
    island.tick(&lyrics, at(1740));
    assert!(island.inbox.listScroll.position > 0. && island.inbox.listScroll.position < 1.);
    island.tick(&lyrics, at(2050));
    render(&island);
    assert_eq!(island.inbox.pager.index, 1);
    assert_eq!(island.inbox.listScroll.index, 1);
    assert_eq!(island.frame(960.).0, full);
    island.scroll(120);
    assert_eq!(island.inbox.listScroll.index, 0);
    island.tick(&lyrics, at(2060));
    island.tick(&lyrics, at(2400));
    assert_eq!(island.inbox.pager.index, 1);
    assert_eq!(island.inbox.listScroll.index, 0);
    island.scroll(-12000);
    island.tick(&lyrics, at(2450));
    island.tick(&lyrics, at(3000));
    assert!(island.inbox.listScroll.position > 2.);
    let bottom = render(&island);
    island.sample_notifications(1);
    island.tick(&lyrics, at(3001));
    assert_eq!(render(&island), bottom);
    let face = island.frame(960.).0;
    let scale = pages::EXPANDED_SCALE;
    assert!(island.click_page(
        face,
        (face.right - 76. * scale, face.bottom - 16. * scale).into(),
        &lyrics
    ));
    island.tick(&lyrics, at(3010));
    island.tick(&lyrics, at(3500));
    assert_eq!(island.frame(960.).0, folded);
    assert!(island.click_page(
        folded,
        (folded.left + 36., folded.center_y()).into(),
        &lyrics
    ));
    island.tick(&lyrics, at(3550));
    island.tick(&lyrics, at(4000));
    assert_eq!(island.pages.index, 1);
    assert_eq!(island.depth(), 0);
    assert!(island.scroll_horizontal(120));
    island.tick(&lyrics, at(4050));
    island.tick(&lyrics, at(4550));
    assert_eq!(island.pages.index, 2);
    assert_eq!(island.inbox.pager.index, 1);
    assert_eq!(island.depth(), 2);
    assert!(island.click_page(folded, folded.center(), &lyrics));
    island.tick(&lyrics, at(4560));
    island.tick(&lyrics, at(5000));
    let face = island.frame(960.).0;
    assert!(island.click_page(
        face,
        (face.center_x(), face.top + 75. * scale).into(),
        &lyrics
    ));
    assert_eq!(island.inbox.pager.index, 0);
    assert_eq!(island.inbox.list.index, 0);
    Ok(())
}

#[test]
fn file_drag_takes_priority_over_incoming_notifications() {
    let mut island = DynamicIsLand::new();
    let lyrics = Lyrics::new();
    let start = Instant::now();
    island.sample_notifications(1);
    island.tick(&lyrics, start);
    island.tick(&lyrics, start + Duration::from_millis(420));
    island.file_drag(true, false, vec![]);
    island.sample_notifications(1);
    for ms in [500, 950, 2700] {
        island.tick(&lyrics, start + Duration::from_millis(ms));
        assert_eq!(island.pages.index, 1);
    }
    island.file_drag(false, false, vec![]);
    island.pointer(true, false);
    assert!(island.scroll_horizontal(120));
    island.tick(&lyrics, start + Duration::from_millis(2800));
    island.tick(&lyrics, start + Duration::from_millis(3300));
    assert_eq!(island.depth(), 1);
}

#[test]
fn expanded_page_closes_only_after_a_continuous_absence() {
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
        island.tick(&modules.lyrics, start);
        island.tick(&modules.lyrics, at(3000));
        assert_eq!(island.flip.visible, Page::Expanded);
        island.pointer(false, false);
        island.tick(&modules.lyrics, at(3100));
        assert!(!island.tick(&modules.lyrics, at(4599)));
        island.pointer(true, false);
        island.tick(&modules.lyrics, at(4599));
        assert!(!island.tick(&modules.lyrics, at(6000)));
        island.pointer(false, false);
        island.tick(&modules.lyrics, at(6100));
        assert!(!island.tick(&modules.lyrics, at(7599)));
        assert_eq!(island.flip.visible, Page::Expanded);
        assert!(island.tick(&modules.lyrics, at(7600)));
        assert!(!island.tick(&modules.lyrics, at(8020)));
        assert_eq!(island.frame(960.), initial);
    }
}

#[test]
fn incoming_notification_outlasts_the_expanded_page_deadline() {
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
    assert_eq!(island.flip.visible, Page::Expanded);
    assert_eq!(island.pages.index, 2);
    assert!(island.tick(&lyrics, at(3000)));
    assert!(!island.tick(&lyrics, at(3380)));
    assert_eq!(island.flip.visible, Page::Idle);
}

#[test]
fn double_click_leaves_the_preview_without_reopening_a_separate_inbox() {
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
    assert_eq!(island.flip.visible, Page::Expanded);
    assert!(island.tick(&lyrics, at(2800)));
    assert_eq!(island.pages.index, 0);
    assert!(!island.tick(&lyrics, at(3220)));
    assert_eq!(island.inbox.pager.position, 1.);
    assert!(!island.tick(&lyrics, at(4100)));
    assert_eq!(island.flip.visible, Page::Idle);
}

#[test]
fn arrow_clicks_follow_the_opening_panel_and_stop_at_both_ends() {
    let mut island = DynamicIsLand::new();
    let lyrics = Lyrics::new();
    let start = Instant::now();
    island.pointer(true, false);
    island.double_click();
    island.tick(&lyrics, start);
    island.tick(&lyrics, start + Duration::from_millis(270));
    let (face, _) = island.frame(960.);
    assert!(!island.click_page(face, (face.center_x(), face.top + 64.).into(), &lyrics));
    for (x, index) in [
        (20., 0),
        (512., 1),
        (512., 2),
        (512., 2),
        (20., 1),
        (20., 0),
    ] {
        assert!(
            island.click_page(
                face,
                (
                    if x < 264. {
                        face.left + 24.
                    } else {
                        face.right - 24.
                    },
                    face.center_y()
                )
                    .into(),
                &lyrics
            )
        );
        assert_eq!(island.pages.index, index);
    }
}

#[test]
fn subpages_scroll_both_ways_with_elastic_panel_sizes() {
    let mut island = DynamicIsLand::new();
    let lyrics = Lyrics::new();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    assert!(!island.scroll_horizontal(120));
    island.pointer(true, false);
    island.double_click();
    island.tick(&lyrics, start);
    island.tick(&lyrics, at(420));
    let frame = island.frame(960.);
    island.scroll(120);
    island.scroll(-60);
    assert!(!island.tick(&lyrics, at(430)));
    island.scroll(-60);
    assert!(island.tick(&lyrics, at(440)));
    assert_eq!(island.frame(960.), frame);
    island.tick(&lyrics, at(540));
    let scale = pages::EXPANDED_SCALE;
    let midway = island.frame(960.).0;
    assert!((528.0 * scale..552.0 * scale).contains(&midway.width()));
    assert!((164.0 * scale..220.0 * scale).contains(&midway.height()));
    let progress = island.pages.visual_position();
    assert!((midway.width() - (528. + 24. * progress) * scale).abs() < 0.001);
    assert!((midway.height() - (220. - 56. * progress) * scale).abs() < 0.001);
    assert_eq!(midway.center_x(), 480.);
    assert_eq!(midway.top, 30.);
    island.tick(&lyrics, at(640));
    assert!(island.pages.visual_position() > 1.);
    let peak = island.frame(960.).0;
    assert!(peak.width() > 552. * scale && peak.height() < 164. * scale);
    assert!(island.stage(peak).contains(peak));
    island.dirty = false;
    assert!(!island.tick(&lyrics, at(760)));
    assert!(island.dirty);
    assert_eq!(island.pages.visual_position(), 1.);
    let second = island.frame(960.);
    assert_eq!(second.0, expanded_face(552., 164.));
    island.scroll_horizontal(240);
    assert_eq!(island.pages.index, 2);
    island.tick(&lyrics, at(800));
    island.tick(&lyrics, at(900));
    let position = island.pages.visual_position();
    assert!((1.0..2.0).contains(&position));
    let shrinking = island.frame(960.);
    assert!(shrinking.0.width() < second.0.width());
    island.scroll_horizontal(-120);
    island.tick(&lyrics, at(900));
    assert_eq!(island.pages.visual_position(), position);
    assert_eq!(island.frame(960.), shrinking);
    assert!(!island.tick(&lyrics, at(1300)));
    assert_eq!(island.pages.visual_position(), 1.);
    assert_eq!(island.frame(960.), second);
    assert!(island.click_page(
        second.0,
        (second.0.right - 36. * scale, second.0.center_y()).into(),
        &lyrics
    ));
    island.tick(&lyrics, at(1320));
    island.tick(&lyrics, at(1520));
    let trough = island.frame(960.).0;
    assert!(trough.width() < 420. * scale && trough.height() < 108. * scale);
    assert!(!island.tick(&lyrics, at(1750)));
    assert_eq!(island.frame(960.).0, expanded_face(420., 108.));
    island.scroll(360);
    island.tick(&lyrics, at(1800));
    assert!(!island.tick(&lyrics, at(2300)));
    assert_eq!(island.pages.visual_position(), 0.);
    assert_eq!(island.frame(960.), frame);
}

#[test]
fn expanded_page_keeps_selection_across_hover_and_temporary_notifications() {
    let mut island = DynamicIsLand::new();
    let lyrics = Lyrics::new();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    island.sample_notifications(3);
    island.hovered = true;
    island.tick(&lyrics, start);
    island.tick(&lyrics, at(400));
    assert_eq!(island.flip.visible, Page::Expanded);
    assert_eq!(island.pages.index, 2);
    island.double_click();
    island.tick(&lyrics, at(450));
    assert!(!island.tick(&lyrics, at(900)));
    assert_eq!(island.flip.visible, Page::Expanded);
    assert_eq!(island.depth(), 0);
    let first = island.frame(960.);
    island.scroll(-120);
    island.tick(&lyrics, at(900));
    assert_eq!(island.pages.index, 1);
    assert_eq!(island.inbox.pager.index, 0);
    island.hovered = false;
    island.tick(&lyrics, at(1000));
    island.pointer(true, false);
    island.tick(&lyrics, at(2499));
    assert!(!island.tick(&lyrics, at(2500)));
    let expanded = island.frame(960.);
    assert_ne!(expanded, first);
    island.sample_notifications(1);
    for ms in [2600, 3000] {
        island.tick(&lyrics, at(ms));
    }
    assert_eq!(island.flip.visible, Page::Expanded);
    assert_eq!(island.pages.index, 2);
    assert!(island.scroll_horizontal(120));
    island.scroll(-120);
    assert_eq!(island.pages.index, 2);
    island.pointer(false, false);
    island.tick(&lyrics, at(3100));
    island.tick(&lyrics, at(4400));
    island.pointer(true, false);
    island.tick(&lyrics, at(4500));
    island.tick(&lyrics, at(5000));
    assert_eq!(island.frame(960.), expanded);
    assert_eq!(island.pages.visual_position(), 1.);
    island.pointer(false, false);
    island.double_click();
    island.tick(&lyrics, at(5100));
    assert!(!island.tick(&lyrics, at(5550)));
    assert_eq!(island.flip.visible, Page::Idle);
}

#[test]
fn expanded_page_reverses_in_place_and_returns_to_current_music() {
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
    assert!(transform.map_rect(face).0.width() > island.page_size(Page::Expanded).0);
    assert!(!island.tick(&modules.lyrics, at(820)));
    assert_eq!(island.flip.visible, Page::Expanded);
    modules.lyrics.sample_text(true);
    modules.post_tick(&mut false);
    assert_eq!(modules.island.flip.visible, Page::Expanded);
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
        assert_eq!(
            (face.width(), face.height()),
            modules.island.page_size(expected)
        );
        assert!(transform.is_identity());
    }
}

#[test]
fn hover_during_collapse_reverses_smoothly_to_the_player() {
    let mut island = DynamicIsLand::new();
    let lyrics = Lyrics::new();
    let start = Instant::now();
    island.sample_notifications(3);
    for ms in [0, 400, 2000, 2120, 2240] {
        island.tick(&lyrics, start + Duration::from_millis(ms));
    }
    let previous = island.frame(960.);
    island.pointer(true, false);
    assert!(island.tick(&lyrics, start + Duration::from_millis(2240)));
    assert_eq!(island.frame(960.), previous);
    island.tick(&lyrics, start + Duration::from_millis(2280));
    assert!(island.frame(960.).0.width() > previous.0.width());
    assert!(!island.tick(&lyrics, start + Duration::from_millis(2750)));
    assert_eq!(island.flip.visible, Page::Expanded);
    assert_eq!(island.pages.index, 0);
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
    assert_eq!(island.inbox.pager.index, 1);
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
    assert_eq!(island.flip.visible, Page::Expanded);
    assert_eq!(island.pages.index, 2);
    assert_eq!(island.inbox.pager.position, 2.);
    island.sample_notifications(1);
    assert!(!island.tick(&modules.lyrics, at(1550)));
    assert_eq!(island.inbox.pager.position, 1.);
    assert!(island.tick(&modules.lyrics, at(2600)));
    island.tick(&modules.lyrics, at(3000));
    assert_eq!(island.flip.visible, Page::Music);
}

#[test]
fn burst_keeps_the_first_card_and_deadline_then_hover_opens_music() {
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
    assert_eq!(island.flip.visible, Page::Expanded);
    assert_eq!(island.pages.index, 2);
    island.sample_notifications(2);
    assert!(!island.tick(&lyrics, at(850)));
    assert_eq!(island.depth(), 2);
    assert_eq!(island.inbox.pager.position, 0.);
    assert!(!island.tick(&lyrics, at(1999)));
    assert!(island.tick(&lyrics, at(2000)));
    island.tick(&lyrics, at(2400));
    assert_eq!(island.flip.visible, Page::Idle);
    island.pointer(true, false);
    island.tick(&lyrics, at(2600));
    island.tick(&lyrics, at(3050));
    assert_eq!(island.flip.visible, Page::Expanded);
    assert_eq!(island.pages.index, 0);
    assert_eq!(island.inbox.returnIndex, None);
    island.noti.set(false);
    assert!(!island.tick(&lyrics, at(6000)));
    assert!(!island.listening() && island.inbox.source.is_none());
    assert_eq!(island.flip.visible, Page::Expanded);
    island.pointer(false, false);
    island.tick(&lyrics, at(6100));
    assert!(!island.tick(&lyrics, at(7599)));
    assert!(island.tick(&lyrics, at(7600)));
    island.tick(&lyrics, at(8050));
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
