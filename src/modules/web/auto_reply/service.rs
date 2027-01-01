use super::{
    client::{BiliClient, Failure, PrivateMessage, Session},
    store::{State, remember},
};
use crate::common::ai::{self, AiConfig};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Config {
    pub replyMessage: String,
    pub replyPrefix: String,
    pub comments: bool,
    pub messages: bool,
    pub useAI: bool,
    pub ai: AiConfig,
    pub intervalSeconds: u64,
}

pub(super) enum WorkerEvent {
    Status { text: String, error: bool },
    State(State),
    AuthExpired,
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs() as i64)
}

fn reply_text(
    config: &Config,
    source: &str,
    sender: &str,
    content: &str,
) -> (String, Option<String>) {
    if config.useAI {
        let system = "You reply to Bilibili comments and private messages on behalf of the account owner. Match the sender's language, stay friendly and natural, keep the reply under 80 Chinese characters, and return only the reply text.";
        let user = format!("Source: {source}\nSender: {sender}\nMessage:\n{content}");
        match ai::complete(&config.ai, system, &user) {
            Ok(text) if !text.trim().is_empty() => {
                return (with_prefix(&config.replyPrefix, &text), None);
            }
            Ok(_) => {}
            Err(error) if !config.replyMessage.trim().is_empty() => {
                return (
                    with_prefix(&config.replyPrefix, &config.replyMessage),
                    Some(error),
                );
            }
            Err(error) => return (String::new(), Some(error)),
        }
    }
    (with_prefix(&config.replyPrefix, &config.replyMessage), None)
}

fn with_prefix(prefix: &str, text: &str) -> String {
    let prefix = prefix.trim();
    let text = text.trim();
    if text.is_empty() {
        String::new()
    } else if prefix.is_empty() || text.starts_with(prefix) {
        text.to_owned()
    } else {
        format!("{prefix}{text}")
    }
}

fn wait(
    running: &AtomicBool,
    receiver: &Receiver<Config>,
    mut config: Config,
    delay_seconds: u64,
) -> Option<Config> {
    let mut deadline = Instant::now() + Duration::from_secs(delay_seconds.max(15));
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match receiver.recv_timeout(remaining) {
            Ok(next) => {
                config = next;
                deadline = Instant::now() + Duration::from_secs(config.intervalSeconds.max(15));
            }
            Err(RecvTimeoutError::Timeout) => return running.load(Relaxed).then_some(config),
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
}

fn throttle(running: &AtomicBool) {
    for _ in 0..30 {
        if !running.load(Relaxed) {
            return;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn scan_comments(
    client: &BiliClient,
    config: &Config,
    state: &mut State,
    running: &AtomicBool,
    scanStart: i64,
) -> Result<(usize, Option<String>), Failure> {
    let previous = state.lastCommentAt;
    let notices = client.fetch_comment_notices()?;
    if previous == 0 {
        for notice in notices {
            remember(&mut state.seenComments, notice.rpid);
        }
        state.lastCommentAt = scanStart;
        return Ok((0, None));
    }
    let mut pending = notices
        .into_iter()
        .filter(|notice| notice.timestamp >= previous && !state.seenComments.contains(&notice.rpid))
        .collect::<Vec<_>>();
    pending.sort_by(|left, right| {
        left.timestamp
            .cmp(&right.timestamp)
            .then_with(|| left.rpid.cmp(&right.rpid))
    });
    if pending.is_empty() {
        state.lastCommentAt = scanStart;
        return Ok((0, None));
    }
    let hadMore = pending.len() > 5;
    let mut replies = 0;
    let mut error = None;
    let mut failed = false;
    let mut lastTimestamp = previous;
    for notice in pending.into_iter().take(5) {
        lastTimestamp = notice.timestamp;
        if !running.load(Relaxed) {
            return Ok((replies, error));
        }
        let (message, aiError) = reply_text(config, "comment", &notice.senderName, &notice.content);
        error = aiError.or(error);
        if message.trim().is_empty() {
            failed = true;
            error = Some("Reply message is empty".into());
            continue;
        }
        match client.send_comment_reply(&notice, &message) {
            Ok(()) => {
                remember(&mut state.seenComments, notice.rpid);
                replies += 1;
            }
            Err(Failure::Auth) => return Err(Failure::Auth),
            Err(failure) => {
                failed = true;
                error = Some(failure.message());
                if matches!(failure, Failure::RateLimit) {
                    return Err(failure);
                }
            }
        }
        throttle(running);
    }
    if !failed {
        state.lastCommentAt = if hadMore { lastTimestamp } else { scanStart };
    }
    Ok((replies, error))
}

fn choose_latest_message(
    talkerId: &str,
    messages: impl IntoIterator<Item = PrivateMessage>,
    previous: i64,
    ownUserId: &str,
    state: &State,
) -> Option<(String, PrivateMessage)> {
    messages
        .into_iter()
        .filter(|message| {
            message.senderId != ownUserId
                && message.timestamp >= previous
                && !message.key.is_empty()
                && !state
                    .seenMessages
                    .contains(&format!("{talkerId}:{}", message.key))
        })
        .max_by(|left, right| {
            left.timestamp
                .cmp(&right.timestamp)
                .then_with(|| left.key.cmp(&right.key))
        })
        .map(|message| (talkerId.to_owned(), message))
}

fn scan_messages(
    client: &mut BiliClient,
    config: &Config,
    state: &mut State,
    running: &AtomicBool,
    scanStart: i64,
) -> Result<(usize, Option<String>), Failure> {
    let previous = state.lastMessageAt;
    let ownUserId = client.userId().to_owned();
    let sessions = client.fetch_sessions()?;
    if previous == 0 {
        for (talker_id, unread, last) in sessions {
            if unread > 1 {
                match client.fetch_session_messages(&talker_id) {
                    Ok(messages) => {
                        for message in messages {
                            remember(
                                &mut state.seenMessages,
                                format!("{talker_id}:{}", message.key),
                            );
                        }
                        continue;
                    }
                    Err(failure @ (Failure::Auth | Failure::RateLimit)) => {
                        return Err(failure);
                    }
                    Err(_) => {}
                }
            }
            if let Some(message) = last {
                remember(
                    &mut state.seenMessages,
                    format!("{talker_id}:{}", message.key),
                );
            }
        }
        state.lastMessageAt = scanStart;
        return Ok((0, None));
    }
    let mut pending = Vec::new();
    let mut scanError = None;
    for (talker_id, unread, last) in sessions {
        let messages = if unread > 1 {
            match client.fetch_session_messages(&talker_id) {
                Ok(messages) => messages,
                Err(failure @ (Failure::Auth | Failure::RateLimit)) => {
                    return Err(failure);
                }
                Err(failure) => {
                    scanError = Some(failure.message());
                    last.into_iter().collect()
                }
            }
        } else {
            last.into_iter().collect()
        };
        if let Some(candidate) =
            choose_latest_message(&talker_id, messages, previous, &ownUserId, state)
        {
            pending.push(candidate);
        }
    }
    pending.sort_by(|left, right| {
        left.1
            .timestamp
            .cmp(&right.1.timestamp)
            .then_with(|| left.0.cmp(&right.0))
    });
    if pending.is_empty() {
        if scanError.is_none() {
            state.lastMessageAt = scanStart;
        }
        return Ok((0, scanError));
    }
    let hadMore = pending.len() > 5;
    let mut replies = 0;
    let mut error = scanError;
    let mut failed = error.is_some();
    let mut lastTimestamp = previous;
    for (talkerId, message) in pending.into_iter().take(5) {
        lastTimestamp = message.timestamp;
        if !running.load(Relaxed) {
            return Ok((replies, error));
        }
        let (reply, aiError) = reply_text(
            config,
            "private message",
            &message.senderId,
            &message.content,
        );
        error = aiError.or(error);
        if reply.trim().is_empty() {
            failed = true;
            error = Some("Reply message is empty".into());
            continue;
        }
        match client.send_message(&talkerId, &reply) {
            Ok(()) => {
                remember(
                    &mut state.seenMessages,
                    format!("{talkerId}:{}", message.key),
                );
                replies += 1;
            }
            Err(Failure::Auth) => return Err(Failure::Auth),
            Err(failure) => {
                failed = true;
                error = Some(failure.message());
                if matches!(failure, Failure::RateLimit) {
                    return Err(failure);
                }
            }
        }
        throttle(running);
    }
    if !failed {
        state.lastMessageAt = if hadMore { lastTimestamp } else { scanStart };
    }
    Ok((replies, error))
}

pub(super) fn spawn(
    session: Session,
    state: State,
    config: Config,
    running: Arc<AtomicBool>,
) -> (Sender<Config>, Receiver<WorkerEvent>) {
    let (commandSender, commandReceiver) = mpsc::channel();
    let (eventSender, eventReceiver) = mpsc::channel();
    crate::utility::sound_utility::media_thread("Grass-AutoReply", move || {
        let mut client = BiliClient::new(session);
        let mut state = state;
        let mut config = config;
        let mut totalReplies = 0;
        while running.load(Relaxed) {
            let scanStart = now();
            let mut replies = 0;
            let mut error = None;
            let mut rate_limited = false;
            if config.comments {
                match scan_comments(&client, &config, &mut state, &running, scanStart) {
                    Ok((count, message)) => {
                        replies += count;
                        error = message;
                    }
                    Err(Failure::Auth) => {
                        let _ = eventSender.send(WorkerEvent::AuthExpired);
                        return;
                    }
                    Err(Failure::RateLimit) => {
                        rate_limited = true;
                        error = Some(Failure::RateLimit.message());
                    }
                    Err(failure) => error = Some(failure.message()),
                }
            }
            if config.messages && running.load(Relaxed) {
                match scan_messages(&mut client, &config, &mut state, &running, scanStart) {
                    Ok((count, message)) => {
                        replies += count;
                        error = message.or(error);
                    }
                    Err(Failure::Auth) => {
                        let _ = eventSender.send(WorkerEvent::AuthExpired);
                        return;
                    }
                    Err(Failure::RateLimit) => {
                        rate_limited = true;
                        error = Some(Failure::RateLimit.message());
                    }
                    Err(failure) => error = Some(failure.message()),
                }
            }
            totalReplies += replies;
            let _ = eventSender.send(WorkerEvent::State(state.clone()));
            let _ = eventSender.send(WorkerEvent::Status {
                text: match &error {
                    Some(message) => format!("Monitoring / {totalReplies} replies / {message}"),
                    None => format!("Monitoring / {totalReplies} replies"),
                },
                error: error.is_some(),
            });
            let delay = if rate_limited {
                config.intervalSeconds.max(120)
            } else {
                config.intervalSeconds
            };
            let Some(next) = wait(&running, &commandReceiver, config.clone(), delay) else {
                break;
            };
            config = next;
        }
    });
    (commandSender, eventReceiver)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reply_prefix_is_added_once() {
        assert_eq!(
            with_prefix("【Grass AI】", "感谢喜欢呐~"),
            "【Grass AI】感谢喜欢呐~"
        );
        assert_eq!(
            with_prefix("【Grass AI】", "【Grass AI】感谢喜欢呐~"),
            "【Grass AI】感谢喜欢呐~"
        );
        assert_eq!(with_prefix("", "感谢喜欢呐~"), "感谢喜欢呐~");
    }
}
