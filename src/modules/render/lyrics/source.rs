use super::{
    catalog::{Catalog, Song, recent},
    lines::Sheet,
    media::{Command, Playback, Player, wall_time},
};
use crate::utility::sound_utility::media_thread;
use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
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
    pub artist: Arc<str>,
    pub id: i64,
    pub repeat: bool,
    pub cover: Option<Arc<str>>,
    pub properties: Option<Properties>,
    pub sheet: Arc<Sheet>,
    pub status: LyricStatus,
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

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(in crate::modules::render) enum LyricStatus {
    #[default]
    Loading,
    Retrying,
    Missing,
    Ready,
}

#[derive(Default)]
pub(super) struct Snapshot {
    pub track: Option<Track>,
    pub queue: Arc<[Song]>,
}

type Target = Weak<Mutex<Snapshot>>;

#[derive(Clone)]
struct Source {
    client: HttpClient,
    target: Target,
}

impl Source {
    fn request<T: Send + 'static>(
        &self,
        owner: &Arc<()>,
        fetch: impl FnOnce(&Self, Weak<()>) -> Option<T> + Send + 'static,
    ) -> mpsc::Receiver<T> {
        let (tx, rx) = mpsc::channel();
        let source = self.clone();
        let owner = Arc::downgrade(owner);
        media_thread("Grass-Lyrics-Request", move || {
            if let Some(value) = fetch(&source, owner) {
                let _ = tx.send(value);
            }
        });
        rx
    }

    fn get<T>(
        &self,
        owner: Weak<()>,
        urls: &[String],
        mut parse: impl FnMut(&Value) -> Option<T>,
    ) -> Option<T> {
        let start = Instant::now();
        let mut next = urls.iter();
        let mut requests = Vec::new();
        let mut result = None;
        while owner.strong_count() > 0
            && self.target.strong_count() > 0
            && start.elapsed() < Duration::from_secs(45)
        {
            if requests.is_empty() || start.elapsed() >= Duration::from_millis(1200) {
                if let Some(url) = next.next() {
                    if let Ok(uri) = Uri::CreateUri(&HSTRING::from(url.as_str()))
                        && let Ok(request) = self.client.GetStringAsync(&uri)
                    {
                        requests.push(request);
                    }
                } else if requests.is_empty() {
                    break;
                }
            }
            requests.retain(|request| {
                if request.Status().is_ok_and(|status| status.0 == 0) {
                    return true;
                }
                if result.is_none()
                    && let Ok(body) = request.GetResults()
                    && let Ok(json) = serde_json::from_str::<Value>(&body.to_string_lossy())
                    && json["code"].as_i64().unwrap_or(200) == 200
                {
                    result = parse(&json);
                }
                false
            });
            if result.is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        for request in requests {
            let _ = request.Cancel();
        }
        result
    }

    fn search(&self, song: &Song, owner: Weak<()>) -> Option<Vec<Song>> {
        let key = Uri::EscapeComponent(&HSTRING::from(
            format!("{} {}", song.title, song.artist).trim(),
        ))
        .ok()?;
        let key = key.to_string_lossy();
        self.get(
            owner,
            &[format!(
                "https://music.163.com/api/search/pc?type=1&s={key}"
            )],
            |data| {
                let songs = data["result"]["songs"]
                    .as_array()?
                    .iter()
                    .filter_map(Song::parse)
                    .collect::<Vec<_>>();
                Some(song.matches(&songs))
            },
        )
    }

    fn lyrics(&self, id: i64, owner: Weak<()>) -> Option<Arc<Sheet>> {
        let cache = std::env::var_os("LOCALAPPDATA").map(|base| {
            PathBuf::from(base)
                .join("GrassClient/lyrics")
                .join(format!("{id}.json"))
        });
        if let Some(path) = &cache
            && let Ok(modified) = fs::metadata(path).and_then(|m| m.modified())
            && modified
                .elapsed()
                .is_ok_and(|age| age < Duration::from_secs(7 * 86400))
            && let Ok(bytes) = fs::read(path)
            && let Ok(json) = serde_json::from_slice(&bytes)
            && let Some(sheet) = Sheet::parse_lyrics(&json)
        {
            return Some(Arc::new(sheet));
        }
        let urls = [
            format!(
                "https://music.163.com/api/song/lyric/v1?id={id}&lv=-1&kv=-1&tv=-1&yv=-1&ytv=-1"
            ),
            format!("https://music.163.com/api/song/lyric?id={id}&lv=1&kv=1&tv=-1"),
        ];
        let mut missing = 0;
        let sheet = self.get(owner, &urls, |json| {
            if let Some(sheet) = Sheet::parse_lyrics(json) {
                if let Some(path) = &cache
                    && let Some(dir) = path.parent()
                    && fs::create_dir_all(dir).is_ok()
                    && let Ok(mut file) = tempfile::NamedTempFile::new_in(dir)
                    && serde_json::to_writer(&mut file, json).is_ok()
                {
                    let _ = file.persist(path);
                }
                return Some(Arc::new(sheet));
            }
            if json["nolyric"] == true || json["uncollected"] == true {
                missing += 1;
            }
            None
        });
        sheet.or_else(|| (missing == urls.len()).then(Arc::default))
    }

    fn publish(&self, track: Option<Track>) {
        if let Some(target) = self.target.upgrade() {
            target.lock().unwrap().track = track
        }
    }

    fn run(&self, commands: mpsc::Receiver<Command>) {
        let mut player = Player::default();
        let mut catalog = Catalog::local();
        let mut check = Instant::now();
        let mut state = Selection::default();
        let mut manual = None;
        while self.target.strong_count() > 0 {
            let now = Instant::now();
            let refresh = now >= check;
            let changed = refresh && catalog.refresh();
            if changed && let Some(target) = self.target.upgrade() {
                target.lock().unwrap().queue = catalog.queue.clone();
            }
            if refresh {
                check = now + Duration::from_millis(500)
            }
            if let Some(playback) = player.sample(&catalog) {
                let different = playback.song.title != state.song.title
                    || (!playback.song.artist.is_empty()
                        && playback.song.artist.to_lowercase() != state.song.artist.to_lowercase());
                if different
                    && playback.playing
                    && player.localRepeat
                    && manual.is_none_or(|until| now >= until)
                    && state
                        .clock
                        .near_end(now, state.song.duration.max(state.selected.duration))
                {
                    player.control(Command::Previous);
                    state = Selection::default();
                    continue;
                }
                if different
                    || (playback.song.duration > 0
                        && (state.song.duration == 0
                            || state.song.duration.abs_diff(playback.song.duration) > 1500))
                {
                    state = Selection {
                        title: Arc::from(playback.song.title.as_str()),
                        artist: Arc::from(playback.song.artist.as_str()),
                        song: playback.song.clone(),
                        ..Selection::default()
                    };
                }
                state.poll(self, &catalog, playback, changed, refresh);
            } else if !state.song.title.is_empty() {
                state = Selection::default();
                self.publish(None);
            }
            match commands.recv_timeout(Duration::from_millis(150)) {
                Ok(command) => {
                    if matches!(command, Command::Next | Command::Previous) {
                        manual = Some(Instant::now() + Duration::from_secs(2));
                    }
                    player.control(command);
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

#[derive(Default)]
#[allow(non_snake_case)]
struct Selection {
    title: Arc<str>,
    artist: Arc<str>,
    song: Song,
    versions: Vec<Song>,
    history: Option<SystemTime>,
    selected: Song,
    retry: Option<Instant>,
    search: Option<mpsc::Receiver<Vec<Song>>>,
    pending: Option<mpsc::Receiver<Arc<Sheet>>>,
    sheet: Arc<Sheet>,
    status: LyricStatus,
    owner: Arc<()>,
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
    pub fn near_end(&self, now: Instant, duration: i64) -> bool {
        duration > 0
            && self.running.is_some_and(|last| {
                let elapsed =
                    self.position + now.saturating_duration_since(last).as_millis() as i64;
                (-1200..=4000).contains(&(elapsed - duration))
            })
    }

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
        let mut resolve = changed
            || (self.versions.is_empty()
                && self.search.is_none()
                && self.retry.is_none_or(|t| now >= t));
        if let Some(search) = &self.search {
            match search.try_recv() {
                Ok(versions) if !versions.is_empty() => {
                    self.versions = versions;
                    self.search = None;
                    resolve = true;
                }
                Err(mpsc::TryRecvError::Empty) => {}
                _ => {
                    self.search = None;
                    self.status = LyricStatus::Retrying;
                    self.retry = Some(now + Duration::from_secs(10));
                }
            }
        }
        if resolve {
            let local = catalog
                .songs
                .get(&self.song.title.to_lowercase())
                .into_iter()
                .flatten()
                .map(|&i| catalog.queue[i].clone())
                .collect::<Vec<_>>();
            let versions = self.song.matches(&local);
            if versions.is_empty()
                && self.versions.is_empty()
                && self.search.is_none()
                && self.retry.is_none_or(|t| now >= t)
            {
                self.status = LyricStatus::Loading;
                let song = self.song.clone();
                self.search =
                    Some(source.request(&self.owner, move |s, owner| s.search(&song, owner)));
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
                    self.owner = Arc::default();
                    self.status = LyricStatus::Loading;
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
                    self.status = if self.sheet.lines().is_empty() {
                        LyricStatus::Missing
                    } else {
                        LyricStatus::Ready
                    };
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.status = LyricStatus::Retrying;
                    self.retry = Some(now + Duration::from_secs(10));
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.selected.id != 0
            && matches!(self.status, LyricStatus::Loading | LyricStatus::Retrying)
            && self.pending.is_none()
            && self.retry.is_none_or(|t| now >= t)
        {
            let id = self.selected.id;
            self.status = LyricStatus::Loading;
            self.pending = Some(source.request(&self.owner, move |s, owner| s.lyrics(id, owner)));
        }
        let duration = if self.song.duration > 0 {
            self.song.duration
        } else {
            self.selected.duration
        };
        let position = self.clock.update(now, &media, self.started, wall, duration);
        source.publish(Some(Track {
            title: self.title.clone(),
            artist: self.artist.clone(),
            id: self.selected.id,
            repeat: media.repeat,
            cover: self.selected.cover.clone(),
            properties: media.properties,
            sheet: self.sheet.clone(),
            status: self.status,
            position,
            sampled: now,
            duration,
            playing: media.playing,
        }));
    }
}

pub(super) fn start(target: Target, commands: mpsc::Receiver<Command>) {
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
            Source { client, target }.run(commands);
            Ok(())
        })();
    });
}
