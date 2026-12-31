use super::{policies::Policies, profile::Preferences};
use anyhow::{Result, bail};
use notify::{RecursiveMode, Watcher};
use std::{
    collections::{HashMap, HashSet},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
        mpsc,
    },
    thread::{self, JoinHandle},
};
use windows::Win32::{
    Foundation::{HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::Threading::{
        CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
    },
};
use winreg::RegKey;

#[derive(Default)]
pub(super) struct Stats {
    pub restored: AtomicUsize,
    pub limited: AtomicBool,
    pub dirty: AtomicBool,
}

impl Stats {
    fn record(&self, result: Result<bool>) {
        match result {
            Ok(false) => return,
            Ok(true) => {
                self.restored.fetch_add(1, Relaxed);
            }
            Err(_) => self.limited.store(true, Relaxed),
        }
        self.dirty.store(true, Relaxed);
    }
}

pub(super) struct Monitor {
    stop: Arc<OwnedHandle>,
    worker: Option<JoinHandle<()>>,
    pub stats: Arc<Stats>,
    pub count: usize,
}

fn signal() -> Result<Arc<OwnedHandle>> {
    Ok(Arc::new(unsafe {
        OwnedHandle::from_raw_handle(CreateEventW(None, false, false, None)?.0)
    }))
}

impl Monitor {
    pub fn start(root: RegKey, profiles: HashSet<PathBuf>) -> Result<Self> {
        let stop = signal()?;
        let stats = Arc::new(Stats::default());
        let mut monitor = Self {
            count: profiles.len(),
            stop: stop.clone(),
            stats: stats.clone(),
            worker: None,
        };
        let (tx, rx) = mpsc::sync_channel(1);
        monitor.worker = Some(
            thread::Builder::new()
                .name("Grass-WebProtect".into())
                .spawn(move || {
                    let result = Self::run(root, profiles, &stop, &stats, &tx);
                    if let Err(error) = result {
                        stats.limited.store(true, Relaxed);
                        stats.dirty.store(true, Relaxed);
                        let _ = tx.send(Err(error));
                    }
                })?,
        );
        rx.recv()??;
        Ok(monitor)
    }

    fn run(
        root: RegKey,
        profiles: HashSet<PathBuf>,
        stop: &OwnedHandle,
        stats: &Arc<Stats>,
        ready: &mpsc::SyncSender<Result<()>>,
    ) -> Result<()> {
        let registry = signal()?;
        let files = signal()?;
        let handles = [
            HANDLE(stop.as_raw_handle()),
            HANDLE(registry.as_raw_handle()),
            HANDLE(files.as_raw_handle()),
        ];
        let mut policies = Policies::new(root, handles[1])?;
        let pending = Arc::new(Mutex::new(HashSet::new()));
        let queue = pending.clone();
        let errors = stats.clone();
        let wake = files.clone();
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                let Ok(event) = event else {
                    errors.limited.store(true, Relaxed);
                    errors.dirty.store(true, Relaxed);
                    return;
                };
                let mut paths = queue.lock().unwrap();
                for path in event.paths {
                    if let Some(name) = path.file_name()
                        && let Some(filename) = ["Preferences", "Secure Preferences"]
                            .into_iter()
                            .find(|file| name.eq_ignore_ascii_case(file))
                    {
                        paths.insert(path.with_file_name(filename));
                    }
                }
                if !paths.is_empty() {
                    unsafe {
                        let _ = SetEvent(HANDLE(wake.as_raw_handle()));
                    }
                }
            })?;
        let mut originals = HashMap::new();
        for profile in profiles {
            watcher.watch(&profile, RecursiveMode::NonRecursive)?;
            for name in ["Preferences", "Secure Preferences"] {
                let path = profile.join(name);
                originals.insert(path.clone(), Preferences::capture(&path)?);
            }
        }
        ready.send(Ok(()))?;
        loop {
            let event = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
            match event.0 {
                0 => return Ok(()),
                1 => {
                    policies.arm(handles[1])?;
                    stats.record(policies.restore().map_err(Into::into));
                }
                2 => {
                    if unsafe { WaitForSingleObject(handles[0], 70) } != WAIT_TIMEOUT {
                        return Ok(());
                    }
                    let paths = std::mem::take(&mut *pending.lock().unwrap());
                    for path in paths {
                        if let Some(settings) = originals.get(&path) {
                            let mut result = settings.restore(&path);
                            for delay in [100, 300] {
                                if result.is_ok() {
                                    break;
                                }
                                if unsafe { WaitForSingleObject(handles[0], delay) }
                                    == WAIT_OBJECT_0
                                {
                                    return Ok(());
                                }
                                result = settings.restore(&path);
                            }
                            stats.record(result);
                        }
                    }
                }
                _ => bail!("Windows notification wait failed"),
            }
        }
    }

    pub fn stopped(&self) -> bool {
        self.worker.as_ref().is_none_or(JoinHandle::is_finished)
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            unsafe {
                let _ = SetEvent(HANDLE(self.stop.as_raw_handle()));
            }
            let _ = worker.join();
        }
    }
}
