use super::{
    catalog::{Catalog, Song, recent},
    lines::Sheet,
    media::{Playback, Player, wall_time},
};
use crate::utility::sound_utility::media_thread;
use serde_json::Value;
use std::{
    fs,
    sync::{Arc, Mutex, Weak, mpsc},
    thread,
    time::{Duration, Instant, SystemTime},
};
use windows::{
    Foundation::Uri,
    Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
    Web::Http::{
        Filters::{HttpBaseProtocolFilter, HttpCookieUsageBehavior},
        HttpClient,
    },
    core::{HSTRING, Result},
};

#[derive(Clone)]
pub(in crate::modules::render) struct Track {
    pub title: Arc<str>,
    pub cover: Option<Arc<str>>,
    pub properties: Option<Properties>,
    pub sheet: Arc<Sheet>,
    pub position: i64,
    pub sampled: Instant,
    pub duration: i64,
    pub playing: bool,
}

impl Track {
    pub fn time(&self, now: Instant) -> i64 {
        self.position
            + if self.playing {
                now.saturating_duration_since(self.sampled).as_millis() as i64
            } else {
                0
            }
    }
}

type Target = Weak<Mutex<Option<Track>>>;

#[derive(Clone)]
struct Source {
    client: HttpClient,
    target: Target,
}

impl Source {
    fn request<T: Send + 'static>(
        &self,
        fetch: impl FnOnce(&Self) -> Option<T> + Send + 'static,
    ) -> mpsc::Receiver<T> {
        let (tx, rx) = mpsc::channel();
        let source = self.clone();
        media_thread("Grass-Lyrics-Request", move || {
            if let Some(value) = fetch(&source) {
                let _ = tx.send(value);
            }
        });
        rx
    }

    fn get(&self, url: &str) -> Option<Value> {
        if self.target.strong_count() == 0 {
            return None;
        }
        let uri = Uri::CreateUri(&HSTRING::from(url)).ok()?;
        let request = self.client.GetStringAsync(&uri).ok()?;
        let deadline = Instant::now() + Duration::from_secs(7);
        while request.Status().ok()?.0 == 0 {
            if self.target.strong_count() == 0 || Instant::now() >= deadline {
                let _ = request.Cancel();
                return None;
            }
            thread::sleep(Duration::from_millis(25));
        }
        let body = request.GetResults().ok()?.to_string_lossy();
        let data: Value = serde_json::from_str(&body).ok()?;
        (data["code"].as_i64().unwrap_or(200) == 200).then_some(data)
    }

    fn search(&self, song: &Song) -> Option<Vec<Song>> {
        let key = Uri::EscapeComponent(&HSTRING::from(
            format!("{} {}", song.title, song.artist).trim(),
        ))
        .ok()?;
        let key = key.to_string_lossy();
        let data = self.get(&format!(
            "https://music.163.com/api/search/pc?type=1&s={key}"
        ))?;
        let songs = data["result"]["songs"]
            .as_array()?
            .iter()
            .filter_map(Song::parse)
            .collect::<Vec<_>>();
        Some(song.matches(&songs))
    }

    fn lyrics(&self, id: i64) -> Option<Arc<Sheet>> {
        for url in [
            format!(
                "https://music.163.com/api/song/lyric/v1?id={id}&lv=-1&kv=-1&tv=-1&yv=-1&ytv=-1"
            ),
            format!("https://music.163.com/api/song/lyric?id={id}&lv=1&kv=1&tv=-1"),
        ] {
            if let Some(json) = self.get(&url) {
                let sheet = Sheet::from_json(&json);
                if !sheet.timed.is_empty()
                    || !sheet.original.is_empty()
                    || json["nolyric"] == true
                    || json["uncollected"] == true
                {
                    return Some(Arc::new(sheet));
                }
            }
        }
        None
    }

    fn publish(&self, track: Option<Track>) {
        if let Some(target) = self.target.upgrade() {
            *target.lock().unwrap() = track
        }
    }

    fn run(&self) {
        let mut player = Player::default();
        let mut catalog = Catalog::local();
        let mut check = Instant::now();
        let mut state = Selection::default();
        while self.target.strong_count() > 0 {
            let now = Instant::now();
            let refresh = now >= check;
            let changed = refresh && catalog.refresh();
            if refresh {
                check = now + Duration::from_millis(500)
            }
            if let Some(playback) = player.sample(&catalog) {
                if playback.song.title != state.song.title
                    || (!playback.song.artist.is_empty()
                        && playback.song.artist.to_lowercase() != state.song.artist.to_lowercase())
                    || (playback.song.duration > 0
                        && (state.song.duration == 0
                            || state.song.duration.abs_diff(playback.song.duration) > 1500))
                {
                    state = Selection {
                        title: Arc::from(playback.song.title.as_str()),
                        song: playback.song.clone(),
                        ..Selection::default()
                    };
                }
                state.poll(self, &catalog, playback, changed, refresh);
            } else if !state.song.title.is_empty() {
                state = Selection::default();
                self.publish(None);
            }
            thread::sleep(Duration::from_millis(150));
        }
    }
}

#[derive(Default)]
#[allow(non_snake_case)]
struct Selection {
    title: Arc<str>,
    song: Song,
    versions: Vec<Song>,
    history: Option<SystemTime>,
    selected: Song,
    retry: Option<Instant>,
    search: Option<mpsc::Receiver<Vec<Song>>>,
    pending: Option<mpsc::Receiver<Arc<Sheet>>>,
    sheet: Arc<Sheet>,
    loaded: bool,
    started: i64,
    clock: Clock,
}

#[derive(Default)]
#[allow(non_snake_case)]
pub(super) struct Clock {
    position: i64,
    running: Option<Instant>,
    synced: bool,
    startedAt: i64,
}

impl Clock {
    pub fn update(
        &mut self,
        now: Instant,
        media: &Playback,
        started: i64,
        wall: i64,
        duration: i64,
    ) -> i64 {
        if let Some(position) = media.position {
            self.synced = true;
            self.position = position;
        } else {
            if let Some(last) = self.running {
                self.position += now.duration_since(last).as_millis() as i64
            }
            if !self.synced && media.playing && started > self.startedAt {
                let elapsed = wall - started;
                if (0..duration).contains(&elapsed) && (self.startedAt == 0 || elapsed < 3000) {
                    self.position = elapsed
                }
                self.startedAt = started;
            }
        }
        self.running = media.playing.then_some(now);
        self.position
    }
}

impl Selection {
    fn poll(
        &mut self,
        source: &Source,
        catalog: &Catalog,
        media: Playback,
        changed: bool,
        refresh: bool,
    ) {
        let now = Instant::now();
        let wall = wall_time();
        let mut resolve =
            changed || (self.versions.is_empty() && self.retry.is_none_or(|t| now >= t));
        if let Some(search) = &self.search
            && let Ok(versions) = search.try_recv()
        {
            self.versions = versions;
            self.search = None;
            resolve = true;
        }
        if resolve {
            let local = catalog
                .songs
                .get(&self.song.title.to_lowercase())
                .map_or(&[][..], Vec::as_slice);
            let versions = self.song.matches(local);
            if versions.is_empty()
                && self.versions.is_empty()
                && self.retry.is_none_or(|t| now >= t)
            {
                self.retry = Some(now + Duration::from_secs(15));
                let song = self.song.clone();
                self.search = Some(source.request(move |s| s.search(&song)));
            }
            if !versions.is_empty() {
                self.search = None;
                self.versions = versions
            }
        }
        if !self.versions.is_empty() && (resolve || refresh) {
            let modified = fs::metadata(&catalog.history)
                .and_then(|m| m.modified())
                .ok();
            if resolve || modified != self.history {
                let play = modified.and_then(|_| recent(&catalog.history, &self.versions));
                self.history = modified;
                let next = if self.versions.len() == 1 {
                    self.versions.first()
                } else {
                    self.versions
                        .iter()
                        .find(|s| {
                            play.is_some_and(|(id, start)| {
                                s.id == id && start > 0 && (0..s.duration).contains(&(wall - start))
                            })
                        })
                        .or_else(|| {
                            self.versions.iter().find(|s| {
                                s.id == self.selected.id && play.is_none_or(|(id, _)| id == s.id)
                            })
                        })
                };
                let id = next.map_or(0, |song| song.id);
                if self.selected.id != id {
                    self.selected = next.cloned().unwrap_or_default();
                    self.retry = None;
                    self.pending = None;
                    self.sheet = Arc::default();
                    self.loaded = false;
                    self.started = 0;
                    self.clock = Clock::default();
                }
                if let Some((played, start)) = play
                    && played == id
                    && start <= wall
                {
                    self.started = start
                }
            }
        }
        if let Some(pending) = &self.pending {
            match pending.try_recv() {
                Ok(sheet) => {
                    self.sheet = sheet;
                    self.loaded = true;
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.pending = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.selected.id != 0
            && !self.loaded
            && self.pending.is_none()
            && self.retry.is_none_or(|t| now >= t)
        {
            let id = self.selected.id;
            self.retry = Some(now + Duration::from_secs(15));
            self.pending = Some(source.request(move |s| s.lyrics(id)));
        }
        let duration = if self.song.duration > 0 {
            self.song.duration
        } else {
            self.selected.duration
        };
        let position = self.clock.update(now, &media, self.started, wall, duration);
        source.publish(Some(Track {
            title: self.title.clone(),
            cover: self.selected.cover.clone(),
            properties: media.properties,
            sheet: self.sheet.clone(),
            position,
            sampled: now,
            duration,
            playing: media.playing,
        }));
    }
}

pub(super) fn start(target: Target) {
    media_thread("Grass-Lyrics", move || {
        let _ = (|| -> Result<()> {
            let filter = HttpBaseProtocolFilter::new()?;
            filter.SetAllowUI(false)?;
            filter.SetCookieUsageBehavior(HttpCookieUsageBehavior::NoCookies)?;
            let client = HttpClient::Create(&filter)?;
            client.DefaultRequestHeaders()?.TryAppendWithoutValidation(
                &HSTRING::from("User-Agent"),
                &HSTRING::from("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36"),
            )?;
            Source { client, target }.run();
            Ok(())
        })();
    });
}
