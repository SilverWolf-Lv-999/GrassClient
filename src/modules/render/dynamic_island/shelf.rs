use super::DynamicIsLand;
use crate::utility::{
    animation_utility::Pager,
    drawing_utility::{Drawing, blend, ink, shell_icon},
    sound_utility::media_thread,
};
use skia_safe::{FilterMode, Image, Point, Rect, TextBlob};
use std::{
    cell::OnceCell,
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock, Weak,
        mpsc::{self, Sender},
    },
};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::WindowsAndMessaging::{PostThreadMessageW, WM_NULL},
};

const COLUMNS: usize = 5;

struct File {
    path: PathBuf,
    label: OnceCell<Option<TextBlob>>,
    icon: Arc<OnceLock<Option<Image>>>,
    requested: bool,
    ready: bool,
}

type IconRequest = (PathBuf, Weak<OnceLock<Option<Image>>>);

#[derive(Default)]
pub(super) struct Shelf {
    files: Vec<File>,
    icons: Option<Sender<IconRequest>>,
    pub scroll: Pager,
    pub highlight: Pager,
    pub hover: Pager,
    pub dragging: bool,
    over: bool,
    pressed: Option<PathBuf>,
}

impl DynamicIsLand {
    pub fn file_drag(&mut self, dragging: bool, over: bool, paths: Vec<PathBuf>) {
        if (self.shelf.dragging, self.shelf.over) == (dragging, over) && paths.is_empty() {
            return;
        }
        if dragging || !paths.is_empty() {
            self.expandedUntil = None;
            self.pages.wheel = 0;
            self.select_page(1);
        }
        let shelf = &mut self.shelf;
        if !paths.is_empty() {
            let mut known: HashSet<_> = shelf.files.iter().map(|file| file.path.clone()).collect();
            let incoming = paths
                .into_iter()
                .filter(|path| known.insert(path.clone()))
                .map(|path| File {
                    path,
                    label: Default::default(),
                    icon: Default::default(),
                    requested: false,
                    ready: false,
                });
            shelf.files.splice(0..0, incoming);
            shelf.scroll.settle(0);
        }
        shelf.dragging = dragging;
        shelf.over = over;
        shelf.highlight.index = usize::from(dragging) + usize::from(over);
        self.dirty = true;
    }

    pub fn take_drag_file(&mut self) -> Option<PathBuf> {
        self.shelf.pressed.take()
    }

    pub fn forget_file(&mut self, path: &Path) {
        if let Some(index) = self.shelf.files.iter().position(|file| file.path == path) {
            self.shelf.remove(index);
            self.dirty = true;
        }
    }
}

impl Shelf {
    pub fn update_icons(&mut self) -> bool {
        let mut changed = false;
        for file in self
            .files
            .iter_mut()
            .skip(self.scroll.index * COLUMNS)
            .take(COLUMNS)
        {
            if !file.requested {
                let sender = self.icons.get_or_insert_with(|| {
                    let (tx, rx) = mpsc::channel::<IconRequest>();
                    let thread = unsafe { GetCurrentThreadId() };
                    media_thread("Grass-FileIcons", move || {
                        for (path, icon) in rx {
                            if let Some(icon) = icon.upgrade() {
                                let _ = icon.set(shell_icon(path.as_os_str()));
                                unsafe {
                                    let _ =
                                        PostThreadMessageW(thread, WM_NULL, WPARAM(0), LPARAM(0));
                                }
                            }
                        }
                    });
                    tx
                });
                file.requested = true;
                let _ = sender.send((file.path.clone(), Arc::downgrade(&file.icon)));
            }
            if !file.ready && file.icon.get().is_some() {
                file.ready = true;
                changed = true;
            }
        }
        changed
    }

    pub fn scroll_files(&mut self, delta: i32) -> bool {
        if self.files.len() <= COLUMNS || self.dragging {
            return false;
        }
        self.scroll
            .scroll(delta, self.files.len().div_ceil(COLUMNS));
        true
    }

    fn remove(&mut self, index: usize) {
        self.files.remove(index);
        let last = self.files.len().saturating_sub(1) / COLUMNS;
        self.scroll.index = self.scroll.index.min(last);
    }

    fn center(&self, index: usize) -> Point {
        let page = index / COLUMNS;
        let count = (self.files.len() - page * COLUMNS).min(COLUMNS);
        let x = 276. + (index as f32 % COLUMNS as f32 - (count - 1) as f32 * 0.5) * 86.;
        Point::new(x, 82. + (page as f32 - self.scroll.visual_position()) * 88.)
    }

    pub fn click(&mut self, point: Point) -> bool {
        if self.dragging || !(40.0..128.).contains(&point.y) {
            return false;
        }
        let start = self.scroll.index * COLUMNS;
        for i in start..(start + COLUMNS).min(self.files.len()) {
            let p = point - self.center(i);
            if p.x.abs() <= 41. && p.y.abs() <= 41. {
                if (p - Point::new(30., -27.)).length() <= 11. {
                    self.remove(i);
                } else {
                    self.pressed = Some(self.files[i].path.clone());
                }
                return true;
            }
        }
        false
    }

    pub fn draw(&self, d: &Drawing, title: &str, accent: u32) {
        let canvas = d.canvas;
        let color = blend(
            0xfff5f5fa,
            accent,
            (self.highlight.visual_position() - 1.).clamp(0., 1.),
        );
        if self.files.is_empty() {
            let x = 276.;
            d.line((x, 33.), (x, 55.), 2.8, accent);
            for sign in [-1., 1.] {
                d.line((x, 55.), (x + sign * 8., 47.), 2.8, accent);
                d.line((x + sign * 20., 55.), (x + sign * 20., 64.), 2.8, color);
            }
            d.line((x - 20., 64.), (x + 20., 64.), 2.8, color);
            d.text(
                if self.over {
                    "松开即可暂存"
                } else {
                    title
                },
                x,
                87.,
                17.,
                color,
                0.5,
            );
            d.text(
                "拖入文件或文件夹，原件保留在原处",
                x,
                111.,
                13.,
                0xffa8a8b5,
                0.5,
            );
            return;
        }
        let count = self.files.len();
        d.text(title, 78., 28., 15., color, 0.);
        d.text(&count.to_string(), 165., 28., 14., accent, 0.);
        let hint = if self.over {
            "松开即可添加"
        } else if count > COLUMNS {
            "滚轮翻页 · 拖出使用"
        } else {
            "拖出使用"
        };
        d.text(hint, 474., 28., 12., 0xffaeafba, 1.);
        canvas.save();
        canvas.clip_rect(Rect::from_xywh(60., 40., 432., 88.), None, false);
        let start = self.scroll.position.floor() as usize * COLUMNS;
        let end = (self.scroll.position.ceil() as usize + 1) * COLUMNS;
        for i in start..end.min(count) {
            let file = &self.files[i];
            let Point { x, y } = self.center(i);
            if let Some(Some(image)) = file.icon.get() {
                canvas.draw_image_rect_with_sampling_options(
                    image,
                    None,
                    Rect::from_xywh(x - 23., y - 31., 46., 46.),
                    FilterMode::Linear,
                    &ink(0xffffffff),
                );
            } else {
                d.icon("\u{e7c3}", x, y - 8., 34., 0xffceced9);
            }
            d.icon("\u{e711}", x + 30., y - 27., 9., 0xff999ba7);
            if let Some(blob) = file.label.get_or_init(|| {
                let name = file
                    .path
                    .file_name()
                    .unwrap_or(file.path.as_os_str())
                    .to_string_lossy();
                d.fonts.fit_line(&name, 12.5, 78., true).0
            }) {
                canvas.draw_text_blob(
                    blob,
                    (x - blob.bounds().center_x(), y + 34.),
                    &ink(0xffeaeaf0),
                );
            }
        }
        canvas.restore();
        if count > COLUMNS {
            d.text(
                &format!("{} / {}", self.scroll.index + 1, count.div_ceil(COLUMNS)),
                474.,
                138.,
                11.,
                0xffa8a8b5,
                1.,
            );
        }
    }
}
