//! An interruptible voice and a separate layer of overlapping toy sounds.
//! The device and offline captures always use the same mix.
use crate::foley;
use crate::voice::{Cue, RATE, TAKES};
use anyhow::{Context, Result};
use cpal::{
    FromSample, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed},
};

pub const DEFAULT_VOLUME: f32 = 0.68;
pub const DEFAULT_EFFECTS: f32 = 0.63;
#[derive(Clone, Copy)]
pub struct Mix {
    pub voice: Cue,
    pub effect: foley::Cue,
    pub volume: f32,
    pub effects: f32,
    pub pause: bool,
}
impl Mix {
    pub fn from_pet(p: &crate::pet::Pet) -> Self {
        Self::new(p.voice.cue, p.effects.cue)
    }

    pub fn for_output(p: &crate::pet::Pet, muted: bool, pause: bool) -> Self {
        let mut mix = Self::from_pet(p);
        if muted {
            mix.volume = 0.;
            mix.effects = 0.;
        }
        mix.pause = pause;
        mix
    }

    pub fn new(voice: Cue, effect: foley::Cue) -> Self {
        Self {
            voice,
            effect,
            volume: DEFAULT_VOLUME,
            effects: DEFAULT_EFFECTS,
            pause: false,
        }
    }
}
static PCM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/voice.f32"));

fn sample(i: usize) -> f32 {
    f32::from_le_bytes(PCM[4 * i..4 * i + 4].try_into().unwrap())
}

pub struct Player {
    props: foley::Sampler,
    prop_gain: f32,
    active: Option<usize>,
    pos: f64,
    step: f64,
    previous: Cue,
    gain: f32,
    ramp: f32,
}
impl Player {
    pub fn new(rate: u32) -> Self {
        Self {
            props: foley::Sampler::new(rate),
            prop_gain: 0.,
            active: None,
            pos: 0.,
            step: RATE as f64 / rate as f64,
            previous: Cue::default(),
            gain: 0.,
            ramp: 1. / (rate as f32 * 0.006),
        }
    }
    pub fn render<T: SizedSample + FromSample<f32>>(
        &mut self,
        output: &mut [T],
        channels: usize,
        mix: Mix,
    ) {
        let Mix {
            voice: cue,
            effect,
            volume,
            effects,
            pause,
        } = mix;
        self.props.trigger(effect, !pause && effects > 0.);
        if self.active.is_none() && cue == self.previous && self.props.silent() {
            output.fill(T::from_sample(0.));
            return;
        }
        for dst in output.chunks_exact_mut(channels) {
            let changing = cue != self.previous;
            if changing && (self.active.is_none() || self.gain == 0.) {
                self.previous = cue;
                self.active = cue.take();
                self.pos = 0.;
                self.gain = 0.;
            }
            let goal = if pause || cue != self.previous {
                0.
            } else {
                volume
            };
            self.gain += (goal - self.gain).clamp(-self.ramp, self.ramp);
            let mut value = 0.;
            if let Some(id) = self.active
                && !(pause && self.gain == 0.)
            {
                let clip = &TAKES[id];
                let n = self.pos as usize;
                let a = sample(clip.start + n);
                let b = if n + 1 < clip.len {
                    sample(clip.start + n + 1)
                } else {
                    0.
                };
                value = (a + (b - a) * self.pos.fract() as f32) * self.gain;
                self.pos += self.step;
                if self.pos >= clip.len as f64 {
                    self.active = None;
                }
            }
            // Leave room for the actor. Keep the Foley envelope independent
            // of mouth animation and ease both gains when pausing or muting.
            let duck = if self.active.is_some() && volume > 0. {
                0.66
            } else {
                1.
            };
            let goal = if pause { 0. } else { effects * duck };
            self.prop_gain += (goal - self.prop_gain).clamp(-self.ramp, self.ramp);
            if !pause || self.prop_gain > 0. {
                value += self.props.next() * self.prop_gain;
            }
            dst.fill(T::from_sample(value.clamp(-1., 1.)));
        }
    }
}

#[derive(Default)]
struct Controls {
    cue: AtomicU64,
    effect: AtomicU64,
    effects: AtomicU32,
    volume: AtomicU32,
    pause: AtomicBool,
    failed: AtomicBool,
    #[cfg(test)]
    received: AtomicBool,
}
pub struct Output {
    _stream: cpal::Stream,
    controls: Arc<Controls>,
}
impl Output {
    pub fn open() -> Result<Self> {
        let host = cpal::default_host();
        // Without an ALSA default for it, the default device is the first sound
        // card itself. The sound server follows the output chosen in settings.
        #[cfg(target_os = "linux")]
        for name in ["pipewire", "pulse"] {
            let server = host
                .output_devices()
                .ok()
                .and_then(|mut all| all.find(|device| device.name().is_ok_and(|n| n == name)));
            if let Some(output) = server.and_then(|device| Self::on(&device).ok()) {
                return Ok(output);
            }
        }
        Self::on(&host.default_output_device().context("No audio output")?)
    }
    fn on(device: &cpal::Device) -> Result<Self> {
        let cfg = device.default_output_config()?;
        let controls = Arc::new(Controls::default());
        let config = cfg.config();
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => stream::<f32>(device, &config, controls.clone()),
            cpal::SampleFormat::I16 => stream::<i16>(device, &config, controls.clone()),
            cpal::SampleFormat::U16 => stream::<u16>(device, &config, controls.clone()),
            cpal::SampleFormat::I32 => stream::<i32>(device, &config, controls.clone()),
            cpal::SampleFormat::I24 => stream::<cpal::I24>(device, &config, controls.clone()),
            cpal::SampleFormat::F64 => stream::<f64>(device, &config, controls.clone()),
            other => anyhow::bail!("Unsupported sample format {other:?}"),
        }?;
        stream.play()?;
        Ok(Self {
            _stream: stream,
            controls,
        })
    }
    pub fn set(&self, mix: Mix) {
        let Mix {
            voice: cue,
            effect,
            volume,
            effects,
            pause: paused,
        } = mix;
        self.controls
            .effects
            .store(effects.clamp(0., 1.).to_bits(), Relaxed);
        self.controls.effect.store(effect.0, Relaxed);
        self.controls
            .volume
            .store(volume.clamp(0., 1.).to_bits(), Relaxed);
        self.controls.pause.store(paused, Relaxed);
        self.controls.cue.store(cue.0, Relaxed);
    }
    pub fn failed(&self) -> bool {
        self.controls.failed.load(Relaxed)
    }
}
fn stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    c: Arc<Controls>,
) -> Result<cpal::Stream, cpal::BuildStreamError> {
    let mut player = Player::new(config.sample_rate.0);
    let channels = config.channels as usize;
    let errors = c.clone();
    device.build_output_stream(
        config,
        move |data: &mut [T], _| {
            player.render(
                data,
                channels,
                Mix {
                    voice: Cue(c.cue.load(Relaxed)),
                    effect: foley::Cue(c.effect.load(Relaxed)),
                    volume: f32::from_bits(c.volume.load(Relaxed)),
                    effects: f32::from_bits(c.effects.load(Relaxed)),
                    pause: c.pause.load(Relaxed),
                },
            );
            #[cfg(test)]
            if player.active.is_some() {
                c.received.store(true, Relaxed);
            }
        },
        move |_| {
            errors.failed.store(true, Relaxed);
        },
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::Voice;

    fn voice_only(voice: Cue, volume: f32, pause: bool) -> Mix {
        Mix {
            voice,
            volume,
            pause,
            effect: foley::Cue::default(),
            effects: 0.,
        }
    }
    #[test]
    fn every_take_plays_to_silence_at_two_device_rates() {
        assert_eq!(TAKES.len(), 154);
        let mut voice = Voice::new(7);
        for rate in [44100, 48000] {
            let mut player = Player::new(rate);
            for (i, clip) in TAKES.iter().enumerate() {
                voice.set_take(Some(i));
                let frames = (clip.len * rate as usize).div_ceil(RATE as usize);
                let mut output = vec![f32::NAN; 2 * (frames + 32)];
                player.render(&mut output, 2, voice_only(voice.cue, 1., false));
                let peak = output.iter().copied().map(f32::abs).fold(0., f32::max);
                assert!((0.05..1.).contains(&peak), "{} {peak}", clip.name);
                assert!(
                    output
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .all(|f| f[0].is_finite() && f[0] == f[1])
                );
                assert!(output[2 * (frames + 1)..].iter().all(|v| *v == 0.));
                assert!(player.active.is_none());
            }
        }
    }
    #[test]
    fn mute_advances_pause_holds_and_stop_cancels() {
        let mut voice = Voice::new(1);
        voice.set_take(Some(0));
        let mut p = Player::new(RATE);
        let mut block = [0f32; 4096];
        p.render(&mut block, 1, voice_only(voice.cue, 1., false));
        assert!(block.iter().any(|v| v.abs() > 0.01));
        p.render(&mut block, 1, voice_only(voice.cue, 0., false));
        assert!(block[300..].iter().all(|&v| v == 0.));
        let before = p.pos;
        p.render(&mut block, 1, voice_only(voice.cue, 1., true));
        assert_eq!(before, p.pos);
        p.render(&mut block, 1, voice_only(voice.cue, 1., false));
        assert_eq!(p.pos, before + 4096.);
        voice.set_take(Some(1));
        voice.set_take(Some(2));
        p.render(&mut block, 1, voice_only(voice.cue, 1., false));
        assert_eq!(p.active, Some(2));
        voice.set_take(None);
        p.render(&mut block, 1, voice_only(voice.cue, 1., false));
        assert!(block[300..].iter().all(|&v| v == 0.));
        assert_eq!(p.active, None);
    }
}

/// Explicit hardware probe for development. Exercise the real callback at
/// zero gain so testing cannot change the system volume or make a sound.
#[cfg(test)]
#[test]
#[ignore]
fn device_callback_receives_a_take() {
    if std::env::var_os("MIGU_TEST_AUDIO").is_none() {
        return;
    }
    let mut v = crate::voice::Voice::new(17);
    v.set_take(Some(0));
    let out = Output::open().unwrap();
    out.set(Mix {
        volume: 0.,
        ..Mix::new(v.cue, foley::Cue::default())
    });
    let start = std::time::Instant::now();
    while !out.controls.received.load(Relaxed) && start.elapsed().as_secs_f32() < 2. {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(out.controls.received.load(Relaxed) && !out.failed());
}
