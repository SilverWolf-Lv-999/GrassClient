mod capture;

use crate::common::value::ModeValue;
use crate::modules::events::Listeners;
use crate::modules::{Category, ModuleBase, ModuleEvent, ModuleLifecycle};
use crate::utility::drawing_utility::{Drawing, blend, ink};
use capture::{CaptureRequest, CaptureResult, RawImage, WindowEntry};
use skia_safe::{
    BlurStyle, Color4f, Data, FilterMode, Image, ImageInfo, MaskFilter, Matrix, Paint, Point,
    RRect, Rect, paint,
};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::mpsc::{Receiver, Sender},
    time::{Duration, Instant},
};

pub(crate) const MARGIN: f32 = 12.;
pub(crate) const OPEN_WIDTH: f32 = 204.;
const CARD_INSET: f32 = 16.;
const TOP_INSET: f32 = 6.;
const BOTTOM_INSET: f32 = 24.;
const MAX_CARD_WIDTH: f32 = 182.;
const MAX_CARD_HEIGHT: f32 = 126.;
const DEFAULT_ASPECT: f32 = 1.45;
const OPEN_GAP: f32 = 30.;
const REST_GAP: f32 = 22.;
const REST_SCALE: f32 = 0.88;
const ICON_SIZE: f32 = 46.;
const RADIUS: f32 = 11.;
pub(crate) const HOVER_POP: f32 = 1.035;
const MAX_CARDS: usize = 7;
const SCAN_INTERVAL: Duration = Duration::from_millis(240);
const CAPTURE_INTERVAL: Duration = Duration::from_millis(3000);

#[derive(Clone, Debug)]
pub(crate) struct StageLayout {
    pub(crate) width: f32,
    pub(crate) height: f32,
    eased: f32,
    pub(crate) card_radius: f32,
    pub(crate) cards: Vec<Rect>,
}

struct Preview {
    image: Image,
    captured_at: Instant,
}

#[allow(non_snake_case)]
pub struct StageManage {
    pub(in crate::modules) base: ModuleBase,
    pub(crate) direction: ModeValue,
    windows: Vec<WindowEntry>,
    previews: HashMap<isize, Preview>,
    icons: HashMap<PathBuf, Option<Image>>,
    icon_loading: HashSet<PathBuf>,
    requested: HashMap<isize, Instant>,
    jobs: Option<Sender<CaptureRequest>>,
    results: Option<Receiver<CaptureResult>>,
    in_flight: usize,
    pointer: Option<Point>,
    expansion: f32,
    last_frame: Option<Instant>,
    last_scan: Option<Instant>,
    last_direction: &'static str,
    viewport_height: f32,
    dirty: bool,
}

impl StageManage {
    pub(crate) const MARGIN: f32 = MARGIN;
    pub(crate) const OPEN_WIDTH: f32 = OPEN_WIDTH;
    pub(crate) const HOVER_POP: f32 = HOVER_POP;

    pub fn new() -> Self {
        let mut base = ModuleBase::new("StageManage", Category::App, false, None);
        let direction = base.settings.register(
            "StageManageDirection",
            "direction",
            ModeValue::new(&["left", "right"]),
        );
        Self {
            base,
            direction,
            windows: Vec::new(),
            previews: HashMap::new(),
            icons: HashMap::new(),
            icon_loading: HashSet::new(),
            requested: HashMap::new(),
            jobs: None,
            results: None,
            in_flight: 0,
            pointer: None,
            expansion: 0.,
            last_frame: None,
            last_scan: None,
            last_direction: "left",
            viewport_height: 1080.,
            dirty: true,
        }
    }

    fn ensure_worker(&mut self) {
        if self.jobs.is_none() {
            let (jobs, results) = capture::start_worker();
            self.jobs = Some(jobs);
            self.results = Some(results);
            self.in_flight = 0;
            self.last_scan = None;
        }
    }

    pub(crate) fn set_viewport_height(&mut self, height: f32) {
        if height.is_finite() && height > 0. && (height - self.viewport_height).abs() > 0.5 {
            self.viewport_height = height;
            self.last_scan = None;
            self.dirty = true;
        }
    }

    pub(crate) fn set_pointer(&mut self, point: Option<Point>) {
        if self.pointer != point {
            self.pointer = point;
            self.dirty = true;
        }
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub(crate) fn mark_clean(&mut self) {
        self.dirty = false;
    }

    fn card_capacity(&self) -> usize {
        MAX_CARDS.min(max_cards_for_height(self.viewport_height))
    }

    fn open_card_count(&self) -> usize {
        self.windows.len().min(self.card_capacity())
    }

    fn window_aspect(&self, index: usize) -> f32 {
        let Some(window) = self.windows.get(index) else {
            return DEFAULT_ASPECT;
        };
        window.aspect.clamp(1.0, 1.85)
    }

    #[cfg(test)]
    fn layout_for_height(
        &self,
        viewport_height: f32,
        count: usize,
        expansion: f32,
    ) -> Option<StageLayout> {
        let aspects = vec![DEFAULT_ASPECT; count];
        self.layout_for_aspects(viewport_height, &aspects, expansion)
    }

    fn layout_for_aspects(
        &self,
        viewport_height: f32,
        aspects: &[f32],
        expansion: f32,
    ) -> Option<StageLayout> {
        let visible = aspects
            .len()
            .min(MAX_CARDS)
            .min(max_cards_for_height(viewport_height));
        if visible == 0 {
            return None;
        }
        let progress = expansion.clamp(0., 1.);
        let eased = progress * progress * (3. - 2. * progress);
        let mix = |from: f32, to: f32| from + (to - from) * eased;
        let scale = mix(REST_SCALE, 1.);
        let gap = mix(REST_GAP, OPEN_GAP);
        let mut sizes = Vec::with_capacity(visible);
        for index in 0..visible {
            let aspect = aspects[index].clamp(1.0, 1.85);
            let open_height = MAX_CARD_HEIGHT.min(MAX_CARD_WIDTH / aspect);
            let open_width = open_height * aspect;
            sizes.push((open_width * scale, open_height * scale));
        }
        let max_width = sizes.iter().map(|&(width, _)| width).fold(0., f32::max);
        let width = max_width + CARD_INSET + 6.;
        let right = self.direction.get() == "right";
        let mut cards = Vec::with_capacity(visible);
        let mut top = TOP_INSET;
        for &(card_width, card_height) in &sizes {
            let left = if right {
                width - CARD_INSET - card_width
            } else {
                CARD_INSET
            };
            cards.push(Rect::from_xywh(left, top, card_width, card_height));
            top += card_height + gap;
        }
        let height = top - gap + BOTTOM_INSET;
        Some(StageLayout {
            width,
            height,
            eased,
            card_radius: mix(8., RADIUS),
            cards,
        })
    }

    pub(crate) fn layout(&self) -> Option<StageLayout> {
        let aspects: Vec<f32> = (0..self.windows.len())
            .map(|index| self.window_aspect(index))
            .collect();
        self.layout_for_aspects(self.viewport_height, &aspects, self.expansion)
    }

    pub(crate) fn hovered_card(&self, layout: &StageLayout) -> Option<usize> {
        self.pointer.and_then(|point| card_at(layout, point))
    }

    pub(crate) fn window_handles(&self, limit: usize) -> Vec<isize> {
        self.windows
            .iter()
            .take(limit)
            .map(|window| window.hwnd.0 as isize)
            .collect()
    }

    pub(crate) fn click(&mut self, point: Point) {
        let Some(layout) = self.layout() else {
            return;
        };
        let Some(index) = card_at(&layout, point) else {
            return;
        };
        let Some(window) = self.windows.get(index) else {
            return;
        };
        let hwnd = window.hwnd;
        capture::activate_window(hwnd);
        self.scan(Instant::now());
        self.dirty = true;
    }

    fn advance_expansion(&mut self, now: Instant, target: f32) -> bool {
        let dt = self
            .last_frame
            .map(|last| now.saturating_duration_since(last).as_secs_f32().min(0.05))
            .unwrap_or(1. / 60.);
        self.last_frame = Some(now);
        if (self.expansion - target).abs() < 0.002 {
            self.expansion = target;
            return false;
        }
        let factor = 1. - (-16. * dt).exp();
        self.expansion += (target - self.expansion) * factor;
        if (self.expansion - target).abs() < 0.002 {
            self.expansion = target;
        }
        true
    }

    fn tick(&mut self, now: Instant) -> u32 {
        if self.direction.get() != self.last_direction {
            self.last_direction = self.direction.get();
            self.pointer = None;
            self.expansion = 0.;
            self.last_frame = None;
            self.last_scan = None;
            self.dirty = true;
        }
        let target = if self.pointer.is_some() { 1. } else { 0. };
        let moving = self.advance_expansion(now, target);
        if moving {
            self.dirty = true;
        }
        if self
            .last_scan
            .is_none_or(|last| now.saturating_duration_since(last) >= SCAN_INTERVAL)
        {
            self.scan(now);
        }
        self.drain(now);
        self.request_captures(now);
        if moving || self.in_flight > 0 {
            16
        } else {
            200
        }
    }

    fn scan(&mut self, now: Instant) {
        self.ensure_worker();
        let entries = capture::background_windows(self.card_capacity());
        if !same_windows(&self.windows, &entries) {
            let live: HashSet<isize> = entries
                .iter()
                .map(|window| window.hwnd.0 as isize)
                .collect();
            self.previews.retain(|id, _| live.contains(id));
            self.requested.retain(|id, _| live.contains(id));
            self.windows = entries;
            self.dirty = true;
        }
        let Some(jobs) = self.jobs.clone() else {
            self.last_scan = Some(now);
            return;
        };
        let pending_icons: Vec<PathBuf> = self
            .windows
            .iter()
            .filter_map(|window| window.process.clone())
            .filter(|path| !self.icons.contains_key(path) && !self.icon_loading.contains(path))
            .collect();
        for path in pending_icons {
            self.icon_loading.insert(path.clone());
            if jobs
                .send(CaptureRequest::Icon { path: path.clone() })
                .is_ok()
            {
                self.in_flight += 1;
            } else {
                self.icon_loading.remove(&path);
                self.icon_loading.clear();
                self.jobs = None;
                self.results = None;
                self.in_flight = 0;
                break;
            }
        }
        self.last_scan = Some(now);
    }

    fn request_captures(&mut self, now: Instant) {
        let Some(jobs) = self.jobs.clone() else {
            return;
        };
        for window in self.windows.iter().take(self.open_card_count()) {
            let id = window.hwnd.0 as isize;
            let fresh = self.previews.get(&id).is_some_and(|preview| {
                now.saturating_duration_since(preview.captured_at) < CAPTURE_INTERVAL
            });
            let pending = self.requested.get(&id).is_some_and(|requested| {
                now.saturating_duration_since(*requested) < CAPTURE_INTERVAL
            });
            if fresh || pending {
                continue;
            }
            self.requested.insert(id, now);
            if jobs
                .send(CaptureRequest::Thumbnail {
                    hwnd: window.hwnd.0 as isize,
                    requested_at: now,
                })
                .is_ok()
            {
                self.in_flight += 1;
            } else {
                self.requested.remove(&id);
                self.jobs = None;
                self.results = None;
                self.in_flight = 0;
                break;
            }
        }
    }

    fn drain(&mut self, now: Instant) {
        let mut disconnected = false;
        let Some(results) = self.results.take() else {
            return;
        };
        loop {
            match results.try_recv() {
                Ok(result) => {
                    self.in_flight = self.in_flight.saturating_sub(1);
                    self.apply(result);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if disconnected {
            self.jobs = None;
            self.icon_loading.clear();
            self.in_flight = 0;
            self.last_scan = Some(now);
        } else {
            self.results = Some(results);
        }
    }

    fn apply(&mut self, result: CaptureResult) {
        match result {
            CaptureResult::Thumbnail {
                hwnd,
                requested_at,
                image,
            } => {
                let id = hwnd;
                let Some(image) = image.and_then(raster_thumbnail) else {
                    return;
                };
                if self
                    .previews
                    .get(&id)
                    .is_some_and(|preview| preview.captured_at > requested_at)
                {
                    return;
                }
                self.previews.insert(
                    id,
                    Preview {
                        image,
                        captured_at: requested_at,
                    },
                );
                self.dirty = true;
            }
            CaptureResult::Icon { path, png } => {
                self.icon_loading.remove(&path);
                let image = png.and_then(|bytes| Image::from_encoded(Data::new_copy(&bytes)));
                self.icons.insert(path, image);
                self.dirty = true;
            }
        }
    }

    pub(crate) fn draw_stage(
        &self,
        d: &Drawing,
        layout: &StageLayout,
        hovered: Option<usize>,
        dwm_thumbnails: &[bool],
    ) {
        let canvas = d.canvas;
        let eased = layout.eased;
        let right = self.direction.get() == "right";
        let icon_base = ICON_SIZE * (0.9 + 0.1 * eased);
        for (index, card) in layout.cards.iter().enumerate() {
            let Some(window) = self.windows.get(index) else {
                break;
            };
            let is_hovered = hovered == Some(index);
            let has_thumbnail = dwm_thumbnails.get(index).copied().unwrap_or(false);
            let pop = if is_hovered { HOVER_POP } else { 1. };
            let mut transform = Matrix::new_all(pop, 0., 0., 0., pop, 0., 0., 0., 1.);
            transform.pre_translate((-card.center_x(), -card.center_y()));
            transform.post_translate((card.center_x(), card.center_y()));
            let offset_x = 15. + (12. - 15.) * eased;
            let offset_y = 10. + (12. - 10.) * eased;
            let anchor = Point::new(
                if right {
                    card.right - offset_x
                } else {
                    card.left + offset_x
                },
                card.bottom - offset_y,
            );
            let badge_center = transform.map_point(anchor);

            canvas.save();
            canvas.concat(&transform);
            let rounded = RRect::new_rect_xy(*card, layout.card_radius, layout.card_radius);
            let mut shadow = ink(if is_hovered { 0x8c000000 } else { 0x59000000 });
            shadow.set_mask_filter(MaskFilter::blur(
                BlurStyle::Normal,
                if is_hovered { 15. } else { 11. },
                true,
            ));
            if has_thumbnail {
                canvas.save();
                canvas.clip_rrect(rounded, Some(skia_safe::ClipOp::Difference), true);
                canvas.draw_round_rect(
                    card.with_outset((2., 2.)).with_offset((0., 5.)),
                    layout.card_radius,
                    layout.card_radius,
                    &shadow,
                );
                canvas.restore();
            } else {
                canvas.draw_round_rect(
                    card.with_outset((2., 2.)).with_offset((0., 5.)),
                    layout.card_radius,
                    layout.card_radius,
                    &shadow,
                );
                canvas.save();
                canvas.clip_rrect(rounded, None, true);
                d.gradient(
                    *card,
                    layout.card_radius,
                    true,
                    &[Color4f::from(0xff2d3345), Color4f::from(0xff1c202c)],
                );
                if let Some(preview) = self.previews.get(&(window.hwnd.0 as isize)) {
                    let (source, destination) = cover_rect(&preview.image, *card);
                    canvas.draw_image_rect_with_sampling_options(
                        &preview.image,
                        Some((&source, skia_safe::canvas::SrcRectConstraint::Fast)),
                        destination,
                        FilterMode::Linear,
                        &Paint::default(),
                    );
                }
                canvas.restore();
            }

            let mut edge = ink(if is_hovered {
                0xf2ffffff
            } else {
                blend(0x2effffff, 0x20ffffff, eased)
            });
            edge.set_style(paint::Style::Stroke)
                .set_stroke_width(if is_hovered { 1.6 } else { 1. });
            canvas.draw_rrect(rounded, &edge);
            canvas.restore();

            let diameter = icon_base * if is_hovered { HOVER_POP } else { 1. };
            let radius = diameter * 0.5;
            let badge = Rect::from_xywh(
                badge_center.x - radius,
                badge_center.y - radius,
                diameter,
                diameter,
            );
            let mut badge_shadow = ink(0x66000000);
            badge_shadow.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, 6., true));
            canvas.draw_round_rect(
                badge.with_outset((2., 2.)).with_offset((0., 3.)),
                radius * 0.5,
                radius * 0.5,
                &badge_shadow,
            );
            let icon = window
                .process
                .as_ref()
                .and_then(|path| self.icons.get(path))
                .and_then(Option::as_ref);
            if let Some(icon) = icon {
                canvas.draw_image_rect_with_sampling_options(
                    icon,
                    None,
                    badge,
                    FilterMode::Linear,
                    &Paint::default(),
                );
            } else {
                d.round(badge, diameter * 0.25, 0xffffffff);
                let initial = window
                    .title
                    .chars()
                    .next()
                    .unwrap_or(' ')
                    .to_uppercase()
                    .next()
                    .unwrap_or(' ');
                d.text(
                    &initial.to_string(),
                    badge_center.x,
                    badge_center.y + 0.5,
                    diameter * 0.46,
                    0xff272b35,
                    0.5,
                );
            }
        }
    }

    #[cfg(test)]
    fn card_at(&self, layout: &StageLayout, point: Point) -> Option<usize> {
        card_at(layout, point)
    }
}

impl Default for StageManage {
    fn default() -> Self {
        Self::new()
    }
}

impl ModuleLifecycle for StageManage {
    fn listeners(&self) -> Listeners {
        Listeners {
            tick: Some(|modules, event| modules.stageManage.tick(event.now)),
            ..Default::default()
        }
    }

    fn on_enable(&mut self) -> ModuleEvent {
        self.ensure_worker();
        self.pointer = None;
        self.expansion = 0.;
        self.last_frame = None;
        self.last_scan = None;
        self.last_direction = self.direction.get();
        self.dirty = true;
        ModuleEvent::RedrawHud
    }

    fn on_disable(&mut self) -> ModuleEvent {
        self.pointer = None;
        self.expansion = 0.;
        self.last_frame = None;
        self.last_scan = None;
        self.dirty = false;
        ModuleEvent::RedrawHud
    }
}

#[cfg(test)]
pub(super) fn panel_left(screen_width: f32, panel_width: f32, right: bool) -> f32 {
    if right {
        screen_width - MARGIN - panel_width
    } else {
        MARGIN
    }
}

fn max_cards_for_height(viewport_height: f32) -> usize {
    let available = (viewport_height - MARGIN * 2.).max(0.);
    ((available - TOP_INSET - BOTTOM_INSET + OPEN_GAP) / (MAX_CARD_HEIGHT + OPEN_GAP))
        .floor()
        .max(0.) as usize
}

fn card_at(layout: &StageLayout, point: Point) -> Option<usize> {
    layout.cards.iter().position(|card| {
        point.x >= card.left
            && point.x <= card.right
            && point.y >= card.top
            && point.y <= card.bottom
    })
}

fn same_windows(left: &[WindowEntry], right: &[WindowEntry]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(a, b)| a.hwnd == b.hwnd && a.title == b.title && a.process == b.process)
}

fn raster_thumbnail(raw: RawImage) -> Option<Image> {
    if raw.width <= 0 || raw.height <= 0 {
        return None;
    }
    let expected = raw.width as usize * raw.height as usize * 4;
    if raw.pixels.len() != expected {
        return None;
    }
    let info = ImageInfo::new_n32_premul((raw.width, raw.height), None);
    skia_safe::images::raster_from_data(&info, Data::new_copy(&raw.pixels), raw.width as usize * 4)
}

fn cover_rect(image: &Image, destination: Rect) -> (Rect, Rect) {
    let (source_width, source_height) = (image.width() as f32, image.height() as f32);
    let source_ratio = source_width / source_height.max(1.);
    let target_ratio = destination.width() / destination.height().max(1.);
    let source = if source_ratio > target_ratio {
        let width = source_height * target_ratio;
        Rect::from_xywh((source_width - width) * 0.5, 0., width, source_height)
    } else {
        let height = source_width / target_ratio;
        Rect::from_xywh(0., (source_height - height) * 0.5, source_width, height)
    };
    (source, destination)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::value::Value;
    use crate::utility::drawing_utility::Fonts;
    use skia_safe::EncodedImageFormat;
    use windows::Win32::Foundation::HWND;

    #[test]
    fn direction_is_a_mode_setting_with_left_and_right() {
        let stage = StageManage::new();
        let Some(Value::Mode(mode)) = stage.base.settings.get("StageManageDirection") else {
            panic!("direction mode was not registered");
        };
        assert_eq!(mode.options, ["left", "right"]);
        assert_eq!(stage.direction.get(), "left");
        assert!(stage.direction.set("right"));
        assert_eq!(stage.direction.get(), "right");
        assert!(!stage.direction.set("middle"));
        assert_eq!(
            stage
                .base
                .settings
                .iter()
                .find(|setting| setting.name == "direction")
                .map(|setting| setting.key),
            Some("StageManageDirection")
        );
    }

    #[test]
    fn layout_fits_the_visible_area_when_expanded() {
        let stage = StageManage::new();
        let aspects = [1.0, 1.25, 1.6, 1.45, 1.2, 1.8];
        let collapsed = stage.layout_for_aspects(560., &aspects, 0.).unwrap();
        let expanded = stage.layout_for_aspects(560., &aspects, 1.).unwrap();
        assert_eq!(collapsed.cards.len(), 3);
        assert_eq!(expanded.cards.len(), 3);
        assert!(expanded.width > collapsed.width);
        assert!(expanded.height > collapsed.height);
        assert!(expanded.width <= OPEN_WIDTH);
        assert!(expanded.height <= 560. - MARGIN * 2.);
        for card in &expanded.cards {
            assert!(card.left >= 0. && card.top >= 0.);
            assert!(card.right <= expanded.width && card.bottom <= expanded.height);
        }
        for pair in expanded.cards.windows(2) {
            assert!(pair[0].bottom < pair[1].top);
        }
        assert!((collapsed.cards[0].width() - 126. * REST_SCALE).abs() < 0.01);
        assert!((collapsed.cards[0].height() - 126. * REST_SCALE).abs() < 0.01);
        assert!((expanded.cards[0].width() - 126.).abs() < 0.01);
        assert!((expanded.cards[1].width() - 157.5).abs() < 0.01);
        assert!((expanded.cards[2].width() - MAX_CARD_WIDTH).abs() < 0.01);
        assert!((expanded.cards[2].height() - MAX_CARD_WIDTH / 1.6).abs() < 0.01);
        assert!(
            stage
                .layout_for_aspects(120., &[DEFAULT_ASPECT; 4], 0.)
                .is_none()
        );
    }

    #[test]
    fn direction_anchors_the_panel_to_the_requested_edge() {
        let stage = StageManage::new();
        let layout = stage.layout_for_height(720., 3, 1.).unwrap();
        assert_eq!(panel_left(1920., layout.width, false), MARGIN);
        assert_eq!(
            panel_left(1920., layout.width, true) + layout.width,
            1920. - MARGIN
        );
    }

    #[test]
    fn right_direction_mirrors_the_card_stack() {
        let stage = StageManage::new();
        let aspects = [1.0, 1.5];
        let left = stage.layout_for_aspects(560., &aspects, 1.).unwrap();
        stage.direction.set("right");
        let right = stage.layout_for_aspects(560., &aspects, 1.).unwrap();
        assert_eq!(left.width, right.width);
        for (left_card, right_card) in left.cards.iter().zip(&right.cards) {
            assert!((left_card.left + right_card.right - left.width).abs() < 0.01);
            assert!((left_card.width() - right_card.width()).abs() < 0.01);
            assert_eq!(left_card.top, right_card.top);
        }
        let right_edge = right.cards.iter().map(|card| card.right).fold(0., f32::max);
        assert!((right_edge - (right.width - CARD_INSET)).abs() < 0.01);
    }

    #[test]
    fn hover_expands_smoothly_and_collapses_to_rest() {
        let mut stage = StageManage::new();
        let start = Instant::now();
        for step in 0..80 {
            if !stage.advance_expansion(start + Duration::from_millis(step * 16), 1.) {
                break;
            }
        }
        assert_eq!(stage.expansion, 1.);
        for step in 80..160 {
            if !stage.advance_expansion(start + Duration::from_millis(step * 16), 0.) {
                break;
            }
        }
        assert_eq!(stage.expansion, 0.);
    }

    #[test]
    fn only_visible_cards_can_be_clicked() {
        let stage = StageManage::new();
        let layout = stage.layout_for_height(560., 5, 1.).unwrap();
        for (index, card) in layout.cards.iter().enumerate() {
            let center = Point::new(card.center_x(), card.center_y());
            assert_eq!(stage.card_at(&layout, center), Some(index));
        }
        assert_eq!(
            stage.card_at(&layout, Point::new(layout.width + 20., layout.height + 20.)),
            None
        );
    }

    fn preview_image(width: usize, height: usize, top: u8, bottom: u8) -> Image {
        let mut pixels = vec![0u8; width * height * 4];
        for y in 0..height {
            let mix = y as f32 / (height - 1) as f32;
            for x in 0..width {
                let offset = (y * width + x) * 4;
                let shimmer = ((x as f32 / width as f32) * 28.) as u8;
                pixels[offset] = bottom.saturating_add(shimmer);
                pixels[offset + 1] = (top as f32 * (1. - mix) + bottom as f32 * mix) as u8;
                pixels[offset + 2] = top.saturating_add(shimmer / 2);
                pixels[offset + 3] = 255;
            }
        }
        let info = ImageInfo::new_n32_premul((width as i32, height as i32), None);
        skia_safe::images::raster_from_data(&info, Data::new_copy(&pixels), width * 4).unwrap()
    }

    #[allow(deprecated)]
    #[test]
    fn draws_collapsed_and_expanded_sidebars() {
        let fonts = Fonts::load().unwrap();
        let mut stage = StageManage::new();
        let titles = ["Project Notes", "Terminal - build", "Dashboard"];
        let previews = [(320, 320, 116, 58), (400, 320, 52, 96), (528, 320, 88, 44)];
        stage.windows = titles
            .iter()
            .enumerate()
            .map(|(index, title)| WindowEntry {
                hwnd: HWND((index + 1) as *mut std::ffi::c_void),
                title: (*title).to_owned(),
                process: None,
                aspect: [1.0, 1.25, 1.65][index],
            })
            .collect();
        for (index, &(width, height, top, bottom)) in previews.iter().enumerate() {
            stage.previews.insert(
                (index + 1) as isize,
                Preview {
                    image: preview_image(width, height, top, bottom),
                    captured_at: Instant::now(),
                },
            );
        }
        let mut surface = skia_safe::surfaces::raster_n32_premul((440, 1120)).unwrap();
        surface.canvas().scale((2., 2.));
        let aspects = [1.0, 1.25, 1.65];
        for expansion in [0., 1.] {
            let layout = stage.layout_for_aspects(560., &aspects, expansion).unwrap();
            surface.canvas().clear(skia_safe::Color::TRANSPARENT);
            stage.draw_stage(
                &Drawing {
                    canvas: surface.canvas(),
                    fonts: &fonts,
                },
                &layout,
                Some(1),
                &[false, false, false],
            );
            let pixmap = surface.peek_pixels().unwrap();
            let bytes = pixmap.bytes().unwrap();
            let visible = bytes.chunks_exact(4).filter(|pixel| pixel[3] != 0).count();
            assert!(visible > 20_000);
            if let Ok(path) = std::env::var("STAGE_PREVIEW_PATH") {
                let path = std::path::PathBuf::from(path);
                let path = path.with_file_name(format!(
                    "{}-{}.png",
                    path.file_stem()
                        .and_then(|stem| stem.to_str())
                        .unwrap_or("stage"),
                    if expansion == 0. { "idle" } else { "open" }
                ));
                let data = surface
                    .image_snapshot()
                    .encode_to_data(EncodedImageFormat::PNG)
                    .unwrap();
                std::fs::write(path, data.as_bytes()).unwrap();
            }
        }
        surface.canvas().clear(skia_safe::Color::TRANSPARENT);
        let layout = stage.layout_for_aspects(560., &aspects, 1.).unwrap();
        stage.draw_stage(
            &Drawing {
                canvas: surface.canvas(),
                fonts: &fonts,
            },
            &layout,
            None,
            &[true, true, true],
        );
        let pixmap = surface.peek_pixels().unwrap();
        let card = layout.cards[1];
        let center_alpha = pixmap
            .get_color((
                (card.center_x() * 2.).round() as i32,
                (card.center_y() * 2.).round() as i32,
            ))
            .a();
        let edge_alpha = pixmap
            .get_color((
                (card.center_x() * 2.).round() as i32,
                (card.top * 2.).round() as i32,
            ))
            .a();
        assert_eq!(center_alpha, 0);
        assert!(edge_alpha > 0);
    }
}
