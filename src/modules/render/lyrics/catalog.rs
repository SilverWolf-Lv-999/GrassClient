use serde_json::Value;
use std::{
    collections::HashMap,
    ffi::{CString, c_char, c_void},
    fs,
    path::{Path, PathBuf},
    ptr,
    sync::Arc,
    time::SystemTime,
};

#[derive(Clone, Default, PartialEq, Eq)]
pub(in crate::modules::render) struct Song {
    pub title: String,
    pub artist: String,
    pub id: i64,
    pub duration: i64,
    pub cover: Option<Arc<str>>,
}

impl Song {
    pub fn parse(value: &Value) -> Option<Self> {
        let number = |v: &Value| v.as_i64().or_else(|| v.as_str()?.parse().ok());
        let id = number(&value["id"])?;
        let title = value["name"].as_str()?.trim();
        if id <= 0 || title.is_empty() {
            return None;
        }
        let artist = value
            .get("artists")
            .or_else(|| value.get("ar"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|s| s["name"].as_str().map(str::trim))
            .collect::<Vec<_>>()
            .join("/");
        Some(Self {
            title: title.into(),
            artist,
            id,
            cover: value["album"]["picUrl"]
                .as_str()
                .or_else(|| value["al"]["picUrl"].as_str())
                .filter(|s| !s.is_empty())
                .map(Arc::from),
            duration: number(&value["duration"])
                .or_else(|| number(&value["dt"]))
                .unwrap_or_default(),
        })
    }

    pub fn matches(&self, candidates: &[Song]) -> Vec<Song> {
        let normalize = |s: &str| {
            s.split(['/', '、', ',', '，', '&'])
                .map(|p| p.trim().to_lowercase())
                .collect::<Vec<_>>()
        };
        let target = normalize(&self.artist);
        let title = self.title.to_lowercase();
        let mut best = 0;
        let mut found = Vec::new();
        for song in candidates {
            if song.title.to_lowercase() != title {
                continue;
            }
            let mut score = 0;
            if !self.artist.is_empty() && !song.artist.is_empty() {
                let names = normalize(&song.artist);
                if names == target {
                    score = 4
                } else if names[0] == target[0] {
                    score = 2
                } else {
                    continue;
                }
            }
            if self.duration > 0 && song.duration > 0 {
                if self.duration.abs_diff(song.duration) > 1500 {
                    continue;
                }
                score += 1;
            }
            if score > best {
                found.clear();
                best = score
            }
            if score == best && !found.iter().any(|s: &Song| s.id == song.id) {
                found.push(song.clone())
            }
        }
        found
    }
}

#[derive(Default)]
#[allow(non_snake_case)]
pub(super) struct Catalog {
    pub songs: HashMap<String, Vec<usize>>,
    pub queue: Arc<[Song]>,
    pub history: PathBuf,
    playlist: PathBuf,
    modified: Option<SystemTime>,
}

impl Catalog {
    pub fn local() -> Self {
        let Some(base) = std::env::var_os("LOCALAPPDATA") else {
            return Self::default();
        };
        let base = PathBuf::from(base).join("Netease/CloudMusic");
        Self {
            history: base.join("Library/webdb.dat"),
            playlist: base.join("webdata/file/playingList"),
            ..Self::default()
        }
    }

    pub fn refresh(&mut self) -> bool {
        let Ok(modified) = fs::metadata(&self.playlist).and_then(|m| m.modified()) else {
            return false;
        };
        if self.modified == Some(modified) {
            return false;
        }
        let Some(data) = fs::read(&self.playlist)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        else {
            return false;
        };
        let Some(list) = data["list"].as_array() else {
            return false;
        };
        self.songs.clear();
        self.queue = list
            .iter()
            .filter_map(|v| Song::parse(&v["track"]))
            .collect();
        for (index, song) in self.queue.iter().enumerate() {
            self.songs
                .entry(song.title.to_lowercase())
                .or_default()
                .push(index);
        }
        self.modified = Some(modified);
        true
    }
}

#[link(name = "winsqlite3")]
unsafe extern "C" {
    fn sqlite3_open_v2(
        file: *const c_char,
        db: *mut *mut c_void,
        flags: i32,
        vfs: *const c_char,
    ) -> i32;
    fn sqlite3_prepare_v2(
        db: *mut c_void,
        sql: *const c_char,
        len: i32,
        stmt: *mut *mut c_void,
        tail: *mut *const c_char,
    ) -> i32;
    fn sqlite3_step(stmt: *mut c_void) -> i32;
    fn sqlite3_column_int64(stmt: *mut c_void, index: i32) -> i64;
    fn sqlite3_finalize(stmt: *mut c_void) -> i32;
    fn sqlite3_close(db: *mut c_void) -> i32;
}

pub(super) fn recent(path: &Path, versions: &[Song]) -> Option<(i64, i64)> {
    if versions.is_empty() {
        return None;
    }
    let path = CString::new(path.to_str()?).ok()?;
    let ids = versions
        .iter()
        .map(|s| format!("'{}'", s.id))
        .collect::<Vec<_>>()
        .join(",");
    let query = CString::new(format!(
        "SELECT id, playtime FROM historyTracks WHERE id IN ({ids}) ORDER BY playtime DESC LIMIT 2"
    ))
    .ok()?;
    let mut db = ptr::null_mut();
    let mut stmt = ptr::null_mut();
    let mut result = None;
    unsafe {
        if sqlite3_open_v2(path.as_ptr(), &mut db, 1, ptr::null()) == 0
            && sqlite3_prepare_v2(db, query.as_ptr(), -1, &mut stmt, ptr::null_mut()) == 0
            && sqlite3_step(stmt) == 100
        {
            let id = sqlite3_column_int64(stmt, 0);
            let started = sqlite3_column_int64(stmt, 1);
            let next = sqlite3_step(stmt);
            if next == 101 || (next == 100 && started != sqlite3_column_int64(stmt, 1)) {
                result = Some((id, started))
            }
        }
        if !stmt.is_null() {
            sqlite3_finalize(stmt);
        }
        if !db.is_null() {
            sqlite3_close(db);
        }
    }
    result
}
