use windows::{
    Win32::Media::Audio::{PlaySoundA, SND_ASYNC, SND_MEMORY, SND_NODEFAULT},
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::PCSTR,
};

pub fn media_thread(name: &str, task: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok() {
                task();
                unsafe { RoUninitialize() }
            }
        });
}

pub fn play_toggle(enabled: bool) -> bool {
    let data: &'static [u8] = if enabled {
        include_bytes!("../../assets/sounds/enable.wav")
    } else {
        include_bytes!("../../assets/sounds/disable.wav")
    };
    unsafe {
        PlaySoundA(
            PCSTR(data.as_ptr()),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        )
        .as_bool()
    }
}
