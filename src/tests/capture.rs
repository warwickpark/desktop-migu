//! Headless frame capture uses the application's actual wgpu render pipelines.
use crate::{
    render::{Drawing, Renderer, View, adapter},
    rig::Rig,
};
use anyhow::Result;
use std::{path::Path, sync::mpsc};
use wgpu::*;

pub struct Camera {
    pub renderer: Renderer,
    pub view: View,
    target: Texture,
    buffer: Buffer,
    pitch: u32,
}
impl Camera {
    pub fn new(r: &Rig, w: u32, h: u32, zoom: f32) -> Result<Self> {
        let adapter = pollster::block_on(adapter(&Instance::default(), None))?;
        let (d, q) = pollster::block_on(adapter.request_device(&DeviceDescriptor::default()))?;
        let format = TextureFormat::Rgba8Unorm;
        let target = d.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            mip_level_count: 1,
            sample_count: 1,
            view_formats: &[],
        });
        let pitch = (w * 4).next_multiple_of(256);
        let buffer = d.create_buffer(&BufferDescriptor {
            label: None,
            size: (pitch * h) as u64,
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Ok(Self {
            renderer: Renderer::new(d, q, r, format),
            target,
            buffer,
            pitch,
            view: View::new(w, h, zoom),
        })
    }
    pub fn frame(&mut self, drawing: &Drawing) -> Result<Vec<u8>> {
        self.record(|r, enc, target, view| r.paint(enc, target, view, drawing))
    }
    pub fn record(
        &mut self,
        paint: impl FnOnce(&mut Renderer, &mut CommandEncoder, &TextureView, &View),
    ) -> Result<Vec<u8>> {
        let r = &mut self.renderer;
        let mut enc = r.d.create_command_encoder(&Default::default());
        let target = self.target.create_view(&Default::default());
        paint(r, &mut enc, &target, &self.view);
        enc.copy_texture_to_buffer(
            self.target.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &self.buffer,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.pitch),
                    rows_per_image: None,
                },
            },
            self.target.size(),
        );
        r.q.submit([enc.finish()]);
        let (tx, rx) = mpsc::channel();
        let slice = self.buffer.slice(..);
        slice.map_async(MapMode::Read, move |v| {
            let _ = tx.send(v);
        });
        r.d.poll(PollType::wait_indefinitely())?;
        rx.recv()??;
        let bytes = slice
            .get_mapped_range()
            .chunks_exact(self.pitch as usize)
            .flat_map(|row| row[..(4 * self.view.size[0]) as usize].iter().copied())
            .collect();
        self.buffer.unmap();
        Ok(bytes)
    }
}
pub fn save(path: impl AsRef<Path>, w: u32, h: u32, data: &[u8]) -> Result<()> {
    let mut encoder =
        png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path)?), w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(data)?;
    Ok(())
}

/// Draw the pointer for a recorded input replay. Native windows leave it to the OS.
pub fn pointer(frame: &mut [u8], view: &View, cursor: glam::Vec2, pressed: bool) {
    use glam::Vec2;
    let origin = view.screen(cursor);
    let shape = [
        (0., 0.),
        (0., 24.),
        (6., 18.),
        (10., 27.),
        (15., 25.),
        (11., 16.),
        (19., 16.),
        (0., 0.),
    ]
    .map(|(x, y)| Vec2::new(x, y));
    for y in -4..31 {
        for x in -4..24 {
            let q = Vec2::new(x as f32, y as f32);
            let dst = (origin + q).round().as_ivec2();
            if dst.x < 0
                || dst.y < 0
                || dst.x >= view.size[0] as i32
                || dst.y >= view.size[1] as i32
            {
                continue;
            }
            let mut inside = false;
            let mut distance = 100_f32;
            for edge in shape.windows(2) {
                let [a, b] = [edge[0], edge[1]];
                let d = b - a;
                let u = ((q - a).dot(d) / d.length_squared()).clamp(0., 1.);
                distance = distance.min(q.distance(a + d * u));
                if (a.y > q.y) != (b.y > q.y) && q.x < a.x + (q.y - a.y) * d.x / d.y {
                    inside = !inside;
                }
            }
            let i = (dst.y as usize * view.size[0] as usize + dst.x as usize) * 4;
            let fill = if pressed {
                [222., 82., 121.]
            } else {
                [45., 38., 44.]
            };
            let sd = if inside { -distance } else { distance };
            for k in 0..3 {
                let alpha = (0.5 - sd).clamp(0., 1.);
                let c = 255. + (fill[k] - 255.) * alpha;
                frame[i + k] = (c + (frame[i + k] as f32 - c) * (sd - 1.).clamp(0., 1.)) as u8;
            }
        }
    }
}
