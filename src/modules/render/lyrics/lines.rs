use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

pub struct Word {
    pub text: String,
    pub start: i64,
    pub duration: i64,
}

pub struct Line {
    pub text: String,
    pub start: i64,
    pub end: i64,
    pub words: Vec<Word>,
}

#[derive(Default)]
pub struct Sheet {
    pub original: Vec<Line>,
    pub translated: Vec<Line>,
    pub timed: Vec<Line>,
}

pub fn current(lines: &[Line], time: i64) -> Option<usize> {
    lines
        .partition_point(|line| line.start <= time)
        .checked_sub(1)
}

impl Sheet {
    pub fn lines(&self) -> &[Line] {
        if self.timed.is_empty() {
            &self.original
        } else {
            &self.timed
        }
    }

    pub fn parse_lyrics(data: &Value) -> Option<Self> {
        let mut sheet = Self::from_json(data);
        sheet.original.retain(|line| !line.text.is_empty());
        (!sheet.lines().is_empty()).then_some(sheet)
    }

    pub fn from_json(data: &Value) -> Self {
        let text = |key: &str| data[key]["lyric"].as_str().unwrap_or_default();
        let mut original = lrc(text("lrc"));
        let timed = yrc(text("yrc"));
        let translated = lrc(text("tlyric"));
        estimate_words(&mut original);
        Self {
            original,
            translated,
            timed,
        }
    }

    pub fn translation(&self, line: &Line) -> Option<&str> {
        let index = current(&self.translated, line.start + 120)?;
        let other = &self.translated[index];
        ((other.start - line.start).abs() <= 120
            && other.text != line.text
            && !other.text.is_empty())
        .then_some(&other.text)
    }
}

fn lrc(input: &str) -> Vec<Line> {
    static TIME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\[([0-9]{1,4}):([0-5][0-9])(?:[.:]([0-9]{1,3}))?\]").unwrap()
    });
    static OFFSET: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\[offset:([+-]?[0-9]{1,9})\]").unwrap());
    let offset: i64 = OFFSET
        .captures(input)
        .and_then(|c| c[1].parse().ok())
        .unwrap_or_default();
    let mut lines = Vec::new();
    for raw in input.replace("\\n", "\n").lines() {
        let raw = raw.trim_start_matches('\u{feff}').trim();
        if TIME.find(raw).is_none_or(|m| m.start() != 0) {
            continue;
        }
        let text = TIME.replace_all(raw, "");
        for stamp in TIME.captures_iter(raw) {
            let fraction = stamp.get(3).map_or(0, |v| {
                v.as_str().parse::<i64>().unwrap() * 10_i64.pow(3 - v.len() as u32)
            });
            let start = stamp[1].parse::<i64>().unwrap() * 60000
                + stamp[2].parse::<i64>().unwrap() * 1000
                + fraction
                - offset;
            lines.push(Line {
                text: text.trim().into(),
                start,
                end: 0,
                words: vec![],
            });
        }
    }
    lines.sort_by_key(|line| line.start);
    lines
}

fn yrc(input: &str) -> Vec<Line> {
    static HEAD: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\[([0-9]{1,10}),([0-9]{1,9})\]").unwrap());
    static WORD: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\(([0-9]{1,10}),([0-9]{1,9}),[0-9]+\)").unwrap());
    let mut lines = Vec::new();
    for raw in input.replace("\\n", "\n").lines().map(str::trim) {
        let Some(header) = HEAD.captures(raw) else {
            continue;
        };
        let start = header[1].parse::<i64>().unwrap();
        let mut end = start + header[2].parse::<i64>().unwrap();
        let mut words: Vec<Word> = Vec::new();
        let mut parts = WORD.captures_iter(raw).peekable();
        let mut text = String::new();
        while let Some(word) = parts.next() {
            let token = &raw[word.get(0).unwrap().end()
                ..parts
                    .peek()
                    .map_or(raw.len(), |c| c.get(0).unwrap().start())];
            text.push_str(token);
            if token.trim().is_empty() {
                if let Some(prev) = words.last_mut() {
                    prev.text.push_str(token)
                }
                continue;
            }
            let time = word[1].parse::<i64>().unwrap();
            let duration = word[2].parse::<i64>().unwrap();
            end = end.max(time + duration);
            words.push(Word {
                text: token.into(),
                start: time,
                duration,
            });
        }
        if !words.is_empty() {
            lines.push(Line {
                text: text.trim().into(),
                start,
                end,
                words,
            });
        }
    }
    lines.sort_by_key(|line| line.start);
    lines
}

fn estimate_words(lines: &mut [Line]) {
    static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?:[\p{Han}\p{Hiragana}\p{Katakana}]|[[\pL\pM\pN]&&[^\p{Han}\p{Hiragana}\p{Katakana}]]+(?:['’\-]\p{Latin}+)*|.)\pP*\s*").unwrap()
    });
    static VOWELS: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?i)[aeiouy]+").unwrap());
    static SILENT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)[^aeiouy]e(?:['’]s|s|d)?[^a-z]*$").unwrap());
    let beats = |token: &str| {
        let mut n = VOWELS.find_iter(token).count();
        if n > 1 && SILENT.is_match(token) && !token.trim().ends_with("le") {
            n -= 1
        }
        1. + (n.saturating_sub(1).min(4) as f64) * 0.75
            + if token.trim().ends_with([
                ',', '，', '、', ';', '；', ':', '：', '.', '!', '?', '。', '！', '？', '…',
            ]) {
                0.4
            } else {
                0.
            }
    };
    let units: Vec<f64> = lines
        .iter()
        .map(|l| TOKEN.find_iter(&l.text).map(|m| beats(m.as_str())).sum())
        .collect();
    for i in 0..lines.len() {
        let mut intervals = vec![];
        for j in i.saturating_sub(3)..(i + 4).min(lines.len() - 1) {
            if i == j || units[j] < 3. {
                continue;
            }
            let span = lines[j + 1].start - lines[j].start;
            let interval = span as f64 / units[j];
            if (400..=8000).contains(&span) && (90.0..=850.0).contains(&interval) {
                intervals.push(interval)
            }
        }
        intervals.sort_by(f64::total_cmp);
        let pace = if intervals.len() < 2 {
            340.
        } else {
            intervals[(intervals.len() - 1) / 2] * 0.84
        };
        let next = lines.get(i + 1).map_or(i64::MAX, |l| l.start);
        let line = &mut lines[i];
        line.end = next
            .min(line.start + (line.text.encode_utf16().count() as i64 * 350).clamp(3200, 10000));
        if units[i] == 0. || line.end <= line.start {
            continue;
        }
        let unit = ((line.end - line.start) as f64 * 0.82 / units[i])
            .min(480_f64.min(pace.max(720. / units[i])));
        let mut start = line.start;
        let mut elapsed = 0.;
        for part in TOKEN.find_iter(&line.text) {
            elapsed += beats(part.as_str());
            let stop = if part.end() == line.text.len() {
                line.end
            } else {
                line.start + (elapsed * unit).round() as i64
            };
            line.words.push(Word {
                text: part.as_str().into(),
                start,
                duration: stop - start,
            });
            start = stop;
        }
    }
}
