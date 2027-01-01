#![allow(non_snake_case)]
#![cfg_attr(test, allow(dead_code))]

mod client;
mod login;
mod service;
mod store;
mod wbi;

use crate::common::{
    ai::AiConfig,
    value::{BooleanValue, NumberValue, StringValue},
};
use crate::modules::{
    Category, ModuleBase, ModuleEvent, ModuleLifecycle, ModulesManager,
    events::{ClientTick, Listeners},
};
use client::Session;
use login::LoginUpdate;
#[cfg(not(test))]
use login::start as start_login_thread;
#[cfg(not(test))]
use service::spawn as spawn_worker;
use service::{Config as WorkerConfig, WorkerEvent};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering::Relaxed},
    mpsc,
};
use store::{State, Store};

struct Qr {
    dark: Vec<bool>,
    width: usize,
}

pub struct AutoReply {
    pub(in crate::modules) base: ModuleBase,
    pub replyMessage: StringValue,
    pub replyPrefix: StringValue,
    pub comments: BooleanValue,
    pub messages: BooleanValue,
    pub useAI: BooleanValue,
    pub interval: NumberValue,
    session: Option<Session>,
    state: State,
    store: Store,
    qr: Option<Qr>,
    loginActive: bool,
    loginToken: Option<Arc<AtomicBool>>,
    loginReceiver: Option<mpsc::Receiver<LoginUpdate>>,
    workerToken: Option<Arc<AtomicBool>>,
    workerSender: Option<mpsc::Sender<WorkerConfig>>,
    workerReceiver: Option<mpsc::Receiver<WorkerEvent>>,
    workerConfig: WorkerConfig,
    status: String,
    error: bool,
    dirty: bool,
}

impl AutoReply {
    pub fn new() -> Self {
        let mut base = ModuleBase::new("AutoReply", Category::Web, false, None);
        let replyMessage =
            base.settings
                .register("AutoReplyMessage", "Fallback reply", StringValue::default());
        replyMessage.set("收到，感谢你的留言。");
        let replyPrefix =
            base.settings
                .register("AutoReplyPrefix", "Reply prefix", StringValue::default());
        replyPrefix.set("【Grass AI】");
        let comments = base.settings.register(
            "AutoReplyComments",
            "Reply to comments",
            BooleanValue::new(true),
        );
        let messages = base.settings.register(
            "AutoReplyMessages",
            "Reply to private messages",
            BooleanValue::new(true),
        );
        let useAI = base
            .settings
            .register("AutoReplyUseAI", "Use AI", BooleanValue::new(true));
        let interval = base.settings.register(
            "AutoReplyInterval",
            "Poll interval",
            NumberValue::new(30., 15.0..=300., 5., " s"),
        );
        let store = Store::new();
        let state = if cfg!(test) {
            State::default()
        } else {
            store.load()
        };
        let session = state.session.clone();
        let workerConfig = WorkerConfig {
            replyMessage: replyMessage.get(),
            replyPrefix: replyPrefix.get(),
            comments: comments.get(),
            messages: messages.get(),
            useAI: useAI.get(),
            ai: AiConfig::default(),
            intervalSeconds: interval.get().round().max(15.) as u64,
        };
        let status = session.as_ref().map_or_else(
            || "Sign in with Bilibili".into(),
            |session| format!("Signed in as {}", session.userName),
        );
        Self {
            base,
            replyMessage,
            replyPrefix,
            comments,
            messages,
            useAI,
            interval,
            session,
            state,
            store,
            qr: None,
            loginActive: false,
            loginToken: None,
            loginReceiver: None,
            workerToken: None,
            workerSender: None,
            workerReceiver: None,
            workerConfig,
            status,
            error: false,
            dirty: false,
        }
    }

    pub fn status(&self) -> &str {
        &self.status
    }

    pub fn logged_in(&self) -> bool {
        self.session.is_some()
    }

    pub fn login_active(&self) -> bool {
        self.loginActive
    }

    pub fn error(&self) -> bool {
        self.error
    }

    pub fn changed(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    pub fn qr(&self) -> Option<(&[bool], usize)> {
        self.qr.as_ref().map(|qr| (qr.dark.as_slice(), qr.width))
    }

    pub fn toggle_account(&mut self) {
        self.dirty = true;
        self.error = false;
        if self.session.is_some() {
            self.stop_worker();
            self.stop_login();
            self.session = None;
            self.state.session = None;
            self.store.clear();
            self.status = "Sign in with Bilibili".into();
        } else if self.loginActive {
            self.stop_login();
            self.status = "Sign in with Bilibili".into();
        } else {
            self.start_login();
        }
    }

    pub fn sync_config(&mut self, config: AiConfig) {
        let next = WorkerConfig {
            replyMessage: self.replyMessage.get(),
            replyPrefix: self.replyPrefix.get(),
            comments: self.comments.get(),
            messages: self.messages.get(),
            useAI: self.useAI.get(),
            ai: config,
            intervalSeconds: self.interval.get().round().max(15.) as u64,
        };
        if self.workerConfig == next {
            return;
        }
        self.workerConfig = next.clone();
        if let Some(sender) = &self.workerSender {
            let _ = sender.send(next);
        }
    }

    fn worker_config(&self) -> WorkerConfig {
        self.workerConfig.clone()
    }

    fn stop_login(&mut self) {
        if let Some(token) = self.loginToken.take() {
            token.store(false, Relaxed);
        }
        self.loginReceiver = None;
        self.qr = None;
        self.loginActive = false;
    }

    fn stop_worker(&mut self) {
        if let Some(token) = self.workerToken.take() {
            token.store(false, Relaxed);
        }
        self.workerSender = None;
        self.workerReceiver = None;
    }

    fn start_login(&mut self) {
        self.stop_login();
        self.error = false;
        #[cfg(test)]
        {
            self.status = "Bilibili login disabled in tests".into();
        }
        #[cfg(not(test))]
        {
            let token = Arc::new(AtomicBool::new(true));
            let (sender, receiver) = mpsc::channel();
            self.loginToken = Some(token.clone());
            self.loginReceiver = Some(receiver);
            self.loginActive = true;
            self.status = "Requesting Bilibili login QR code...".into();
            start_login_thread(token, sender);
        }
    }

    fn start_worker(&mut self) {
        self.stop_worker();
        let Some(session) = self.session.clone() else {
            return;
        };
        self.state.session = Some(session.clone());
        #[cfg(test)]
        {
            self.status = format!("Signed in as {}", session.userName);
        }
        #[cfg(not(test))]
        {
            let token = Arc::new(AtomicBool::new(true));
            let (sender, receiver) = spawn_worker(
                session,
                self.state.clone(),
                self.worker_config(),
                token.clone(),
            );
            self.workerToken = Some(token);
            self.workerSender = Some(sender);
            self.workerReceiver = Some(receiver);
            self.status = "Monitoring".into();
        }
        self.error = false;
        self.dirty = true;
    }

    fn on_tick(modules: &mut ModulesManager, _event: &mut ClientTick) -> u32 {
        let auto = &mut modules.autoReply;
        let mut changed = false;
        loop {
            let update = auto
                .loginReceiver
                .as_ref()
                .and_then(|receiver| receiver.try_recv().ok());
            let Some(update) = update else {
                break;
            };
            changed = true;
            match update {
                LoginUpdate::Qr { dark, width } => {
                    auto.qr = Some(Qr { dark, width });
                    auto.status = "Scan with the Bilibili app".into();
                }
                LoginUpdate::Status(status) => auto.status = status,
                LoginUpdate::Success(session) => {
                    auto.stop_login();
                    auto.session = Some(session.clone());
                    auto.state.session = Some(session.clone());
                    let _ = auto.store.save(&auto.state);
                    auto.start_worker();
                    auto.status = format!("Signed in as {}", session.userName);
                    auto.error = false;
                }
                LoginUpdate::Expired => {
                    auto.stop_login();
                    auto.status = "QR code expired. Click to refresh.".into();
                    auto.error = true;
                }
                LoginUpdate::Failed(message) => {
                    auto.stop_login();
                    auto.status = message;
                    auto.error = true;
                }
            }
        }
        loop {
            let event = auto
                .workerReceiver
                .as_ref()
                .and_then(|receiver| receiver.try_recv().ok());
            let Some(event) = event else {
                break;
            };
            changed = true;
            match event {
                WorkerEvent::Status { text, error } => {
                    auto.status = text;
                    auto.error = error;
                }
                WorkerEvent::State(state) => {
                    auto.state = state;
                    if auto.session.is_some() {
                        auto.state.session = auto.session.clone();
                    }
                    let _ = auto.store.save(&auto.state);
                }
                WorkerEvent::AuthExpired => {
                    auto.stop_worker();
                    auto.session = None;
                    auto.state.session = None;
                    let _ = auto.store.save(&auto.state);
                    auto.status = "Bilibili login expired. Click to sign in again.".into();
                    auto.error = true;
                }
            }
        }
        auto.dirty |= changed;
        if auto.loginActive {
            500
        } else if auto.session.is_some() {
            1000
        } else {
            u32::MAX
        }
    }
}

impl ModuleLifecycle for AutoReply {
    fn listeners(&self) -> Listeners {
        Listeners {
            tick: Some(Self::on_tick),
            ..Default::default()
        }
    }

    fn on_enable(&mut self) -> ModuleEvent {
        self.error = false;
        if self.session.is_none() && !cfg!(test) {
            self.state = self.store.load();
            self.session = self.state.session.clone();
        }
        if self.session.is_some() {
            self.start_worker();
        } else {
            self.start_login();
        }
        ModuleEvent::RedrawHud
    }

    fn on_disable(&mut self) -> ModuleEvent {
        self.stop_login();
        self.stop_worker();
        self.status = self.session.as_ref().map_or_else(
            || "Sign in with Bilibili".into(),
            |session| format!("Signed in as {}", session.userName),
        );
        self.dirty = true;
        ModuleEvent::RedrawHud
    }
}

#[cfg(test)]
mod tests;
