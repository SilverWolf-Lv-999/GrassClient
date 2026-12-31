use crate::utility::{animation_utility::spring, sound_utility::media_thread};
use std::{
    f32::consts::TAU,
    sync::{Arc, Mutex, Weak},
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Media::Audio::*,
        System::Com::{CLSCTX_ALL, CoCreateInstance},
    },
    core::Result,
};

type Levels = Mutex<[f32; 7]>;

struct Band {
    gain: f32,
    feedback: f32,
    damping: f32,
    first: f32,
    second: f32,
}

impl Band {
    fn new(hz: f32) -> Self {
        let (sin, cos) = (TAU * hz / 24000.).sin_cos();
        let alpha = sin * 0.38;
        Self {
            gain: alpha / (1. + alpha),
            feedback: 2. * cos / (1. + alpha),
            damping: (1. - alpha) / (1. + alpha),
            first: 0.,
            second: 0.,
        }
    }

    fn power(&mut self, samples: &[i16]) -> f32 {
        let mut sum = 0.;
        for &sample in samples {
            let input = self.gain * (sample as f32 / 32768.);
            let output = input + self.first;
            self.first = self.feedback * output + self.second;
            self.second = -input - self.damping * output;
            sum += output * output;
        }
        sum
    }
}

fn capture(target: &Weak<Levels>) -> Result<()> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: 24000,
            nAvgBytesPerSec: 48000,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
            1_000_000,
            0,
            &format,
            None,
        )?;
        let stream: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let mut bands = [70., 160., 350., 760., 1600., 3400., 7200.].map(Band::new);
        let mut velocities = [0.; 7];
        let mut previous = Instant::now();
        while target.strong_count() != 0 {
            thread::sleep(Duration::from_millis(16));
            let mut power = [0.; 7];
            let mut count = 0;
            while stream.GetNextPacketSize()? > 0 {
                let mut data = std::ptr::null_mut();
                let (mut frames, mut flags) = (0, 0);
                stream.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 && !data.is_null() {
                    let samples = std::slice::from_raw_parts(data.cast::<i16>(), frames as usize);
                    for (sum, band) in power.iter_mut().zip(&mut bands) {
                        *sum += band.power(samples);
                    }
                }
                count += frames;
                stream.ReleaseBuffer(frames)?;
            }
            let Some(target) = target.upgrade() else {
                break;
            };
            let now = Instant::now();
            let elapsed = (now - previous).as_secs_f32().min(0.1);
            previous = now;
            let mut levels = target.lock().unwrap();
            for (i, level) in levels.iter_mut().enumerate() {
                let rms = (power[i] / count.max(1) as f32).sqrt();
                let next = (rms * (5. + i as f32 * 1.8)).sqrt().min(1.);
                let speed = if next > *level { 4. } else { 2. };
                *level = spring(*level, &mut velocities[i], next, elapsed * speed).clamp(0., 1.);
            }
        }
        client.Stop()
    }
}

pub(in crate::modules) fn start() -> Arc<Levels> {
    static SHARED: Mutex<Weak<Levels>> = Mutex::new(Weak::new());
    let mut shared = SHARED.lock().unwrap();
    if let Some(levels) = shared.upgrade() {
        return levels;
    }
    let levels = Arc::new(Mutex::new([0.; 7]));
    *shared = Arc::downgrade(&levels);
    if !cfg!(test) {
        let target = Arc::downgrade(&levels);
        media_thread("Grass-Spectrum", move || {
            while target.strong_count() != 0 && capture(&target).is_err() {
                if let Some(levels) = target.upgrade() {
                    *levels.lock().unwrap() = [0.; 7];
                }
                thread::sleep(Duration::from_secs(2));
            }
        });
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separates_bass_midrange_and_treble() {
        for hz in [70., 760., 7200.] {
            let samples = (0..2400)
                .map(|i| ((TAU * hz * i as f32 / 24000.).sin() * 12000.) as i16)
                .collect::<Vec<_>>();
            let energy = Band::new(hz).power(&samples);
            assert!(energy > 100.);
            for other in [70., 760., 7200.] {
                if hz != other {
                    assert!(energy > 25. * Band::new(other).power(&samples));
                }
            }
        }
    }
}
