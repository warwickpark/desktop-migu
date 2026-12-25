//! Opt-in GPU/media review jobs. Run an individual test with `--ignored` and set
//! `MIGU_OUT` to choose where it writes its images or video. These are kept
//! apart from the fast regression suite because they create review artifacts.

use super::*;
use anyhow::Result;
use brain::{Action, DT, Intent};
use glam::{Vec2, Vec3};
use std::path::PathBuf;

fn video_encoder(silent: &std::path::Path, size: &str, fps: &str) -> Result<std::process::Child> {
    use std::process::{Command, Stdio};
    let ffmpeg = std::env::var_os("FFMPEG").unwrap_or_else(|| "ffmpeg".into());
    Ok(Command::new(&ffmpeg)
        .args([
            "-y",
            "-loglevel",
            "error",
            "-f",
            "rawvideo",
            "-pixel_format",
            "rgba",
            "-video_size",
            size,
            "-framerate",
            fps,
            "-i",
            "-",
            "-an",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-crf",
            "15",
            "-movflags",
            "+faststart",
        ])
        .arg(silent)
        .stdin(Stdio::piped())
        .spawn()?)
}

fn add_voice(silent: &std::path::Path, output: &std::path::Path, sound: &[f32]) -> Result<()> {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let ffmpeg = std::env::var_os("FFMPEG").unwrap_or_else(|| "ffmpeg".into());
    let mut mux = Command::new(ffmpeg)
        .args(["-y", "-loglevel", "error", "-i"])
        .arg(silent)
        .args([
            "-f",
            "f32le",
            "-ar",
            "48000",
            "-ac",
            "1",
            "-i",
            "-",
            "-c:v",
            "copy",
            "-c:a",
            "aac",
            "-b:a",
            "160k",
            "-movflags",
            "+faststart",
        ])
        .arg(output)
        .stdin(Stdio::piped())
        .spawn()?;
    mux.stdin
        .take()
        .unwrap()
        .write_all(bytemuck::cast_slice(sound))?;
    anyhow::ensure!(mux.wait()?.success(), "muxing voice failed");
    std::fs::remove_file(silent)?;
    Ok(())
}

fn record_pointer_play(
    name: &str,
    frames: usize,
    mut scene: impl FnMut(&mut Pet, usize, Vec2) -> Result<(Vec2, bool)>,
) -> Result<()> {
    use std::io::Write;
    const DIV: usize = 60 / crate::timing::FPS;
    const SAMPLES: usize = crate::timing::AUDIO_FRAME;
    assert_eq!(frames % DIV, 0);
    let root = PathBuf::from(std::env::var("MIGU_OUT")?);
    std::fs::create_dir_all(&root)?;
    let silent = root.join(format!("{name}-video.mp4"));
    let mut encoder = video_encoder(&silent, "900x580", &crate::timing::FPS.to_string())?;
    let mut pipe = encoder.stdin.take().unwrap();
    let mut player = audio::Player::new(voice::RATE);
    let mut sound = vec![0f32; frames / DIV * SAMPLES];
    let r = rig();
    let mut cam = capture::Camera::new(r, 900, 580, 1.)?;
    cam.view.scale = 181.;
    cam.view.origin.y = 539.;
    let mut p = pet();
    let mut last_cue = voice::Cue::default();
    for i in 0..frames {
        let (q, pressed) = scene(&mut p, i, cam.view.limits())?;
        if (i + 1) % DIV != 0 {
            continue;
        }
        let shown = i / DIV;
        if p.voice.cue != last_cue {
            last_cue = p.voice.cue;
            if let Some(id) = last_cue.take() {
                println!(
                    "{name} {:.2} {:?} {}",
                    shown as f32 * DT,
                    p.brain.act,
                    voice::TAKES[id].name
                );
            }
        }
        let mut frame = cam.frame(&p.drawing)?;
        capture::pointer(&mut frame, &cam.view, q, pressed);
        pipe.write_all(&frame)?;
        player.render(
            &mut sound[shown * SAMPLES..(shown + 1) * SAMPLES],
            1,
            audio::Mix::from_pet(&p),
        );
    }
    drop(pipe);
    anyhow::ensure!(encoder.wait()?.success(), "encoder failed");
    add_voice(&silent, &root.join(format!("{name}.mp4")), &sound)
}

#[test]
#[ignore]
fn export_review() -> Result<()> {
    export_poses(rig())
}

#[test]
#[ignore]
fn export_santa() -> Result<()> {
    export_poses(&Rig::for_christmas(true)?)
}

fn export_poses(r: &Rig) -> Result<()> {
    let root = PathBuf::from(std::env::var("MIGU_OUT")?);
    std::fs::create_dir_all(&root)?;
    let mut p = Pet::new(r, 987654321, View::new(1024, 704, 1.).limits());
    let mut cam = capture::Camera::new(r, 512, 512, 2.23)?;
    for (a, name, angle, t) in [
        (Stand, "standing", 0.04, 0.68),
        (Rest, "sitting", 0.0, 0.83),
        (Walk, "walk", 1.12, 0.44),
        (Stamp, "angry", 0.01, 0.48),
        (Lie, "lie", 1.16, 1.87),
        (Lie, "sleep", -1.16, 1.87),
        (Cry, "tearful", 0., 1.10),
        (Flop, "prone", -1.21, 1.87),
        (Wave, "hello", 0.04, 1.03),
    ] {
        p.brain.enter(a);
        if a == Lie {
            p.brain.side = f32::signum(angle);
        }
        p.brain.manual = true;
        p.brain.view_angle = Some(angle);
        for _ in 0..(t * brain::FPS) as usize {
            p.step(r);
        }
        cam.view.scale = if r.santa { 225. } else { 251. };
        let mid = (p.drawing.bounds().0 + p.drawing.bounds().1) * 0.5;
        cam.view.origin = Vec2::new(256. - mid.x * cam.view.scale, 256. + mid.y * cam.view.scale);
        capture::save(
            root.join(format!("{name}.png")),
            512,
            512,
            &cam.frame(&p.drawing)?,
        )?;
    }
    Ok(())
}

#[test]
#[ignore]
fn export_icon() -> Result<()> {
    use image::{
        ExtendedColorType, RgbaImage,
        codecs::ico::{IcoEncoder, IcoFrame},
        imageops::{FilterType, resize},
    };
    let root = PathBuf::from(std::env::var("MIGU_OUT")?);
    std::fs::create_dir_all(&root)?;
    // Render the head from the start of the wave, before the eyes close.
    // Only the icon gets the compact tails. The app uses the full rig.
    let mut p = pet();
    p.brain.manual = true;
    p.brain.view_angle = Some(0.);
    p.brain.enter(Wave);
    steps(&mut p, 14);
    let d = &mut p.drawing;
    d.comics = false;
    d.speech = 0.84;
    d.face[2] = 0.77;
    let mut r = Rig::load()?;
    r.indices.truncate(r.parts[rig::VEST].indices.start);
    for part in rig::TAILS {
        let tail = &mut d.points[r.parts[part].vertices.clone()];
        let top = tail.iter().map(|v| v.y).fold(f32::MIN, f32::max);
        for v in tail {
            let down = top - v.y;
            v.y = top - down * 0.79;
            v.x *= 1. - 0.18 * brain::ease(down, 0., 0.94);
        }
    }
    let mut lo = Vec2::MAX;
    let mut hi = Vec2::MIN;
    let tilt = glam::Quat::from_rotation_z(0.09);
    for v in &mut d.points[..r.parts[rig::VEST].vertices.start] {
        *v = tilt * *v;
        lo = lo.min(v.truncate());
        hi = hi.max(v.truncate());
    }
    d.finish_pose(lo, hi);
    let mut camera = capture::Camera::new(&r, 1024, 1024, 1.)?;
    camera.view.paper = wgpu::Color::TRANSPARENT;
    camera.view.scale = 975. / (hi - lo).max_element();
    camera.view.origin =
        Vec2::splat(512.) - camera.view.screen((lo + hi) * 0.5) + camera.view.origin;
    // Downsample in premultiplied alpha so the ink has no black fringe.
    // PNG stores straight alpha, including the frames inside the ICO.
    let straight = |image: RgbaImage| {
        let mut pixels = image.into_raw();
        for rgba in pixels.as_chunks_mut::<4>().0 {
            let a = u16::from(rgba[3]);
            if a > 0 && a < 255 {
                for channel in &mut rgba[..3] {
                    *channel = ((u16::from(*channel) * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        pixels
    };
    let portrait = RgbaImage::from_raw(1024, 1024, camera.frame(d)?).unwrap();
    let mut frames = Vec::new();
    for size in [16, 20, 24, 32, 40, 48, 64, 96, 128, 256] {
        let pixels = straight(resize(&portrait, size, size, FilterType::Lanczos3));
        frames.push(IcoFrame::as_png(
            &pixels,
            size,
            size,
            ExtendedColorType::Rgba8,
        )?);
    }
    IcoEncoder::new(std::fs::File::create(root.join("icon.ico"))?).encode_images(&frames)?;
    capture::save(root.join("icon.png"), 1024, 1024, &straight(portrait))?;
    Ok(())
}

#[test]
#[ignore]
fn inspect_turntable() -> Result<()> {
    let output = PathBuf::from(std::env::var("MIGU_OUT")?).join("angles");
    std::fs::create_dir_all(&output)?;
    let r = rig();
    let mut p = pet();
    let mut c = capture::Camera::new(r, 192, 192, 1.95)?;
    let mut sheet = vec![255; 192 * 192 * 24 * 4];
    for act in Action::ALL {
        p.brain.enter(act);
        p.brain.manual = true;
        for n in 0..24 {
            p.brain.t = match act {
                Leap | Hop => 0.5,
                Trip => 0.8,
                Tiptoe | Press | Poke => 0.12,
                _ => 0.92,
            };
            p.brain.view_angle = Some((n as f32 * 15.).to_radians());
            p.step(r);
            if !p.collisions.is_empty() {
                println!("{act:?} {n} {:?}", p.collisions);
            }
            let mid = (p.drawing.bounds().0 + p.drawing.bounds().1) * 0.5;
            c.view.origin = Vec2::new(96. - mid.x * c.view.scale, 96. + mid.y * c.view.scale);
            let img = c.frame(&p.drawing)?;
            for (j, row) in img.as_chunks::<{ 192 * 4 }>().0.iter().enumerate() {
                let k = ((n / 6 * 192 + j) * 192 * 6 + n % 6 * 192) * 4;
                sheet[k..k + row.len()].copy_from_slice(row);
            }
        }
        capture::save(
            output.join(format!("{act:?}.png")),
            192 * 6,
            192 * 4,
            &sheet,
        )?;
    }
    Ok(())
}

#[test]
#[ignore]
fn hair_review() -> Result<()> {
    let root = PathBuf::from(std::env::var("MIGU_OUT")?);
    std::fs::create_dir_all(&root)?;
    let r = rig();
    let mut p = pet();
    let mut cam = capture::Camera::new(r, 640, 504, 1.)?;
    for (i, angle) in [0., -0.46, 0.46, -1.04, 1.04, 0., 0.0]
        .into_iter()
        .enumerate()
    {
        p.brain.enter(if i == 5 {
            Brush
        } else if i == 6 {
            Rest
        } else {
            Stand
        });
        p.brain.manual = true;
        p.brain.view_angle = Some(angle);
        steps(&mut p, 28);
        cam.view.scale = 516. / rig::HEAD_SCALE;
        let q = &p.drawing.points[r.parts[rig::FACE].vertices.clone()];
        let c = q.iter().copied().sum::<Vec3>() / (q.len() as f32);
        cam.view.origin = Vec2::new(320. - c.x * cam.view.scale, 300. + c.y * cam.view.scale);
        let path = match i {
            0 => "fringe.png".to_owned(),
            5 => "lift.png".to_owned(),
            _ => format!("fringe{i}.png"),
        };
        capture::save(root.join(path), 640, 504, &cam.frame(&p.drawing)?)?;
    }
    Ok(())
}

#[test]
#[ignore]
fn pull_review() -> Result<()> {
    let root = PathBuf::from(std::env::var("MIGU_OUT")?);
    std::fs::create_dir_all(&root)?;
    let r = rig();
    let mut cam = capture::Camera::new(r, 368, 360, 1.)?;
    cam.view.scale = 340. / rig::HEAD_SCALE;
    let mut sheet = vec![255; 368 * 4 * 360 * 3 * 4];
    for (j, ang) in [0., 0.77, -0.56].into_iter().enumerate() {
        let mut p = pet();
        p.brain.view_angle = Some(ang);
        for (i, pull) in [0., 0.35, 0.70, 1.].into_iter().enumerate() {
            if i != 0 {
                p.brain
                    .respond(Intent::Brush(if j == 2 { -pull } else { pull }));
            }
            steps(&mut p, 10);
            let q = &p.drawing.points[r.parts[rig::FACE].vertices.clone()];
            let c = q.iter().copied().sum::<Vec3>() / (q.len() as f32);
            cam.view.origin = Vec2::new(184. - c.x * cam.view.scale, 235. + c.y * cam.view.scale);
            let data = cam.frame(&p.drawing)?;
            for (y, row) in data.as_chunks::<{ 368 * 4 }>().0.iter().enumerate() {
                let k = ((360 * j + y) * 368 * 4 + i * 368) * 4;
                sheet[k..k + row.len()].copy_from_slice(row);
            }
        }
    }
    capture::save(
        root.join("fringe-motion.png"),
        368 * 4,
        360,
        &sheet[..368 * 4 * 360 * 4],
    )?;
    capture::save(root.join("pull.png"), 368 * 4, 360 * 3, &sheet)
}

#[test]
#[ignore]
fn record_drag() -> Result<()> {
    use std::io::Write;
    const HZ: usize = 120;
    const DIV: usize = HZ / crate::timing::FPS;
    const SAMPLES: usize = crate::timing::AUDIO_FRAME;
    const FRAMES: usize = 4 * HZ;
    let root = PathBuf::from(std::env::var("MIGU_OUT")?);
    std::fs::create_dir_all(&root)?;
    let silent = root.join("drag-video.mp4");
    let mut encoder = video_encoder(&silent, "800x526", &crate::timing::FPS.to_string())?;
    let mut pipe = encoder.stdin.take().unwrap();
    let mut player = audio::Player::new(voice::RATE);
    let mut sound = vec![0f32; FRAMES / DIV * SAMPLES];
    let r = rig();
    let mut cam = capture::Camera::new(r, 800, 526, 1.48)?;
    let mut p = Pet::new(r, 987654321, cam.view.limits());
    p.brain.x = -0.87;
    p.pose(r);
    let start = grab_tie(&mut p);
    for i in 0..FRAMES {
        let t = i as f32 / HZ as f32;
        let u = t.min(2.52);
        let q = start
            + Vec2::new(
                1.85 * brain::ease(u, 0.20, 1.61) - 0.75 * brain::ease(u, 1.64, 2.51),
                1.01 * brain::beat(u, 0.10, 0.95, 2.80) + 0.37 * brain::beat(u, 1.45, 2.11, 2.87),
            );
        if i <= 303 {
            p.moved(r, q, t);
        }
        if i == 303 {
            assert_eq!(p.brain.act, Hold);
            p.button(r, false, t);
        }
        p.advance(r, 1. / HZ as f32, t);
        check(&p);
        if (i + 1) % DIV != 0 {
            continue;
        }
        let shown = i / DIV;
        let mut frame = cam.frame(&p.drawing)?;
        capture::pointer(&mut frame, &cam.view, q, i < 303);
        pipe.write_all(&frame)?;
        player.render(
            &mut sound[shown * SAMPLES..(shown + 1) * SAMPLES],
            1,
            audio::Mix::from_pet(&p),
        );
    }
    drop(pipe);
    anyhow::ensure!(encoder.wait()?.success(), "encoder failed");
    assert_eq!(p.frame, (4 * crate::timing::FPS) as u64);
    add_voice(&silent, &root.join("drag.mp4"), &sound)
}

/// One continuous take. After standing for the greeting, every response is
/// driven by cursor samples through the same recognizer as the window.
#[test]
#[ignore]
fn record_play() -> Result<()> {
    use std::io::Write;
    let root = PathBuf::from(std::env::var("MIGU_OUT")?);
    std::fs::create_dir_all(&root)?;
    let silent = root.join("migu-video.mp4");
    let mut encoder = video_encoder(&silent, "960x640", &crate::timing::FPS.to_string())?;
    let mut pipe = encoder.stdin.take().unwrap();
    let mut player = audio::Player::new(voice::RATE);
    const FRAMES: usize = 367;
    const AUDIO_FRAME: usize = crate::timing::AUDIO_FRAME;
    let mut sound = vec![0f32; FRAMES * AUDIO_FRAME];
    let mut last_cue = voice::Cue::default();
    let r = rig();
    let mut cam = capture::Camera::new(r, 960, 640, 1.53)?;
    let mut p = Pet::new(r, 987654321, cam.view.limits());
    p.brain.x = -0.84;
    p.pose(r);
    let goal = Vec2::new(0.84, 1.51);
    let mut seen = vec![];
    let mut pressed = false;
    let mut start = Vec2::ZERO;
    let mut last = Vec2::ZERO;
    let mut hang = None;
    for f in 0..FRAMES {
        let t = f as f32 * DT;
        let u = |a: usize, b: usize| brain::ease(f as f32, a as f32, b as f32);
        if f == 12 {
            p.brain.enter(Rise);
        }
        if p.brain.act == Hang && hang.is_none() {
            hang = Some(f);
        }
        let q = match f {
            0..=52 => None,
            53..=63 => Some(Vec2::new(2.25, 1.94).lerp(goal, u(53, 63))),
            64..=83 => {
                Some(goal + Vec2::X * 0.29 * ((f - 63) as f32 * std::f32::consts::TAU * 0.15).sin())
            }
            84..=156 => {
                let motion = hang.map_or(0., |k| brain::ease(f as f32, k as f32, k as f32 + 33.33));
                Some(goal + Vec2::new(-1.1 * motion, 0.19 * (std::f32::consts::TAU * motion).sin()))
            }
            157..=171 => Some(last),
            172..=182 => {
                if f == 172 {
                    start = last;
                }
                let bang = bang_tip(&p);
                Some(start.lerp(bang, u(172, 182)))
            }
            183..=201 => {
                if f == 183 {
                    start = last;
                }
                Some(start + Vec2::new(0.085, 0.401) * u(183, 195))
            }
            202..=211 => {
                if f == 202 {
                    start = last;
                }
                Some(start.lerp(Vec2::new(1.1, 1.82), u(202, 211)))
            }
            212..=261 => Some(last),
            262..=272 => {
                if f == 262 {
                    start = last;
                }
                Some(start.lerp(Vec2::new(p.brain.x - 0.12, 0.97), u(262, 272)))
            }
            273..=322 => Some(Vec2::new(
                p.brain.x - 0.12 * ((f - 273) as f32 * std::f32::consts::TAU / 13.3333).cos(),
                0.97,
            )),
            _ => {
                if f == 323 {
                    start = last;
                }
                Some(start.lerp(Vec2::new(2.2, 1.66), u(323, 336)))
            }
        };
        if let Some(pos) = q
            && pos != last
        {
            p.moved(r, pos, t);
            last = pos;
        }
        if matches!(f, 153 | 183 | 273) {
            pressed = true;
            p.button(r, true, t);
        }
        if matches!(f, 154 | 201 | 323) {
            pressed = false;
            p.button(r, false, t);
        }
        p.step(r);
        let cue = p.voice.cue;
        if cue != last_cue {
            last_cue = cue;
            if let Some(id) = cue.take() {
                println!(
                    "voice {f:3} {:.2}  {:?}  {} {}",
                    t,
                    p.brain.act,
                    voice::TAKES[id].name,
                    voice::TAKES[id].text
                );
            }
        }
        player.render(
            &mut sound[f * AUDIO_FRAME..(f + 1) * AUDIO_FRAME],
            1,
            audio::Mix::from_pet(&p),
        );
        if seen.last() != Some(&p.brain.act) {
            println!("frame {f} {:?} x={:.2}", p.brain.act, p.brain.x);
            seen.push(p.brain.act);
        }
        check(&p);
        let mut frame = cam.frame(&p.drawing)?;
        if let Some(pos) = q {
            capture::pointer(&mut frame, &cam.view, pos, pressed);
        }
        pipe.write_all(&frame)?;
    }
    drop(pipe);
    anyhow::ensure!(encoder.wait()?.success(), "encoder failed");
    assert!(
        p.voice.playing().is_none(),
        "speech cut off at the end of the clip"
    );
    let peak = sound.iter().copied().map(f32::abs).fold(0., f32::max);
    assert!((0.1..0.9).contains(&peak));
    add_voice(&silent, &root.join("migu.mp4"), &sound)?;
    for act in [
        Rise, Wave, Chase, Hang, Land, Brush, Fix, Stamp, Sulk, Pat, Delight,
    ] {
        assert!(seen.contains(&act), "{act:?}");
    }
    Ok(())
}

#[test]
#[ignore]
fn effects_sheet() -> Result<()> {
    const W: usize = 360;
    const H: usize = 340;
    const COLS: usize = 4;
    let root = PathBuf::from(std::env::var("MIGU_OUT")?);
    std::fs::create_dir_all(&root)?;
    let r = rig();
    let mut camera = capture::Camera::new(r, W as u32, H as u32, 1.)?;

    let shots = [
        (Skip, 13, 0.65),
        (Trip, 17, 0.44),
        (Pant, 9, -0.14),
        (Pat, 9, 0.14),
        (Notice, 5, 0.),
        (Hop, 11, -0.09),
        (Hold, 20, 0.),
        (Land, 5, 0.),
        (Poke, 4, 0.18),
        (Stamp, 9, -0.05),
        (Sulk, 13, -0.12),
        (Delight, 12, 0.),
        (Wave, 18, 0.),
        (Trip, 10, 0.44),
        (Run, 10, 0.88),
        (Hang, 5, 0.),
    ];
    let rows = shots.len().div_ceil(COLS);
    let mut sheet = vec![255; W * H * 4 * COLS * rows];
    for (i, (action, n, angle)) in shots.into_iter().enumerate() {
        let mut p = pet();
        p.brain.manual = true;
        p.brain.view_angle = Some(angle);
        p.brain.enter(Stand);
        steps(&mut p, 10);
        p.brain.enter(action);
        steps(&mut p, n);
        let (a, b) = p.drawing.bounds();
        let margin = if action == Trip { 78. } else { 34. };
        let scale = 143.0_f32.min((W as f32 - margin) / (b.x - a.x));
        camera.view.scale = scale;
        let center = Vec2::new(
            (a.x + b.x) * 0.5,
            if matches!(action, Hold | Hang) {
                a.y - 0.09
            } else {
                0.
            },
        );
        camera.view.origin =
            Vec2::new(W as f32 * 0.5, H as f32 - 29.) - center * Vec2::new(scale, -scale);
        let data = camera.frame(&p.drawing)?;
        for (y, row) in data.as_chunks::<{ W * 4 }>().0.iter().enumerate() {
            let k = ((i / COLS * H + y) * W * COLS + i % COLS * W) * 4;
            sheet[k..k + row.len()].copy_from_slice(row);
        }
    }
    capture::save(
        root.join("effects.png"),
        (W * COLS) as u32,
        (H * rows) as u32,
        &sheet,
    )
}

/// A continuous performance for checking the accents against the voice.
#[test]
#[ignore]
fn record_effects() -> Result<()> {
    use std::io::Write;
    let root = PathBuf::from(std::env::var("MIGU_OUT")?);
    std::fs::create_dir_all(&root)?;
    let silent = root.join("effects-video.mp4");
    let mut encoder = video_encoder(&silent, "1024x600", &crate::timing::FPS.to_string())?;
    let mut pipe = encoder.stdin.take().unwrap();
    let mut player = audio::Player::new(voice::RATE);
    const FRAMES: usize = 325;
    const N: usize = crate::timing::AUDIO_FRAME;
    let mut sound = vec![0f32; FRAMES * N];
    let r = rig();
    let mut cam = capture::Camera::new(r, 1024, 600, 1.)?;
    cam.view.scale = 213.;
    cam.view.origin.y = 545.;
    let mut p = Pet::new(r, 1709, cam.view.limits());
    p.brain.manual = true;
    p.brain.x = -1.48;
    p.brain.view_angle = Some(0.);
    p.brain.enter(Stand);
    steps(&mut p, 9);
    let mut grip = Vec2::ZERO;
    let mut pointer = Vec2::ZERO;
    let mut press = false;
    let mut actions = Vec::new();
    for i in 0..FRAMES {
        let t = i as f32 * DT;
        let tween = |a, b| brain::ease(i as f32, a as f32, b as f32);
        match i {
            4 => p.brain.enter(Skip),
            31 => p.brain.enter(Run),
            51 => p.brain.enter(Trip),
            83 => p.brain.enter(Pant),
            118 => p.brain.enter(Rise),
            143 => p.brain.enter(Hop),
            168 => {
                p.brain.manual = false;
                p.brain.enter(Stand);
                grip = visible(&p, rig::TIE);
            }
            179 => {
                p.button(r, true, t);
                press = true;
            }
            224 => {
                p.button(r, false, t);
                press = false;
            }
            _ => {}
        }
        p.brain.view_angle = Some(0.85 * tween(3, 9) + 0.34 * tween(28, 35) - 1.19 * tween(74, 90));
        if (4..51).contains(&i) {
            p.brain.x += 0.86 * DT;
        }
        if (168..179).contains(&i) {
            pointer = Vec2::new(2.52, 1.65).lerp(grip, tween(168, 178));
        } else if (179..224).contains(&i) {
            let wobble = 0.18 * (tween(200, 220) * std::f32::consts::TAU * 3.).sin();
            pointer = grip
                + Vec2::new(
                    -1.21 * tween(180, 207) + wobble,
                    0.89 * tween(179, 194) - 0.36 * tween(203, 223),
                );
        } else if (224..243).contains(&i) {
            pointer = (grip + Vec2::new(-1.21, 0.53)).lerp(Vec2::new(-0.18, 1.74), tween(224, 236));
        } else if (243..258).contains(&i) {
            pointer =
                Vec2::new(-0.18, 1.74).lerp(Vec2::new(p.brain.x - 0.12, 1.19), tween(243, 258));
        } else if (258..279).contains(&i) {
            pointer = Vec2::new(
                p.brain.x - 0.12 * ((i - 258) as f32 * std::f32::consts::PI / 6.66667).cos(),
                1.19,
            );
        } else if i >= 279 {
            pointer =
                Vec2::new(p.brain.x + 0.12, 1.19).lerp(Vec2::new(2.56, 1.85), tween(279, 296));
        }
        if (168..297).contains(&i) {
            p.moved(r, pointer, t);
        }
        if i == 258 {
            p.button(r, true, t);
            press = true;
        }
        if i == 278 {
            p.button(r, false, t);
            press = false;
        }
        if i == 297 {
            p.cancel();
        }
        p.step(r);
        if actions.last() != Some(&p.brain.act) {
            println!("take {i} {:?} at {:.2}", p.brain.act, p.brain.x);
            actions.push(p.brain.act);
        }
        let mut data = cam.frame(&p.drawing)?;
        if (168..297).contains(&i) {
            capture::pointer(&mut data, &cam.view, pointer, press);
        }
        pipe.write_all(&data)?;
        player.render(&mut sound[i * N..(i + 1) * N], 1, audio::Mix::from_pet(&p));
    }
    drop(pipe);
    anyhow::ensure!(encoder.wait()?.success(), "encoder failed");
    assert!(sound.iter().all(|x| x.abs() < 0.92));
    for act in [
        Skip, Run, Trip, Pant, Hop, Hold, Drop, Land, Sulk, Pat, Delight,
    ] {
        assert!(actions.contains(&act), "{act:?}");
    }
    assert!(actions.windows(3).any(|w| w == [Drop, Land, Sulk]));
    add_voice(&silent, &root.join("effects.mp4"), &sound)
}

#[test]
#[ignore]
fn record_grips() -> Result<()> {
    use brain::ease;
    const FRAMES: usize = 153;
    let r = rig();
    let shots = [(5, 1.), (20, -1.), (16, 1.), (1, 1.)];
    let mut start = Vec2::ZERO;
    record_pointer_play("grips", shots.len() * FRAMES, |p, i, limits| {
        let k = i % FRAMES;
        let t = k as f32 / 60.;
        let (part, side) = shots[i / FRAMES];
        if k == 0 {
            *p = Pet::new(r, 987654321, limits);
            p.brain.enter(Stand);
            p.brain.view_angle = Some(0.);
            steps(p, 14);
            start = grip_point(p, part, side);
            p.moved(r, start, t);
            p.button(r, true, t);
        }
        let end = Vec2::new(0.11 * side, 2.30);
        let q = start.lerp(end, ease(t, 0.15, 1.03))
            + Vec2::X
                * side
                * (0.36 * brain::beat(t, 0.9, 1.24, 1.63) + 1.21 * ease(t, 1.74, 2.28));
        if k != 0 {
            p.moved(r, q, t);
        }
        if k == 99 {
            assert_eq!(p.brain.act, Hold);
            assert_eq!(p.brain.hold.unwrap().part, part);
            p.button(r, false, t);
        }
        p.advance(r, 1. / 60., t);
        check(p);
        Ok((q, k < 99))
    })
}

#[test]
#[ignore]
fn record_swing() -> Result<()> {
    let r = rig();
    record_pointer_play("swing", 60 * 10, |p, i, limits| {
        let t = i as f32 / 60.;
        if i == 0 {
            *p = Pet::new(r, 987654321, limits);
            p.brain.enter(Stand);
            steps(p, 14);
            p.brain.chase_active = true;
            p.brain.enter(Tiptoe);
        }
        let weight = brain::ease(t, 1., 1.65) * (1. - brain::ease(t, 7.36, 8.));
        let q =
            Vec2::new(0.13 + 1.2 * brain::ease(t, 8.7, 9.4), 1.64) + playground(t - 1.) * weight;
        p.moved(r, q, t);
        if i == 510 {
            p.button(r, true, t);
        }
        p.advance(r, 1. / 60., t);
        check(p);
        if (90..510).contains(&i) {
            assert_eq!(p.brain.act, Hang);
            assert!(p.collisions.is_empty(), "{i}: {:?}", p.collisions);
        }
        Ok((q, i == 510))
    })
}

#[test]
#[ignore]
fn record_shake() -> Result<()> {
    use brain::ease;
    let r = rig();
    let mut start = Vec2::ZERO;
    record_pointer_play("shake", 60 * 7, |p, i, limits| {
        let t = i as f32 / 60.;
        if i == 0 {
            *p = Pet::new(r, 987654321, limits);
            start = grab_tie(p);
        }
        let strength = ease(t, 1.75, 1.95) * (1. - ease(t, 3.94, 4.27));
        let x = 0.34 * strength * (t * std::f32::consts::TAU * 3.25).sin();
        let q = start.lerp(Vec2::new(x, 1.62), ease(t, 0.15, 1.03)) + Vec2::X * ease(t, 4.55, 5.21);
        p.moved(r, q, t);
        if i == 270 {
            assert!(p.brain.shakes > 0 && p.brain.hold.is_some());
            p.button(r, false, t);
        }
        p.advance(r, 1. / 60., t);
        check(p);
        Ok((q, i < 270))
    })
}

#[test]
#[ignore]
fn record_spin() -> Result<()> {
    use brain::ease;
    let r = rig();
    let mut seen = Vec::new();
    let mut dizzy = false;
    record_pointer_play("spin", 60 * 10, |p, i, limits| {
        let t = i as f32 / 60.;
        if i == 0 {
            *p = Pet::new(r, 987654321, limits);
            p.brain.enter(Stand);
            steps(p, 14);
            p.brain.chase_active = true;
            p.brain.enter(Tiptoe);
        }
        let angle = std::f32::consts::TAU * 2.0 * (t - 2.25).clamp(0., 1.5);
        let q = Vec2::new(
            0.13 + 0.56 * ease(t, 1., 1.32) - 1.25 * ease(t, 1.39, 1.86)
                + 0.94 * ease(t, 1.89, 2.25)
                + 1.12 * ease(t, 5.12, 5.78),
            1.60,
        ) + Vec2::Y * (0.09 * ease(t, 0.96, 1.40))
            + 0.38 * (Vec2::from_angle(angle) - Vec2::X);
        p.moved(r, q, t);
        if i == 303 && p.brain.act == Hang {
            p.button(r, true, t);
        }
        p.advance(r, 1. / 60., t);
        check(p);
        if seen.last() != Some(&p.brain.act) {
            seen.push(p.brain.act);
            println!("catch {i}: {:?} {:?}", p.brain.act, p.drawing.bounds());
        }
        assert!(
            p.collisions.is_empty(),
            "frame {i} {:?} {:?}",
            p.brain.act,
            p.collisions
        );
        dizzy |= p.drawing.face[0] == 8.;
        Ok((q, false))
    })?;
    assert!(dizzy && seen.windows(3).any(|s| s == [Tiptoe, Leap, Hang]));
    assert!(
        seen.windows(4).any(|s| s == [Drop, Land, Cry, Rest]),
        "{seen:?}"
    );
    Ok(())
}

#[test]
#[ignore]
fn record_throw() -> Result<()> {
    let r = rig();
    let mut grip = Vec2::ZERO;
    let mut saw_sulk = false;
    record_pointer_play("throw", 360, |p, i, limits| {
        let t = i as f32 / 60.;
        if i == 0 {
            *p = Pet::new(r, 987654321, limits);
            p.brain.enter(Stand);
            steps(p, 14);
            grip = grab_tie(p);
        }
        let q = match i {
            0..=71 => grip + Vec2::new(0.24, 0.82 * i as f32 / 71.),
            72..=77 => grip + Vec2::new(0.24 + 0.10 * (i - 71) as f32, 0.82),
            _ => grip + Vec2::new(1.28, 0.30),
        };
        p.moved(r, q, t);
        if i == 78 {
            p.button(r, false, t);
            assert!(p.brain.hard_landing && matches!(p.brain.act, Drop));
        }
        p.advance(r, 1. / 60., t);
        saw_sulk |= p.brain.act == Sulk;
        assert!(p.collisions.is_empty(), "{i}: {:?}", p.collisions);
        Ok((q, i < 78))
    })?;
    assert!(saw_sulk);
    Ok(())
}

#[test]
#[ignore]
fn spin_profile() {
    let r = rig();
    for part in [
        rig::TIE,
        rig::SLEEVES[1],
        rig::BOOTS[0],
        rig::TAILS[0],
        rig::CAP,
        999,
    ] {
        let mut p = pet();
        p.brain.enter(Stand);
        p.brain.view_angle = Some(0.);
        steps(&mut p, 14);
        let center = Vec2::new(0., 2.17);
        let start = center + Vec2::X * 0.46;
        if part == 999 {
            p.moved(r, start, 0.);
            p.brain.enter(Hang);
        } else {
            let q = grip_point(&p, part, 1.);
            p.moved(r, q, 0.);
            p.button(r, true, 0.);
            p.moved(r, q + Vec2::X * 0.36, 0.045);
            p.moved(r, start, 0.112);
        }
        steps(&mut p, 23);
        assert!(matches!(p.brain.act, Hang | Hold));
        let mut times = Vec::new();
        let mut full = Vec::new();
        let mut prev = None;
        let mut last_offset = None;
        let mut jump = 0.0_f32;
        let mut last_pin = None;
        let mut edge_step = 0.0_f32;
        let mut delta = Vec::new();
        let mut total = 0.;
        for i in 1..=240 {
            let t = i as f32 / 120.;
            let dest = center + Vec2::from_angle(std::f32::consts::TAU * 2.15 * t) * 0.46;
            let begin = std::time::Instant::now();
            let frame = p.frame;
            let shown = p.drawing.screen_point(p.drawing.points[0].truncate());
            p.moved(r, dest, t + 1.21);
            p.advance(r, 1. / 120., t + 1.21);
            let ms = begin.elapsed().as_secs_f32() * 1e3;
            times.push(ms);
            if p.frame != frame {
                full.push(ms);
                assert_eq!(i % physics::SUBSTEPS, 0);
            } else {
                assert_eq!(
                    shown,
                    p.drawing.screen_point(p.drawing.points[0].truncate())
                );
            }
            let pt = |part: usize| {
                p.drawing.screen_point(
                    p.physics_drawing().points[r.parts[part].vertices.start].truncate(),
                )
            };
            let dir = (pt(rig::CAP) - (pt(16) + pt(17)) * 0.5).to_angle();
            // Residual head motion after accounting for the change of
            // heading and the travel of the pin, in model metres.
            let pin = p.brain.hold.map_or(dest, |hit| {
                p.drawing
                    .screen_point(hit.position(r, &p.physics_drawing().points).truncate())
            });
            let offset = Vec2::from_angle(-dir).rotate(pt(rig::CAP) - pin);
            if let Some(last) = last_pin
                && i > 40
            {
                edge_step = edge_step.max((pin - dest).distance(last));
            }
            last_pin = Some(pin - dest);
            if let Some(last) = last_offset
                && i > 40
            {
                jump = jump.max(offset.distance(last));
            }
            last_offset = Some(offset);
            if let Some(last) = prev
                && i > 40
            {
                let inc = brain::wrap(dir - last);
                total += inc;
                delta.push(inc.abs().to_degrees());
            }
            prev = Some(dir);
        }
        assert_eq!(full.len(), 2 * crate::timing::FPS);
        times.sort_by(f32::total_cmp);
        full.sort_by(f32::total_cmp);
        delta.sort_by(f32::total_cmp);
        assert!(
            delta[0] > 0.08 && delta[199] < 12.,
            "stutter in grip {part}"
        );
        assert!(jump < 0.08, "grip {part} jumped {jump}");
        println!(
            "PERF {part} CPU avg {:.2} p95 {:.2} max {:.2} pose median {:.2} angle jumps median {:.2} p95 {:.2} max {:.2} still {} / {} total {:.2} shift {jump:.3} clip {edge_step:.3}",
            times.iter().sum::<f32>() / times.len() as f32,
            times[times.len() * 95 / 100],
            times.last().unwrap(),
            full[full.len() / 2],
            delta[100],
            delta[190],
            delta[199],
            delta.iter().filter(|&&s| s < 0.08).count(),
            delta.len(),
            total
        );
    }
}

#[test]
#[ignore]
fn expression_sheet() -> Result<()> {
    const W: usize = 380;
    const H: usize = 286;
    const GAP: usize = 10;
    const STRIDE: usize = W * 3 + GAP * 2;
    let root = PathBuf::from(std::env::var("MIGU_OUT")?);
    std::fs::create_dir_all(&root)?;
    let r = rig();
    let mut cam = capture::Camera::new(r, W as u32, H as u32, 1.)?;
    let scale = 307.;
    cam.view.scale = scale;
    let mut sheet = vec![255; STRIDE * (H * 2 + GAP) * 4];
    let mut p = pet();
    p.brain.enter(Stand);
    p.brain.view_angle = Some(0.);
    steps(&mut p, 18);
    // Use the same front view to compare the printed oval and the inked expressions.
    for (i, (mode, blink)) in [(0., 0.), (0., 1.), (1., 0.), (5., 0.), (7., 0.), (8., 0.)]
        .into_iter()
        .enumerate()
    {
        p.brain.blink = blink;
        p.pose(r);
        p.drawing.face[0] = mode;
        p.drawing.face[1] = 0.;
        let pts = &p.drawing.points[r.parts[rig::FACE].vertices.clone()];
        let center = pts.iter().copied().sum::<Vec3>() / pts.len() as f32;
        cam.view.origin = Vec2::new(
            W as f32 * 0.5 - center.x * scale,
            H as f32 * 0.50 + center.y * scale,
        );
        let data = cam.frame(&p.drawing)?;
        for (y, row) in data.as_chunks::<{ W * 4 }>().0.iter().enumerate() {
            let k = ((i / 3 * (H + GAP) + y) * STRIDE + i % 3 * (W + GAP)) * 4;
            sheet[k..k + row.len()].copy_from_slice(row);
        }
    }
    capture::save(
        root.join("expressions.png"),
        STRIDE as u32,
        (H * 2 + GAP) as u32,
        &sheet,
    )
}

#[test]
#[ignore]
fn dizzy_cycle() -> Result<()> {
    let root = PathBuf::from(std::env::var("MIGU_OUT")?).join("dizzy");
    std::fs::create_dir_all(&root)?;
    let r = rig();
    let mut p = pet();
    p.brain.manual = true;
    p.brain.view_angle = Some(0.);
    p.brain.enter(Stand);
    steps(&mut p, acting::DIZZY_FRAMES - 1);
    let mut cam = capture::Camera::new(r, 400, 424, 1.)?;
    cam.view.scale = 202.;
    cam.view.origin.y = 396.;
    p.brain.spin.dizzy = 2.35;
    for i in 0..acting::DIZZY_FRAMES {
        p.step(r);
        assert_eq!(p.drawing.face[0], 8.);
        let frame = cam.frame(&p.drawing)?;
        capture::save(root.join(format!("{i:02}.png")), 400, 424, &frame)?;
    }
    Ok(())
}

#[test]
#[ignore]
fn record_greeting() -> Result<()> {
    let r = rig();
    let mut contacts = Vec::new();
    record_pointer_play("greeting", 60 * 6, |p, i, limits| {
        let t = i as f32 / 60.;
        if i == 0 {
            *p = Pet::new(r, 987654321, limits);
            p.brain.manual = true;
            p.brain.enter(Stand);
            steps(p, 16);
        }
        let q = Vec2::new(
            -1.54 + 3.12 * brain::ease(t, 2.42, 3.12),
            1.82 - 1.37 * brain::ease(t, 1.17, 1.84) + 1.63 * brain::ease(t, 3.87, 4.51),
        );
        p.moved(r, q, t);
        match i {
            6 | 191 => p.brain.enter(Wave),
            158 | 341 => p.brain.enter(Stand),
            _ => {}
        }
        p.advance(r, 1. / 60., t);
        check(p);
        if !p.collisions.is_empty() {
            contacts.push((i, p.collisions.clone()));
        }
        Ok((q, false))
    })?;
    assert!(contacts.is_empty(), "{contacts:?}");
    Ok(())
}

#[test]
#[ignore]
fn record_forehead() -> Result<()> {
    let r = rig();
    let mut start = Vec2::ZERO;
    // Repeat the same vertical lift on the fringe and on the face.
    record_pointer_play("forehead", 60 * 6, |p, i, limits| {
        let k = i % 180;
        let t = k as f32 / 60.;
        if k == 0 {
            *p = Pet::new(r, 987654321, limits);
            p.brain.enter(Stand);
            p.brain.view_angle = Some(0.);
            steps(p, 16);
            start = seam_point(p, 0.108, i < 180);
            p.brain.view_angle = None;
            p.moved(r, start, t);
            p.button(r, true, t);
        }
        let q = start + Vec2::Y * 0.93 * (brain::ease(t, 0.18, 0.81) - brain::ease(t, 2.15, 2.61));
        p.moved(r, q, t);
        if k == 158 {
            p.button(r, false, t);
        }
        p.advance(r, 1. / 60., t);
        if (52..128).contains(&k) {
            assert_eq!(p.brain.act, Hold);
        }
        check(p);
        Ok((q, k < 158))
    })
}

#[test]
#[ignore]
fn record_reach() -> Result<()> {
    let r = rig();
    record_pointer_play("reach", 300, |p, i, limits| {
        if i == 0 {
            *p = Pet::new(r, 987654321, limits);
            p.brain.enter(Stand);
            steps(p, 14);
            p.brain.chase_active = true;
            p.brain.enter(Tiptoe);
        }
        let t = i as f32 / 60.;
        let rise = brain::ease(t, 0.94, 1.96);
        let swing = brain::ease(t, 1.75, 2.12) * (1. - brain::ease(t, 3.5, 4.1));
        let q = Vec2::new(
            -0.13 + 0.27 * brain::ease(t, 0.09, 0.52) + 1.1 * brain::ease(t, 4.3, 4.8),
            0.565 + 1.04 * rise,
        ) + playground(t - 1.96) * swing;
        p.moved(r, q, t);
        if i == 246 {
            p.button(r, true, t);
        }
        if i == 250 {
            p.button(r, false, t);
        }
        p.advance(r, 1. / 60., t);
        if (38..246).contains(&i) {
            assert_eq!(p.brain.act, Hang);
        }
        assert!(p.collisions.is_empty(), "{i}: {:?}", p.collisions);
        Ok((q, (246..250).contains(&i)))
    })
}

#[test]
#[ignore]
fn record_sleep() -> Result<()> {
    let r = rig();
    record_pointer_play("sleep", 330, |p, i, limits| {
        if i == 0 {
            *p = Pet::new(r, 987654321, limits);
            p.brain.manual = true;
            p.brain.side = -1.;
        }
        if i == 28 {
            p.brain.enter(Lie);
        }
        p.advance(r, 1. / 60., i as f32 / 60.);
        assert!(p.collisions.is_empty(), "{i}: {:?}", p.collisions);
        Ok((limits * 2., false))
    })
}

#[test]
#[ignore]
fn outfit_views() -> Result<()> {
    let root = PathBuf::from(std::env::var("MIGU_OUT")?);
    std::fs::create_dir_all(&root)?;
    let r = rig();
    const WIDTH: usize = 512;
    const HEIGHT: usize = 354;
    let mut cam = capture::Camera::new(r, WIDTH as u32, HEIGHT as u32, 1.)?;
    let mut sheet = vec![255; WIDTH * HEIGHT * 4 * 6];
    for (k, (act, yaw, frames)) in [
        (Stand, 0., 17),
        (Wave, -1.34, 20),
        (Rest, 0., 20),
        (Rest, -1.03, 20),
        (Wave, -0.62, 20),
        (Run, -1.21, 24),
    ]
    .into_iter()
    .enumerate()
    {
        let mut p = pet();
        p.brain.manual = true;
        p.brain.enter(act);
        p.brain.side = 1.;
        p.brain.view_angle = Some(yaw);
        steps(&mut p, frames);
        p.drawing.comics = false;
        let pts = &p.drawing.points;
        let middle = |id: usize| {
            let verts = &pts[r.parts[id].vertices.clone()];
            verts.iter().copied().sum::<Vec3>() / verts.len() as f32
        };
        let center = middle(rig::SKIRT).lerp(middle(rig::TIE), 0.60).truncate();
        cam.view.scale = 825.;
        cam.view.origin = Vec2::new(WIDTH as f32, HEIGHT as f32) * 0.5
            + center * Vec2::new(-cam.view.scale, cam.view.scale);
        let image = cam.frame(&p.drawing)?;
        for (j, row) in image.as_chunks::<{ WIDTH * 4 }>().0.iter().enumerate() {
            let i = ((k / 2 * HEIGHT + j) * 2 + k % 2) * WIDTH * 4;
            sheet[i..i + row.len()].copy_from_slice(row);
        }
    }
    capture::save(
        root.join("outfit.png"),
        WIDTH as u32 * 2,
        HEIGHT as u32 * 3,
        &sheet,
    )
}

/// Her place on the website before she wakes up there, with the same seed.
#[test]
#[ignore]
fn export_site_still() -> Result<()> {
    let root = PathBuf::from(std::env::var("MIGU_OUT")?);
    std::fs::create_dir_all(&root)?;
    let (w, h) = (640, 600);
    let mut cam = capture::Camera::new(rig(), w, h, 1.)?;
    cam.view = View {
        size: [w, h],
        scale: 288.,
        origin: Vec2::new(w as f32 * 0.5, h as f32 - 3.),
        paper: wgpu::Color::TRANSPARENT,
    };
    let mut still = cam.frame(&Pet::new(rig(), 7, cam.view.limits()).drawing)?;
    for p in still.as_chunks_mut::<4>().0.iter_mut().filter(|p| p[3] > 0) {
        for k in 0..3 {
            p[k] = (u32::from(p[k]) * 255 / u32::from(p[3])).min(255) as u8;
        }
    }
    capture::save(root.join("still.png"), w, h, &still)
}

/// Minimum-jerk progress: the speed profile of an unhurried hand.
fn hand(s: f32) -> f32 {
    let s = s.clamp(0., 1.);
    s * s * s * (10. + s * (6. * s - 15.))
}

/// One submovement of a hand on a mouse. It travels `by` in `time` seconds
/// from `start`, bowed sideways by `bow` of its length. A real movement is a
/// sum of these, overlapping, each one landing a little off.
fn stroke(t: f32, start: f32, time: f32, by: Vec2, bow: f32) -> Vec2 {
    let s = ((t - start) / time).clamp(0., 1.);
    by * hand(s) + Vec2::new(-by.y, by.x) * bow * 16. * (s * (1. - s)).powi(2)
}

/// The phase of a wobbly back and forth around `hz`. Its rate drifts, so no
/// two swings take the same time.
fn wobble(t: f32, hz: f32, seed: f32) -> f32 {
    let (a, w1, b, w2) = (0.13 * hz, 1.7 + seed, 0.08 * hz, 4.1 - seed);
    std::f32::consts::TAU
        * (hz * t
            + a / w1 * (1. - (w1 * t).cos())
            + b / w2 * ((seed).cos() - (w2 * t + seed).cos()))
}

/// Bilinear sample of an RGBA picture, its alpha premultiplied on the way.
fn sample(image: &[u8], width: usize, height: usize, at: Vec2) -> [f32; 4] {
    let (x0, y0) = (at.x.floor(), at.y.floor());
    let (fx, fy) = (at.x - x0, at.y - y0);
    let mut sum = [0.; 4];
    for (dx, dy, w) in [
        (0, 0, (1. - fx) * (1. - fy)),
        (1, 0, fx * (1. - fy)),
        (0, 1, (1. - fx) * fy),
        (1, 1, fx * fy),
    ] {
        let (x, y) = (x0 as i64 + dx, y0 as i64 + dy);
        if w == 0. || x < 0 || y < 0 || x >= width as i64 || y >= height as i64 {
            continue;
        }
        let p = &image[(y as usize * width + x as usize) * 4..][..4];
        let a = f32::from(p[3]) / 255.;
        for k in 0..3 {
            sum[k] += f32::from(p[k]) * a * w;
        }
        sum[3] += a * w;
    }
    sum
}

/// Ten seconds on a real desktop, filmed by a camera that follows her in.
/// `MIGU_DESK` holds `desk.png`, the 3600 x 2025 screen it was taken from,
/// `desk-small.png`, the same at 1920 x 1080, and `arrow.png`, the system
/// arrow at twice its 1920 x 1080 size.
#[test]
#[ignore]
fn record_desktop() -> Result<()> {
    use std::io::Write;
    const HZ: usize = 60;
    const FRAMES: usize = 10 * HZ;
    const SAMPLES: usize = timing::SAMPLE_RATE as usize / HZ;
    const SIZE: [u32; 2] = [1920, 1080];
    const W: usize = SIZE[0] as usize;
    let layers = PathBuf::from(std::env::var("MIGU_DESK")?);
    let load = |name: &str| -> Result<(usize, usize, Vec<u8>)> {
        let file = std::io::BufReader::new(std::fs::File::open(layers.join(name))?);
        let mut reader = png::Decoder::new(file).read_info()?;
        let mut data = vec![0; reader.output_buffer_size().unwrap_or_default()];
        let info = reader.next_frame(&mut data)?;
        anyhow::ensure!(info.color_type == png::ColorType::Rgba, "{name} isn't RGBA");
        Ok((info.width as usize, info.height as usize, data))
    };
    let (big_w, big_h, big) = load("desk.png")?;
    let (small_w, small_h, small) = load("desk-small.png")?;
    let (side, _, arrow) = load("arrow.png")?;
    let big_per = big_w as f32 / SIZE[0] as f32;

    let root = PathBuf::from(std::env::var("MIGU_OUT")?);
    std::fs::create_dir_all(&root)?;
    let silent = root.join("desktop-video.mp4");
    let mut encoder = video_encoder(&silent, "1920x1080", &HZ.to_string())?;
    let mut pipe = encoder.stdin.take().unwrap();
    let mut player = audio::Player::new(voice::RATE);
    let mut sound = vec![0f32; FRAMES * SAMPLES];
    let r = rig();
    let mut cam = capture::Camera::new(r, SIZE[0], SIZE[1], 1.)?;
    // The screen was 3600 pixels wide at 300%. Its taskbar starts at 1004.
    let dpi = 3. * 1920. / 3600.;
    let base = View {
        size: SIZE,
        scale: 104. * dpi,
        origin: Vec2::new(960., 1004. - 3. * dpi),
        paper: wgpu::Color::TRANSPARENT,
    };
    let window = ledges::WindowRect {
        id: 1,
        left: 930.,
        top: 437.,
        right: 1758.,
        bottom: 945.,
        fullscreen: false,
        platform: true,
    };
    let mut p = Pet::new(r, 987654321, base.limits());
    p.brain.walls = ledges::walls(&[window], &base);
    p.brain.set_ledges(ledges::visible(&[window], &base), 1.);
    p.brain.x = -2.55;
    p.brain.enter(Stand);
    p.pose(r);

    let call = Vec2::new(-1.5, 1.55);
    let over = Vec2::new(2.1, 4.95);
    let ease = brain::ease;
    let mut seen = vec![];
    let (mut chase, mut hang, mut landed, mut head) = (None::<f32>, None::<f32>, None::<f32>, None);
    let mut last = Vec2::ZERO;
    // The camera: centre on the 1920 x 1080 screen and the log of its zoom,
    // chasing its aim through two critically damped springs.
    let screen_mid = Vec2::new(960., 540.);
    let mut lens = [Vec3::new(960., 540., 0.); 2];
    let mut lens_speed = [Vec3::ZERO; 2];
    let fit = |c: Vec2, zoom: f32| {
        let half = screen_mid / zoom;
        c.clamp(half, Vec2::new(1920., 1080.) - half)
    };

    // The hand before she grabs: it comes over beside her, lands a little
    // short and corrects, then shakes, unevenly, until she runs to it.
    let first = |t: f32, chase: Option<f32>| {
        let start = Vec2::new(0.78, 0.92);
        let aim = call - start;
        let fade = chase.map_or(1., |c| 1. - ease(t, c + 0.25, c + 0.7));
        let reach = 0.33 * ease(t, 0.5, 0.68) * fade * (1. + 0.14 * (5.3 * t).sin());
        let phase = wobble((t - 0.5).max(0.), 3.1, 0.4);
        start
            + stroke(t, 0.04, 0.4, aim * 0.93, 0.11)
            + stroke(t, 0.4, 0.2, aim * 0.07, -0.2)
            + Vec2::new(1., 0.2) * reach * phase.sin()
            + Vec2::Y * 0.11 * reach * (2. * phase).sin()
    };
    // While she hangs: a few uneven swings, then a rising arc over the window
    // that lands short and is nudged into place.
    let swings = [
        (0.16, 0.34, Vec2::new(-0.34, 0.07), 0.22),
        (0.46, 0.42, Vec2::new(0.66, -0.05), -0.18),
        (0.84, 0.36, Vec2::new(-0.43, 0.04), 0.16),
    ];
    let swung: Vec2 = swings.iter().map(|s| s.2).sum();
    let second = |t: f32, h: f32| {
        let t = t - h;
        let carry = over - call - swung;
        swings
            .iter()
            .map(|&(at, time, by, bow)| stroke(t, at, time, by, bow))
            .sum::<Vec2>()
            + stroke(t, 0.98, 1.3, carry * 0.95, 0.06)
            + stroke(t, 2.12, 0.3, carry * 0.05, 0.)
            // A small lift of the hand after letting go.
            + stroke(t, 2.64, 0.3, Vec2::new(0.05, 0.1), 0.)
    };

    for f in 0..FRAMES {
        let t = f as f32 / HZ as f32;
        if p.brain.act == Chase && chase.is_none() {
            chase = Some(t);
        }
        if p.brain.act == Hang && hang.is_none() {
            hang = Some(t);
        }
        let dropped = hang.map(|h| h + 2.5);
        if landed.is_none()
            && dropped.is_some_and(|d| t > d + 0.2)
            && p.brain.y > 3.
            && !matches!(p.brain.act, Drop | Hang)
        {
            landed = Some(t);
        }
        let mut q = first(t, chase);
        if let Some(h) = hang {
            q += second(t, h);
        }
        if let Some(l) = landed {
            let held = first(1e3, chase) + second(1e3, hang.unwrap_or(0.));
            let top = *head.get_or_insert(Vec2::new(p.brain.x, p.brain.y + 1.02));
            let t = t - l;
            let aim = top - held;
            // Over to her head, the rub across its round top, and away.
            let rub = 0.16
                * ease(t, 0.92, 1.2)
                * (1. - ease(t, 2.75, 3.05))
                * (1. + 0.16 * (3.1 * t).sin());
            let x = rub * wobble((t - 0.92).max(0.), 1.25, 1.1).sin();
            q += stroke(t, 0.18, 0.55, aim * 0.94, -0.1)
                + stroke(t, 0.68, 0.22, aim * 0.06, 0.)
                + Vec2::new(x, -0.9 * x * x)
                + stroke(t, 3.05, 0.6, Vec2::new(1.95, -0.3), -0.14);
        }
        if q != last {
            p.moved(r, q, t);
            last = q;
        }
        for (at, down) in [(0., true), (0.09, false)] {
            if dropped.is_some_and(|d| t >= d + at && t - 1. / (HZ as f32) < d + at) {
                p.button(r, down, t);
            }
        }
        p.advance(r, 1. / HZ as f32, t);
        player.render(
            &mut sound[f * SAMPLES..(f + 1) * SAMPLES],
            1,
            audio::Mix::from_pet(&p),
        );
        if seen.last() != Some(&p.brain.act) {
            println!(
                "{t:.2} {:?} at {:.2} {:.2}",
                p.brain.act, p.brain.x, p.brain.y
            );
            seen.push(p.brain.act);
        }

        // Where the camera wants to be: the whole desk at first, then her and
        // the hand together, then close on her face once she sits.
        let her = base.screen(Vec2::new(p.brain.x, p.brain.y + 0.62));
        let hand_at = base.screen(q);
        let (aim, zoom) = match (chase, landed) {
            (_, Some(l)) if t > l + 0.3 => {
                (base.screen(Vec2::new(p.brain.x, p.brain.y + 0.78)), 2.0)
            }
            // The carry is planned, so frame the whole arc before it starts.
            _ if hang.is_some() => (base.screen((call + over) * 0.5 - Vec2::Y * 0.45), 1.08),
            (Some(c), _) if t > c + 0.15 => (
                her.lerp(hand_at, 0.4),
                if hang.is_some() { 1.3 } else { 1.45 },
            ),
            _ => (screen_mid, 1.0),
        };
        let aim = fit(aim, zoom).extend(f32::ln(zoom));
        let dt = 1. / HZ as f32;
        for (k, omega) in [(0, 3.2), (1, 4.2)] {
            let goal = if k == 0 { aim } else { lens[0] };
            let pull = (goal - lens[k]) * omega * omega - lens_speed[k] * 2. * omega;
            lens_speed[k] += pull * dt;
            lens[k] += lens_speed[k] * dt;
        }
        let zoom = lens[1].z.exp().max(1.);
        let centre = fit(lens[1].truncate(), zoom);
        cam.view = View {
            scale: base.scale * zoom,
            origin: (base.origin - centre) * zoom + screen_mid,
            ..base
        };

        let mut frame = cam.frame(&p.drawing)?;
        // The desk behind her, from the sharp screen when close and the
        // smaller one when far, so neither blurs nor shimmers.
        let near = ((big_per / zoom - 1.) / (big_per - 1.)).clamp(0., 1.);
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        let rows = (SIZE[1] as usize).div_ceil(threads);
        std::thread::scope(|scope| {
            for (band, chunk) in frame.chunks_mut(rows * W * 4).enumerate() {
                let (big, small) = (&big, &small);
                scope.spawn(move || {
                    for (i, out) in chunk.chunks_mut(4).enumerate() {
                        let o = Vec2::new((i % W) as f32, (band * rows + i / W) as f32) + 0.5;
                        let b = (o - screen_mid) / zoom + centre;
                        let mut back = sample(big, big_w, big_h, b * big_per - 0.5);
                        if near > 0. {
                            let far = sample(small, small_w, small_h, b - 0.5);
                            for k in 0..4 {
                                back[k] += (far[k] - back[k]) * near;
                            }
                        }
                        let clear = 1. - f32::from(out[3]) / 255.;
                        for k in 0..3 {
                            out[k] = (f32::from(out[k]) + back[k] * clear).round().min(255.) as u8;
                        }
                        out[3] = 255;
                    }
                });
            }
        });
        // The arrow, its tip on the hand, grown with the camera and
        // supersampled so its edge stays clean at any size.
        let tip = cam.view.screen(q);
        let reach = side as f32 * 0.5 * zoom;
        let per = 2. / zoom;
        for y in tip.y.floor() as i32..=(tip.y + reach).ceil() as i32 {
            for x in tip.x.floor() as i32..=(tip.x + reach).ceil() as i32 {
                if x < 0 || y < 0 || x >= SIZE[0] as i32 || y >= SIZE[1] as i32 {
                    continue;
                }
                let mut sum = [0.; 4];
                for j in 0..4 {
                    for i in 0..4 {
                        let o = Vec2::new(
                            x as f32 + (i as f32 + 0.5) / 4.,
                            y as f32 + (j as f32 + 0.5) / 4.,
                        );
                        let a = sample(&arrow, side, side, (o - tip) * per - 0.5);
                        for k in 0..4 {
                            sum[k] += a[k] / 16.;
                        }
                    }
                }
                let at = (y as usize * W + x as usize) * 4;
                for k in 0..3 {
                    let out = &mut frame[at + k];
                    *out = (sum[k] + f32::from(*out) * (1. - sum[3])).round().min(255.) as u8;
                }
            }
        }
        pipe.write_all(&frame)?;
    }
    drop(pipe);
    anyhow::ensure!(encoder.wait()?.success(), "encoder failed");
    add_voice(&silent, &root.join("desktop.mp4"), &sound)?;
    for act in [Chase, Hang, Land, Pat] {
        assert!(seen.contains(&act), "{act:?} is missing from {seen:?}");
    }
    Ok(())
}
