use super::*;
use std::{sync::mpsc, time::Duration};

#[test]
fn requests_survive_expansion_and_keep_drafts_on_failure() {
    let mut bubbles = Bubbles::default();
    let (tx, events) = mpsc::channel();
    bubbles.source = Some((events, mpsc::channel().0));
    let (reply, answers) = mpsc::channel();
    let fonts = Fonts::load().unwrap();
    let face = Rect::from_xywh(300., 30., 360., 46.);
    let now = Instant::now();
    let tick = |b: &mut Bubbles, compact, ms| {
        let mut dirty = false;
        b.advance(compact, now + Duration::from_millis(ms), &mut dirty);
        b.layout(face, &fonts)
    };
    let request = |id| {
        Event::Show(Request {
            id,
            app: "Codex".into(),
            icon: None,
            reply: reply.clone(),
            form: Form {
                question: "自定义问题".into(),
                choices: vec![],
                placeholder: Some("输入".into()),
                submit: "确认".into(),
            },
        })
    };
    tx.send(request(4)).unwrap();
    assert!(tick(&mut bubbles, false, 0).iter().all(Rect::is_empty));
    tick(&mut bubbles, true, 100);
    let ball = tick(&mut bubbles, true, 700)[0];
    assert_eq!(ball.width(), 46.);
    assert_eq!(face.left - bubbles.width(face) / 2. + ball.right, 960.);
    assert!(bubbles.hit(ball.center(), true));
    tick(&mut bubbles, true, 800);
    let panel = tick(&mut bubbles, true, 1400)[3];
    let input = Point::new(panel.left + 50., panel.bottom - 35.);
    let submit = Point::new(panel.right - 50., panel.bottom - 35.);
    assert!(bubbles.hit(input, true));
    *bubbles.input().unwrap().1 = "草稿".into();
    bubbles.hit(submit, true);
    assert_eq!(
        answers.try_recv().unwrap(),
        (4, Answer::Text("草稿".into()))
    );
    tx.send(Event::Failed(4)).unwrap();
    tick(&mut bubbles, true, 1500);
    assert!(bubbles.items[0].failed && !bubbles.items[0].sending);
    bubbles.hit(input, true);
    assert_eq!(bubbles.input().unwrap().1, "草稿");
    bubbles.enter("  ".into());
    assert!(answers.try_recv().is_err() && bubbles.editing);
    bubbles.enter("回车发送".into());
    bubbles.enter("重复发送".into());
    assert_eq!(
        answers.try_recv().unwrap(),
        (4, Answer::Text("回车发送".into()))
    );
    assert!(answers.try_recv().is_err() && !bubbles.editing);
    tx.send(Event::Remove(4)).unwrap();
    tick(&mut bubbles, true, 1600);
    assert!(!bubbles.editing);
    assert!(tick(&mut bubbles, true, 2200).iter().all(Rect::is_empty));
    assert!(bubbles.items.is_empty());
    assert!(!bubbles.hit(submit, true));
}

#[test]
fn long_questions_scroll_to_the_last_choice() {
    let fonts = Fonts::load().unwrap();
    let mut bubbles = Bubbles::default();
    let (reply, answers) = mpsc::channel();
    bubbles.add(Request {
        id: 1,
        app: "App".into(),
        icon: None,
        reply,
        form: Form {
            question: "A long question. ".repeat(90),
            choices: (0..10).map(|n| format!("选项 {n}")).collect(),
            placeholder: None,
            submit: "确定".into(),
        },
    });
    bubbles.items[0].split.settle(1);
    bubbles.active = Some(1);
    bubbles.unfold.settle(1);
    let panel = bubbles.layout(Rect::from_xywh(300., 30., 170., 36.), &fonts)[3];
    assert!(panel.height() <= 434.);
    assert!(bubbles.scroll(-30000));
    let scroll = &mut bubbles.items[0].scroll;
    scroll.settle(scroll.index);
    let layout = bubbles.items[0].layout.as_ref().unwrap();
    let body = layout.body(panel);
    let y =
        body.top + layout.rows.last().unwrap().center_y() - bubbles.items[0].scroll.position * 24.;
    assert!(body.contains(Point::new(body.center_x(), y)));
    bubbles.hit(Point::new(body.center_x(), y), true);
    bubbles.hit(Point::new(panel.right - 40., panel.bottom - 32.), true);
    assert_eq!(answers.try_recv().unwrap(), (1, Answer::Choice(9)));
}
