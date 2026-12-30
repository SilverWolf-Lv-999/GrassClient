use windows::{
    Win32::Media::Audio::{PlaySoundA, SND_ASYNC, SND_MEMORY, SND_NODEFAULT},
    core::PCSTR,
};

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
