use super::client::Session;
use serde_json::{Value, json};
use std::{collections::HashSet, fs, path::PathBuf};

#[derive(Clone, Default)]
pub(super) struct State {
    pub session: Option<Session>,
    pub seenComments: HashSet<String>,
    pub seenMessages: HashSet<String>,
    pub lastCommentAt: i64,
    pub lastMessageAt: i64,
}

#[derive(Clone)]
pub(super) struct Store {
    path: PathBuf,
}

impl Store {
    pub fn new() -> Self {
        let path = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("GrassClient")
            .join("bilibili-session.json");
        Self { path }
    }

    #[cfg(test)]
    pub fn with_path(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn load(&self) -> State {
        let Ok(text) = fs::read_to_string(&self.path) else {
            return State::default();
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            return State::default();
        };
        let strings = |key: &str| {
            value[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect::<HashSet<_>>()
        };
        State {
            session: value.get("session").and_then(Session::from_json),
            seenComments: strings("seenComments"),
            seenMessages: strings("seenMessages"),
            lastCommentAt: value["lastCommentAt"].as_i64().unwrap_or(0),
            lastMessageAt: value["lastMessageAt"].as_i64().unwrap_or(0),
        }
    }

    pub fn save(&self, state: &State) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let value = json!({
            "session": state.session.as_ref().map(Session::to_json),
            "seenComments": state.seenComments,
            "seenMessages": state.seenMessages,
            "lastCommentAt": state.lastCommentAt,
            "lastMessageAt": state.lastMessageAt
        });
        fs::write(
            &self.path,
            serde_json::to_vec(&value).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())
    }

    pub fn clear(&self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub(super) fn remember(set: &mut HashSet<String>, id: String) {
    if id.is_empty() || !set.insert(id) {
        return;
    }
    if set.len() > 2000 {
        let excess = set.len() - 1500;
        let remove = set.iter().take(excess).cloned().collect::<Vec<_>>();
        for key in remove {
            set.remove(&key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_survives_store_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::with_path(dir.path().join("session.json"));
        let session = Session {
            sessdata: "a".into(),
            biliJct: "b".into(),
            userId: "1".into(),
            userName: "name".into(),
            deviceId: "device".into(),
            buvid3: String::new(),
            buvid4: String::new(),
            bNut: "2".into(),
            ticket: String::new(),
            ckMd5: String::new(),
            sid: String::new(),
        };
        let mut state = State {
            session: Some(session.clone()),
            lastCommentAt: 10,
            lastMessageAt: 20,
            ..Default::default()
        };
        remember(&mut state.seenComments, "comment".into());
        remember(&mut state.seenMessages, "message".into());
        store.save(&state).unwrap();
        let restored = store.load();
        assert_eq!(restored.session, Some(session));
        assert!(restored.seenComments.contains("comment"));
        assert!(restored.seenMessages.contains("message"));
        assert_eq!(restored.lastCommentAt, 10);
        assert_eq!(restored.lastMessageAt, 20);
    }
}
