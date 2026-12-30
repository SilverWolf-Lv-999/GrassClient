use super::catalog::{Catalog, Song};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::{
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, RECT},
        System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        },
        UI::WindowsAndMessaging::{
            EnumWindows, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
        },
    },
    core::{BOOL, PWSTR},
};

pub(super) fn wall_time() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

pub(super) struct Playback {
    pub song: Song,
    pub properties: Option<Properties>,
    pub position: Option<i64>,
    pub playing: bool,
}

#[derive(Default)]
#[allow(non_snake_case)]
pub(super) struct Player {
    manager: Option<Manager>,
    session: Option<Session>,
    window: Option<HWND>,
    nextSession: Option<Instant>,
    nextWindow: Option<Instant>,
}

fn cloud_music(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.contains("cloudmusic") || name.contains("netease")
}

impl Player {
    fn media(&mut self) -> Option<Playback> {
        let now = Instant::now();
        if self.nextSession.is_none_or(|t| now >= t) {
            self.nextSession = Some(now + Duration::from_secs(1));
            self.session = None;
            if self.manager.is_none() {
                self.manager = Manager::RequestAsync().ok()?.join().ok();
            }
            let Ok(sessions) = self.manager.as_ref()?.GetSessions() else {
                self.manager = None;
                return None;
            };
            for i in 0..sessions.Size().ok()? {
                let Ok(session) = sessions.GetAt(i) else {
                    continue;
                };
                if !session
                    .SourceAppUserModelId()
                    .is_ok_and(|id| cloud_music(&id.to_string_lossy()))
                {
                    continue;
                }
                match session.GetPlaybackInfo().and_then(|p| p.PlaybackStatus()) {
                    Ok(Status::Playing) => {
                        self.session = Some(session);
                        break;
                    }
                    Ok(Status::Paused) => self.session = Some(session),
                    _ => {}
                }
            }
        }
        let session = self.session.as_ref()?;
        let playing = match session.GetPlaybackInfo().ok()?.PlaybackStatus().ok()? {
            Status::Playing => true,
            Status::Paused => false,
            _ => return None,
        };
        let props = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let title = props.Title().ok()?.to_string_lossy().trim().to_owned();
        if title.is_empty() {
            return None;
        }
        let artist = props
            .Artist()
            .unwrap_or_default()
            .to_string_lossy()
            .trim()
            .to_owned();
        let mut duration = 0;
        let mut position = None;
        if let Ok(timeline) = session.GetTimelineProperties() {
            duration = timeline.EndTime().map_or(0, |v| v.duration / 10000);
            if let Ok(pos) = timeline.Position() {
                let mut ms = (pos.duration / 10000).max(0);
                if duration > 0 || ms > 0 {
                    if playing && let Ok(last) = timeline.LastUpdatedTime() {
                        let updated = last.universal_time / 10000 - 11644473600000;
                        if updated > 0 {
                            ms += (wall_time() - updated).max(0)
                        }
                    }
                    position = Some(ms);
                }
            }
        }
        Some(Playback {
            song: Song {
                title,
                artist,
                duration,
                ..Song::default()
            },
            properties: Some(props),
            position,
            playing,
        })
    }

    pub fn sample(&mut self, catalog: &Catalog) -> Option<Playback> {
        if let Some(media) = self.media() {
            return Some(media);
        }
        if let Some(hwnd) = self.window
            && let Some(song) = window_song(hwnd, catalog)
        {
            return Some(Playback {
                song,
                properties: None,
                position: None,
                playing: true,
            });
        }
        self.window = None;
        let now = Instant::now();
        if catalog.songs.is_empty() || self.nextWindow.is_some_and(|t| now < t) {
            return None;
        }
        self.nextWindow = Some(now + Duration::from_secs(5));
        let mut search = Search {
            catalog,
            area: 0,
            result: None,
        };
        unsafe {
            let _ = EnumWindows(Some(scan), LPARAM((&mut search as *mut Search) as isize));
        }
        let (hwnd, song) = search.result?;
        self.window = Some(hwnd);
        Some(Playback {
            song,
            properties: None,
            position: None,
            playing: true,
        })
    }
}

struct Search<'a> {
    catalog: &'a Catalog,
    area: i64,
    result: Option<(HWND, Song)>,
}

fn window_song(hwnd: HWND, catalog: &Catalog) -> Option<Song> {
    let mut buffer = [0u16; 1024];
    let n = unsafe { GetWindowTextW(hwnd, &mut buffer) } as usize;
    let text = String::from_utf16_lossy(&buffer[..n]);
    let (title, artist) = text.split_once(" - ")?;
    let title = title.trim();
    catalog.songs.get(&title.to_lowercase())?;
    Some(Song {
        title: title.into(),
        artist: artist.trim().into(),
        ..Song::default()
    })
}

unsafe extern "system" fn scan(hwnd: HWND, param: LPARAM) -> BOOL {
    unsafe {
        let search = &mut *(param.0 as *mut Search);
        if let Some(song) = window_song(hwnd, search.catalog) {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut path = [0u16; 1024];
                let mut size = path.len() as u32;
                let ok = QueryFullProcessImageNameW(
                    handle,
                    Default::default(),
                    PWSTR(path.as_mut_ptr()),
                    &mut size,
                );
                let _ = CloseHandle(handle);
                let mut bounds = RECT::default();
                if ok.is_ok()
                    && cloud_music(&String::from_utf16_lossy(&path[..size as usize]))
                    && GetWindowRect(hwnd, &mut bounds).is_ok()
                {
                    let area = i64::from(bounds.right - bounds.left)
                        * i64::from(bounds.bottom - bounds.top);
                    if area > search.area {
                        search.area = area;
                        search.result = Some((hwnd, song))
                    }
                }
            }
        }
    }
    BOOL(1)
}
