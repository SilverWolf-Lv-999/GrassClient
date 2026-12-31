use crate::utility::sound_utility::media_thread;
use skia_safe::{Data, FilterMode, Image, Paint, Rect, TileMode, image_filters, surfaces};
use std::sync::{Arc, OnceLock};
use windows::{
    Foundation::Uri,
    Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
    Storage::Streams::{DataReader, IRandomAccessStreamReference},
    Web::Http::HttpClient,
    core::HSTRING,
};

pub(super) fn backdrop(image: &Image) -> Option<Image> {
    let mut surface = surfaces::raster_n32_premul((72, 48))?;
    let mut paint = Paint::default();
    paint.set_image_filter(image_filters::blur(
        (10., 10.),
        TileMode::Clamp,
        None,
        None,
    )?);
    surface.canvas().draw_image_rect_with_sampling_options(
        image,
        None,
        Rect::from_wh(72., 48.),
        FilterMode::Linear,
        &paint,
    );
    Some(surface.image_snapshot())
}

fn decode(reader: DataReader, size: u32, side: i32) -> Option<Image> {
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    let image = Image::from_encoded(Data::new_copy(&bytes))?;
    let mut surface = surfaces::raster_n32_premul((side, side))?;
    let side = side as f32;
    let scale = side / image.width().min(image.height()) as f32;
    let w = image.width() as f32 * scale;
    let h = image.height() as f32 * scale;
    surface.canvas().draw_image_rect_with_sampling_options(
        &image,
        None,
        Rect::from_xywh((side - w) * 0.5, (side - h) * 0.5, w, h),
        FilterMode::Linear,
        &Paint::default(),
    );
    Some(surface.image_snapshot())
}

pub(super) fn thumbnail(reference: IRandomAccessStreamReference, side: i32) -> Option<Image> {
    let stream = reference.OpenReadAsync().ok()?.join().ok()?;
    let size = u32::try_from(stream.Size().ok()?).ok()?;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    let loaded = reader.LoadAsync(size).ok()?.join().ok()?;
    decode(reader, loaded, side)
}

fn album(url: &str) -> Option<Image> {
    let url = url.split('?').next()?.replace("http://", "https://");
    let uri = Uri::CreateUri(&HSTRING::from(format!("{url}?param=288y288"))).ok()?;
    if !uri
        .Host()
        .ok()?
        .to_string_lossy()
        .ends_with(".music.126.net")
    {
        return None;
    }
    let buffer = HttpClient::new()
        .ok()?
        .GetBufferAsync(&uri)
        .ok()?
        .join()
        .ok()?;
    decode(
        DataReader::FromBuffer(&buffer).ok()?,
        buffer.Length().ok()?,
        288,
    )
}

pub(super) fn load(props: Option<Properties>, url: Option<Arc<str>>) -> Arc<OnceLock<Image>> {
    let result = Arc::new(OnceLock::new());
    if !cfg!(test) && (props.is_some() || url.is_some()) {
        let target = Arc::downgrade(&result);
        media_thread("Grass-Cover", move || {
            let image = props
                .and_then(|p| p.Thumbnail().ok())
                .and_then(|r| thumbnail(r, 288))
                .or_else(|| album(url.as_deref()?));
            if let (Some(target), Some(image)) = (target.upgrade(), image) {
                let _ = target.set(image);
            }
        });
    }
    result
}
