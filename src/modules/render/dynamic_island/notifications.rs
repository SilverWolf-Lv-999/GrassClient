use super::{
    cover,
    inbox::{Card, Event},
};
use crate::utility::sound_utility::media_thread;
use skia_safe::Image;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};
use windows::{
    Foundation::{DateTime, Size, TypedEventHandler},
    UI::Notifications::{
        KnownNotificationBindings,
        Management::{
            UserNotificationListener as Listener, UserNotificationListenerAccessStatus as Access,
        },
        NotificationKinds, UserNotification, UserNotificationChangedEventArgs,
        UserNotificationChangedKind,
    },
    Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
    },
    core::Result,
};

pub(super) struct Source {
    pub events: Receiver<Event>,
    _wake: Arc<Sender<u32>>,
}

#[cfg(test)]
impl super::DynamicIsLand {
    pub fn sample_notifications(&mut self, count: usize) {
        let (output, events) = mpsc::channel();
        self.noti.set(true);
        self.inbox.source = Some(Source {
            events,
            _wake: Arc::new(mpsc::channel().0),
        });
        output.send(Event::Access(true)).unwrap();
        for i in 0..count {
            output
                .send(Event::Message(Card {
                    title: format!("消息 {}", i + 1),
                    body: "项目构建已完成。".repeat((i % 4) + 1),
                    time: "12:30".into(),
                    icon: None,
                }))
                .unwrap();
        }
    }
}

pub(super) fn listen() -> Source {
    let (output, events) = mpsc::channel();
    let (wake, changes) = mpsc::channel();
    let source = Source {
        events,
        _wake: Arc::new(wake),
    };
    let weak = Arc::downgrade(&source._wake);
    let start = DateTime::now().ticks();
    media_thread("Grass-Notifications", move || {
        let access = || -> Result<Listener> {
            let listener = Listener::Current()?;
            let mut status = listener.GetAccessStatus()?;
            if status == Access::Unspecified {
                status = listener.RequestAccessAsync()?.join()?;
            }
            if status != Access::Allowed {
                return Err(windows::core::Error::from(
                    windows::Win32::Foundation::E_ACCESSDENIED,
                ));
            }
            Ok(listener)
        };
        let Ok(listener) = access() else {
            let _ = output.send(Event::Access(false));
            return;
        };
        let handler =
            TypedEventHandler::<Listener, UserNotificationChangedEventArgs>::new(move |_, args| {
                if let (Some(wake), Some(args)) = (weak.upgrade(), args.as_ref())
                    && args.ChangeKind()? == UserNotificationChangedKind::Added
                {
                    let _ = wake.send(args.UserNotificationId()?);
                }
                Ok(())
            });
        let token = listener.NotificationChanged(&handler).ok();
        let journal = std::env::var_os("LOCALAPPDATA").map(|dir| {
            PathBuf::from(dir).join("Microsoft/Windows/Notifications/wpndatabase.db-wal")
        });
        let stamp = || {
            let info = std::fs::metadata(journal.as_ref()?).ok()?;
            Some((info.modified().ok()?, info.len()))
        };
        let mut previous = stamp();
        let mut seen = HashSet::new();
        let mut icons = HashMap::new();
        let mut ready = None;
        let mut id = None;
        'worker: loop {
            let batch =
                if let Some(item) = id.take().and_then(|id| listener.GetNotification(id).ok()) {
                    Ok(vec![item])
                } else {
                    listener
                        .GetNotificationsAsync(NotificationKinds::Toast)
                        .and_then(|op| op.join())
                        .map(|list| list.into_iter().collect::<Vec<_>>())
                };
            let ok = batch.is_ok();
            if ready != Some(ok) {
                if output.send(Event::Access(ok)).is_err() {
                    break;
                }
                ready = Some(ok);
            }
            if let Ok(list) = batch {
                let cutoff = start.max(DateTime::now().ticks() - 150_000_000);
                seen.retain(|&(_, ticks)| ticks >= cutoff);
                let mut fresh = list
                    .into_iter()
                    .filter_map(|n| {
                        let ticks = n.CreationTime().ok()?.ticks();
                        if ticks < cutoff {
                            return None;
                        }
                        let key = (n.Id().ok()?, ticks);
                        (!seen.contains(&key)).then_some((key, n))
                    })
                    .collect::<Vec<_>>();
                fresh.sort_by_key(|((_, ticks), _)| *ticks);
                for (key, item) in fresh {
                    if let Ok(card) = read(&item, key.1, &mut icons) {
                        seen.insert(key);
                        if output.send(Event::Message(card)).is_err() {
                            break 'worker;
                        }
                    }
                }
            }
            let timeout = if !ok || token.is_none() && previous.is_none() {
                2
            } else {
                15
            };
            let next = Instant::now() + Duration::from_secs(timeout);
            loop {
                let remaining = next.saturating_duration_since(Instant::now());
                let wait = if token.is_some() {
                    remaining
                } else {
                    remaining.min(Duration::from_millis(150))
                };
                match changes.recv_timeout(wait) {
                    Ok(changed) => {
                        id = Some(changed);
                        break;
                    }
                    Err(RecvTimeoutError::Disconnected) => break 'worker,
                    Err(RecvTimeoutError::Timeout) => {}
                }
                if token.is_none() {
                    let current = stamp();
                    if current != previous {
                        previous = current;
                        break;
                    }
                }
                if Instant::now() >= next {
                    break;
                }
            }
        }
        if let Some(token) = token {
            let _ = listener.RemoveNotificationChanged(token);
        }
    });
    source
}

fn read(item: &UserNotification, ticks: i64, icons: &mut HashMap<String, Image>) -> Result<Card> {
    let binding = item
        .Notification()?
        .Visual()?
        .GetBinding(&KnownNotificationBindings::ToastGeneric()?)?;
    let mut text = binding.GetTextElements()?.into_iter().filter_map(|part| {
        let value = part.Text().ok()?.to_string_lossy();
        let line = value.split_whitespace().collect::<Vec<_>>().join(" ");
        (!line.is_empty()).then_some(line)
    });
    let app = item.AppInfo().ok();
    let display = app.as_ref().and_then(|a| a.DisplayInfo().ok());
    let name = display
        .as_ref()
        .and_then(|d| d.DisplayName().ok())
        .map(|s| s.to_string_lossy())
        .unwrap_or_else(|| "Windows".into());
    let first = text.next();
    let body = text.collect::<Vec<_>>().join("  ");
    let (title, body) = if body.is_empty() {
        (name, first.unwrap_or_default())
    } else {
        (first.unwrap_or(name), body)
    };
    let icon = app.and_then(|app| {
        let id = app.AppUserModelId().ok()?.to_string_lossy();
        if let Some(icon) = icons.get(&id) {
            return Some(icon.clone());
        }
        let image = display
            .and_then(|info| {
                info.GetLogo(Size {
                    Width: 96.,
                    Height: 96.,
                })
                .ok()
            })
            .and_then(|logo| cover::thumbnail(logo.into()))
            .or_else(|| shell_icon(&id))?;
        if icons.len() >= 32 {
            icons.clear();
        }
        icons.insert(id, image.clone());
        Some(image)
    });
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    unsafe {
        FileTimeToSystemTime(&file, &mut utc)?;
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut local)?;
    }
    Ok(Card {
        title,
        body,
        time: format!("{:02}:{:02}", local.wHour, local.wMinute),
        icon,
    })
}

fn shell_icon(id: &str) -> Option<Image> {
    use windows::{
        Win32::{
            Foundation::SIZE,
            Graphics::Gdi::*,
            UI::Shell::{
                IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY,
                SIIGBF_SCALEUP,
            },
        },
        core::HSTRING,
    };
    unsafe {
        let path = HSTRING::from(format!("shell:AppsFolder\\{id}"));
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&path, None).ok()?;
        let bitmap = item
            .GetImage(SIZE { cx: 96, cy: 96 }, SIIGBF_ICONONLY | SIIGBF_SCALEUP)
            .ok()?;
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = 96;
        info.bmiHeader.biHeight = -96;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut pixels = vec![0u8; 96 * 96 * 4];
        let dc = GetDC(None);
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            96,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        let _ = DeleteObject(bitmap.into());
        if lines <= 0 || !pixels.chunks_exact(4).any(|pixel| pixel[3] != 0) {
            return None;
        }
        skia_safe::images::raster_from_data(
            &skia_safe::ImageInfo::new_n32_premul((96, 96), None),
            skia_safe::Data::new_copy(&pixels),
            96 * 4,
        )
    }
}
