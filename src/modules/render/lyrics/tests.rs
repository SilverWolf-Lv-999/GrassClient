use super::{
    catalog::Song,
    lines::{Sheet, current},
    media::Playback,
    source::Clock,
    *,
};
use serde_json::json;
use std::time::Duration;

#[test]
fn lrc_offsets_multitags_estimates_and_translation() {
    let sheet = Sheet::from_json(&json!({
        "lrc":{"lyric":"[offset:+100]\n[00:04.25][00:01.1]Test 字幕\n[00:02:600]\n[00:08.000]End"},
        "tlyric":{"lyric":"[00:01.120]Sample\n[00:04.271]Late\n[00:07.900]End"},
    }));
    let lines = &sheet.original;
    assert_eq!(lines.len(), 4);
    assert_eq!(current(lines, 999), None);
    assert_eq!(current(lines, 1000), Some(0));
    assert_eq!(current(lines, 2500), Some(1));
    assert_eq!(lines[2].start, 4150);
    assert_eq!(
        lines[0]
            .words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>(),
        ["Test ", "字", "幕"]
    );
    assert_eq!(lines[0].end, 2500);
    assert!(
        lines[0]
            .words
            .windows(2)
            .all(|pair| pair[0].start + pair[0].duration == pair[1].start)
    );
    assert_eq!(sheet.translation(&lines[0]), Some("Sample"));
    assert_eq!(sheet.translation(&lines[2]), None);
    assert_eq!(sheet.translation(&lines[3]), None);
    assert!(lines[1].words.is_empty());
}

#[test]
fn yrc_uses_word_times_and_keeps_spaces() {
    let sheet = Sheet::from_json(
        &json!({"yrc":{"lyric":"[100,900](100,300,0)one(400,100,0) (500,540,0)two\n[1300,200]invalid"}}),
    );
    assert_eq!(sheet.timed.len(), 1);
    let line = &sheet.timed[0];
    assert_eq!(line.text, "one two");
    assert_eq!(line.words[0].text, "one ");
    assert_eq!(line.words[1].start, 500);
    assert_eq!(line.end, 1040);
}

#[test]
fn choose_by_artist_and_duration() {
    let target = Song {
        title: "Test".into(),
        artist: "A & B".into(),
        duration: 120000,
        ..Song::default()
    };
    let items = json!([
        {"name":"Test","id":"1","ar":[{"name":"A"}],"dt":120000},
        {"name":"test","id":2,"artists":[{"name":"A"},{"name":"B"}],"duration":120400},
        {"name":"Test","id":3,"ar":[{"name":"A"},{"name":"B"}],"dt":124000},
        {"name":"Test","id":4,"ar":[{"name":"C"}],"dt":120000}
    ]);
    let choices = items
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Song::parse)
        .collect::<Vec<_>>();
    assert_eq!(
        target
            .matches(&choices)
            .iter()
            .map(|s| s.id)
            .collect::<Vec<_>>(),
        [2]
    );
}

#[test]
fn clock_follows_seek_pause_and_history() {
    let mut clock = Clock::default();
    let mut media = Playback {
        song: Song::default(),
        properties: None,
        position: None,
        playing: true,
    };
    let now = Instant::now();
    let mut update = |t, media: &Playback| {
        clock.update(
            now + Duration::from_millis(t),
            media,
            1000,
            4000 + t as i64,
            15000,
        )
    };
    assert_eq!(update(0, &media), 3000);
    media.playing = false;
    assert_eq!(update(100, &media), 3100);
    assert_eq!(update(900, &media), 3100);
    media.position = Some(8000);
    assert_eq!(update(1200, &media), 8000);
    media.position = Some(500);
    media.playing = true;
    assert_eq!(update(1300, &media), 500);
    media.position = None;
    assert_eq!(update(1400, &media), 600);
}

impl Lyrics {
    pub(crate) fn sample_text(&mut self, playing: bool) {
        let sheet = Sheet::from_json(&json!({
            "yrc":{"lyric":"[1000,3000](1000,620,0)Grass (1620,580,0)Client (2200,1800,0)Lyrics"},
            "tlyric":{"lyric":"[00:01.00]同步歌词测试"}
        }));
        *self.shared.as_ref().unwrap().lock().unwrap() = Some(Track {
            title: Arc::from("Grass Client"),
            cover: None,
            properties: None,
            sheet: Arc::new(sheet),
            position: 2600,
            sampled: Instant::now(),
            duration: 5000,
            playing,
        });
    }
}

#[test]
fn pause_and_disable_stop_redraw_and_discard_old_track() {
    let mut lyrics = Lyrics::new(&mut Settings::default());
    lyrics.set_enabled(true);
    lyrics.sample_text(false);
    let mut dirty = false;
    assert_eq!(lyrics.tick(&mut dirty, false), 100);
    assert!(dirty);
    dirty = false;
    lyrics.tick(&mut dirty, false);
    assert!(!dirty);
    let track = lyrics.track.as_ref().unwrap();
    assert_eq!(track.time(track.sampled + Duration::from_secs(2)), 2600);
    let old = Arc::downgrade(lyrics.shared.as_ref().unwrap());
    lyrics.set_enabled(false);
    assert!(old.upgrade().is_none() && lyrics.track.is_none());
    assert_eq!(lyrics.tick(&mut dirty, false), u32::MAX);
}

#[test]
fn island_keeps_the_title_during_gaps_and_uses_the_shared_offset() {
    let mut lyrics = Lyrics::new(&mut Settings::default());
    lyrics.set_enabled(true);
    lyrics.sample_text(true);
    let mut dirty = false;
    lyrics.tick(&mut dirty, true);
    assert_eq!(
        lyrics.current_line().unwrap().line.text,
        "Grass Client Lyrics"
    );
    lyrics.offset.set(-5000.);
    assert!(lyrics.current_line().is_none());
    assert_eq!(lyrics.playing().unwrap().title.as_ref(), "Grass Client");
    lyrics
        .shared
        .as_ref()
        .unwrap()
        .lock()
        .unwrap()
        .as_mut()
        .unwrap()
        .sheet = Arc::default();
    assert_eq!(lyrics.tick(&mut dirty, true), 16);
    assert!(lyrics.playing().is_some());
    assert_eq!(lyrics.tick(&mut dirty, false), 100);
    assert!(lyrics.playing().is_none());
}
