use crate::utility::sound_utility::media_thread;
use skia_safe::{Data, FilterMode, Image, Paint, Rect, surfaces};
use std::sync::{Arc, OnceLock};
use windows::{
    Foundation::Uri,
    Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
    Storage::Streams::{DataReader, IRandomAccessStreamReference},
    Web::Http::HttpClient,
    core::HSTRING,
};

fn decode(reader: DataReader, size: u32) -> Option<Image> {
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    let image = Image::from_encoded(Data::new_copy(&bytes))?;
    let mut surface = surfaces::raster_n32_premul((96, 96))?;
    let scale = 96. / image.width().min(image.height()) as f32;
    let w = image.width() as f32 * scale;
    let h = image.height() as f32 * scale;
    surface.canvas().draw_image_rect_with_sampling_options(
        &image,
        None,
        Rect::from_xywh((96. - w) * 0.5, (96. - h) * 0.5, w, h),
        FilterMode::Linear,
        &Paint::default(),
    );
    Some(surface.image_snapshot())
}

pub(super) fn thumbnail(reference: IRandomAccessStreamReference) -> Option<Image> {
    let stream = reference.OpenReadAsync().ok()?.join().ok()?;
    let size = u32::try_from(stream.Size().ok()?).ok()?;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    let loaded = reader.LoadAsync(size).ok()?.join().ok()?;
    decode(reader, loaded)
}

fn album(url: &str) -> Option<Image> {
    let url = url.split('?').next()?.replace("http://", "https://");
    let uri = Uri::CreateUri(&HSTRING::from(format!("{url}?param=96y96"))).ok()?;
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
    decode(DataReader::FromBuffer(&buffer).ok()?, buffer.Length().ok()?)
}

pub(super) fn load(props: Option<Properties>, url: Option<Arc<str>>) -> Arc<OnceLock<Image>> {
    let result = Arc::new(OnceLock::new());
    if !cfg!(test) && (props.is_some() || url.is_some()) {
        let target = Arc::downgrade(&result);
        media_thread("Grass-Cover", move || {
            let image = props
                .and_then(|p| p.Thumbnail().ok())
                .and_then(thumbnail)
                .or_else(|| album(url.as_deref()?));
            if let (Some(target), Some(image)) = (target.upgrade(), image) {
                let _ = target.set(image);
            }
        });
    }
    result
}
