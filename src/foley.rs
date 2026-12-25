//! Tiny acoustic props for the plush. Build once, off the device thread.
//! Each prop combines a pitched body, a little air or felt, and sometimes a
//! second much smaller bounce. No files, random draws or oscillators in render.
use crate::voice::RATE;
use std::{
    f32::consts::{PI, TAU},
    sync::OnceLock,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Sound {
    Pad,
    Scurry,
    Kick,
    Catch,
    Boing,
    Plop,
    Tumble,
    Stomp,
    Poke,
    Squeeze,
    Flick,
    Flutter,
    Twinkle,
    Heart,
    Notice,
    Huff,
    Sulk,
    Rustle,
    Skip,
    Slip,
    Jingle,
}
use Sound::*;
const SOUNDS: &[Sound] = &[
    Pad, Scurry, Kick, Catch, Boing, Plop, Tumble, Stomp, Poke, Squeeze, Flick, Flutter, Twinkle,
    Heart, Notice, Huff, Sulk, Rustle, Skip, Slip, Jingle,
];

#[derive(Default)]
struct Clip(Vec<f32>);
impl Clip {
    fn layer(&mut self, ms: u32, duration: u32, mut sample: impl FnMut(f32, f32) -> f32) {
        let start = (ms * RATE / 1000) as usize;
        let count = (duration * RATE / 1000) as usize;
        self.0.resize(self.0.len().max(start + count), 0.);
        for i in 0..count {
            let u = i as f32 / (count - 1) as f32;
            let t = i as f32 / RATE as f32;
            let fade = (t * 400.).min(1.) * ((1. - u) * 12.).min(1.);
            self.0[start + i] += fade * sample(t, u);
        }
    }
    // Soft rubber, with a rounded sweep through three pitch landmarks.
    fn pip(&mut self, at: u32, ms: u32, hz: [f32; 3], amplitude: f32) {
        let mut phase = 0.;
        self.layer(at, ms, |_, u| {
            let w = ((u * 2. - 1.).abs() * PI).cos() * 0.5 + 0.5;
            let f = if u < 0.5 { hz[0] } else { hz[2] };
            phase += TAU * (f + (hz[1] - f) * w) / RATE as f32;
            let shape = phase.sin() + 0.19 * (2. * phase).sin() + 0.06 * (3. * phase).sin();
            let envelope = (u * 8.).min(1.) * (1. - u * u).powi(2);
            amplitude * shape * envelope
        });
    }
    // Padded impacts have a short high transient and a much lower body.
    fn tap(&mut self, at: u32, base: f32, amplitude: f32) {
        let mut phase = 0.;
        self.layer(at, 118, |t, _| {
            phase += TAU * base * (1. + 1.68 * (-92. * t).exp()) / RATE as f32;
            amplitude * (-39. * t).exp() * (phase.sin() + 0.30 * (2.1 * phase).sin())
        });
    }
    fn chime(&mut self, at: u32, hz: f32, amplitude: f32) {
        self.layer(at, 402, |t, _| {
            let a = TAU * t * hz;
            amplitude
                * (t * 140.).min(1.)
                * (-12.8 * t).exp()
                * (a.sin() + 0.27 * (2.004 * a).sin() + 0.16 * (3.94 * a).sin() * (-29. * t).exp())
        });
    }
    // Band-limited cloth and air. The two poles remove both hiss and rumble.
    fn felt(&mut self, at: u32, ms: u32, cutoff: f32, amplitude: f32) {
        let mut seed = 0x8c7d_4f31_u32 ^ (at << 12) ^ ms;
        let (mut lo, mut hi, mut soft) = (0., 0., 0.);
        let a = 1. - (-TAU * cutoff / RATE as f32).exp();
        self.layer(at, ms, |_, u| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let x = seed as i32 as f32 / i32::MAX as f32;
            hi += a * (x - hi);
            soft += a * (hi - soft);
            lo += 0.19 * a * (soft - lo);
            amplitude * (soft - lo) * 3.8 * (u * PI).sin() * (1. - u)
        });
    }
}
fn make(sound: Sound) -> Vec<f32> {
    let mut c = Clip::default();
    let peak = match sound {
        Pad | Scurry | Stomp => {
            let f = match sound {
                Pad => 227.,
                Scurry => 277.,
                _ => 151.,
            };
            c.tap(0, f, 0.91);
            c.felt(0, 53, 1980., 0.49);
            c.tap(11, 1.47 * f, 0.20);
            c.pip(4, 69, [f * 1.68, f * 1.21, f * 1.51], 0.23);
            if sound == Stomp {
                c.tap(34, 215., 0.42);
                c.felt(12, 109, 1090., 0.57);
                0.30
            } else if sound == Scurry {
                0.205
            } else {
                0.152
            }
        }
        Kick => {
            c.felt(0, 91, 2300., 0.40);
            c.pip(11, 107, [477., 825., 637.], 0.80);
            c.pip(17, 81, [258., 414., 299.], 0.34);
            0.197
        }
        Catch => {
            c.felt(0, 102, 1370., 0.5);
            c.tap(0, 226., 0.57);
            c.pip(8, 123, [380., 669., 538.], 0.8);
            c.pip(95, 82, [708., 955., 1020.], 0.42);
            0.244
        }
        Boing => {
            c.tap(0, 182., 0.69);
            c.felt(0, 165, 1920., 0.50);
            c.pip(2, 193, [245., 647., 894.], 0.87);
            c.pip(6, 153, [124., 319., 453.], 0.36);
            c.pip(144, 82, [848., 756., 993.], 0.28);
            0.257
        }
        Plop | Tumble => {
            c.tap(0, if sound == Tumble { 112. } else { 157. }, 0.98);
            c.felt(0, 137, 1210., 0.52);
            c.pip(5, 112, [413., 223., 264.], 0.45);
            if sound == Tumble {
                c.tap(87, 207., 0.53);
                c.felt(81, 131, 2170., 0.36);
                c.pip(118, 163, [597., 316., 267.], 0.40);
                0.41
            } else {
                0.32
            }
        }
        Poke => {
            c.tap(0, 387., 0.46);
            c.pip(0, 106, [443., 1008., 771.], 0.87);
            c.pip(39, 59, [559., 730., 812.], 0.19);
            0.234
        }
        Squeeze => {
            c.felt(0, 184, 1390., 0.58);
            c.pip(0, 207, [671., 401., 262.], 0.66);
            c.pip(113, 92, [396., 485., 267.], 0.40);
            0.176
        }
        Flick => {
            c.felt(0, 76, 3730., 0.78);
            c.pip(0, 103, [362., 997., 703.], 0.64);
            c.chime(60, 1318.5, 0.15);
            0.196
        }
        Flutter => {
            c.felt(0, 131, 1750., 0.57);
            c.felt(89, 121, 1340., 0.49);
            c.pip(11, 101, [477., 717., 550.], 0.27);
            0.132
        }
        Twinkle | Heart => {
            if sound == Heart {
                c.pip(0, 113, [432., 663., 810.], 0.68);
                c.chime(56, 987.8, 0.37);
                c.chime(160, 1318.5, 0.30);
            } else {
                c.chime(0, 1174.7, 0.62);
                c.chime(77, 1760., 0.37);
                c.chime(153, 2217.5, 0.21);
            }
            0.157
        }
        Notice => {
            c.pip(0, 112, [433., 661., 615.], 0.79);
            c.chime(75, 1318.5, 0.46);
            0.202
        }
        Huff | Rustle => {
            c.felt(0, 178, if sound == Huff { 1310. } else { 1660. }, 0.78);
            c.felt(59, 182, 930., 0.44);
            if sound == Huff {
                c.pip(0, 123, [396., 263., 212.], 0.38);
            }
            if sound == Huff { 0.158 } else { 0.086 }
        }
        Sulk => {
            c.pip(0, 133, [533., 429., 338.], 0.86);
            c.pip(120, 187, [393., 245., 214.], 0.66);
            0.187
        }
        Skip => {
            c.tap(0, 272., 0.80);
            c.pip(3, 112, [353., 593., 686.], 0.44);
            c.chime(17, 880., 0.24);
            0.20
        }
        Slip => {
            c.felt(0, 142, 3300., 0.55);
            c.pip(0, 201, [777., 560., 171.], 0.79);
            0.186
        }
        Jingle => {
            // One dry bell strike, mono 48 kHz signed little-endian PCM.
            c.0 = include_bytes!("../assets/foley/santa-bell.s16le")
                .chunks_exact(2)
                .map(|s| i16::from_le_bytes([s[0], s[1]]) as f32)
                .collect();
            0.19
        }
    };
    let top = c.0.iter().copied().map(f32::abs).fold(0., f32::max);
    for v in &mut c.0 {
        *v *= peak / top;
    }
    c.0
}

// Sequence, prop, strength and tuning travel together in one atomic word.
// The same hit may be presented many times between two animation frames.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cue(pub u64);
impl Cue {
    pub fn play(&mut self, sound: Sound, gain: f32, speed: f32) {
        let serial = ((self.0 >> 24) + 1) << 24;
        let strength = (gain * 255.).round() as u8;
        let tuning = (speed * 128.).round() as u8;
        self.0 = serial | ((sound as u64 + 1) << 16) | ((strength as u64) << 8) | tuning as u64;
    }
    pub fn expire(&mut self) {
        self.0 &= !0xff_ffff;
    }
    pub fn sound(self) -> Option<Sound> {
        let key = (self.0 >> 16) as u8;
        SOUNDS.get(key.checked_sub(1)? as usize).copied()
    }
}

struct Playing {
    clip: &'static [f32],
    pos: f64,
    step: f64,
    gain: f32,
}
impl Playing {
    fn sample(&mut self) -> f32 {
        let n = self.pos as usize;
        let a = self.clip[n];
        let b = self.clip.get(n + 1).copied().unwrap_or(0.);
        let sample = a + (b - a) * self.pos.fract() as f32;
        self.pos += self.step;
        sample * self.gain
    }
}
pub struct Sampler {
    bank: &'static [Vec<f32>],
    previous: Cue,
    step: f64,
    // An impact can overlap the tail of a chime or a preceding shuffle.
    voices: [Option<Playing>; 4],
}
impl Sampler {
    pub fn new(rate: u32) -> Self {
        static BANK: OnceLock<Vec<Vec<f32>>> = OnceLock::new();
        Self {
            bank: BANK.get_or_init(|| SOUNDS.iter().copied().map(make).collect()),
            previous: Cue::default(),
            step: RATE as f64 / rate as f64,
            voices: [const { None }; 4],
        }
    }
    pub fn trigger(&mut self, cue: Cue, audible: bool) {
        if self.previous == cue {
            return;
        }
        self.previous = cue;
        if let Some(sound) = cue.sound()
            && audible
        {
            self.voices.rotate_right(1);
            self.voices[0] = Some(Playing {
                clip: &self.bank[sound as usize],
                pos: 0.,
                step: self.step * cue.0 as u8 as f64 / 128.,
                gain: (cue.0 >> 8) as u8 as f32 / 255.,
            });
        }
    }
    pub fn silent(&self) -> bool {
        self.voices.iter().all(Option::is_none)
    }
    pub fn next(&mut self) -> f32 {
        let mut value = 0.;
        for slot in &mut self.voices {
            if let Some(s) = slot {
                value += s.sample();
                if s.pos >= s.clip.len() as f64 {
                    *slot = None;
                }
            }
        }
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_props_are_finite_and_one_shot_at_device_rates() {
        for rate in [44100, 48000] {
            let mut s = Sampler::new(rate);
            let mut cue = Cue::default();
            for &sound in SOUNDS {
                cue.play(sound, 1., 0.89);
                assert_eq!(cue.sound(), Some(sound));
                s.trigger(cue, true);
                let mut peak = 0_f32;
                for i in 0..rate {
                    // Device callback sizes and draw frequency are unrelated.
                    if i % 512 == 0 {
                        s.trigger(cue, true);
                    }
                    let x = s.next();
                    assert!(x.is_finite());
                    peak = peak.max(x.abs());
                }
                assert!((0.06..0.45).contains(&peak), "{sound:?} {peak}");
                assert!(s.silent());
            }
        }
    }
}
