use crate::doodles::{CAPACITY, InstanceData, Sprite};
use crate::rig::{Fabric, HEIGHT, Hit, Rig};
use glam::{Vec2, Vec3};
use std::sync::atomic::{AtomicU64, Ordering};
use wgpu::{util::DeviceExt, *};
pub struct View {
    pub size: [u32; 2],
    pub scale: f32,
    pub origin: Vec2,
    pub paper: Color,
}
impl View {
    pub fn new(w: u32, h: u32, zoom: f32) -> Self {
        let (x, y) = (w as f32, h as f32);
        let scale = (y * 0.355 * zoom / HEIGHT).min(x / 2.75).min(y * 0.46);
        Self {
            size: [w, h],
            scale,
            origin: Vec2::new(x * 0.5, y * 0.955),
            paper: Color::WHITE,
        }
    }
    pub fn limits(&self) -> Vec2 {
        self.origin / self.scale
    }
    pub fn world(&self, p: Vec2) -> Vec2 {
        (p - self.origin) * Vec2::new(1., -1.) / self.scale
    }
    pub fn screen(&self, p: Vec2) -> Vec2 {
        self.origin + p * Vec2::new(1., -1.) * self.scale
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct TailTip {
    pub edge: Vec2,
    pub normal: Vec2,
}
// Between animation ticks, a rigid drag updates shift and rotation. Only
// deforming a selected tail also invalidates the cached geometry.
#[derive(Clone)]
pub struct Drawing {
    revision: u64,
    bounds: (Vec2, Vec2),
    pub shift: Vec2,
    // Rigid motion between animation drawings. The mesh, the pick ray, the
    // ink tile and the attached action lines must all use this same pivot.
    pub rotation: Vec2,
    pivot: Vec2,
    rotated_bounds: (Vec2, Vec2),
    pub comics: bool,
    pub sprites: Vec<Sprite>,
    // Contact and free ends in posed coordinates, before the live transform.
    pub pin: Option<Vec2>,
    pub tips: [TailTip; 2],
    pub points: Vec<Vec3>,
    pub face: [f32; 4],
    pub fringe: f32,
    pub blink: [f32; 2],
    pub speech: f32,
    pub phase: f32,
}
impl Drawing {
    pub fn new(r: &Rig) -> Self {
        Self {
            revision: 0,
            bounds: (Vec2::ZERO, Vec2::ZERO),
            shift: Vec2::ZERO,
            rotation: Vec2::X,
            pivot: Vec2::ZERO,
            rotated_bounds: (Vec2::ZERO, Vec2::ZERO),
            comics: true,
            sprites: Vec::with_capacity(CAPACITY),
            pin: None,
            tips: [TailTip::default(); 2],
            points: vec![Vec3::ZERO; r.skin.len()],
            face: [0.; 4],
            fringe: 0.,
            blink: [0.; 2],
            speech: 0.,
            phase: -1.,
        }
    }
    // A capture camera can switch between different pets on the same frame.
    fn next_revision() -> u64 {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        NEXT.fetch_add(1, Ordering::Relaxed)
    }
    pub fn finish_pose(&mut self, lo: Vec2, hi: Vec2) {
        self.revision = Self::next_revision();
        self.bounds = (lo, hi);
        self.rotated_bounds = self.bounds;
        self.shift = Vec2::ZERO;
        self.rotation = Vec2::X;
    }
    pub fn pose_bounds(&self) -> (Vec2, Vec2) {
        self.bounds
    }
    pub fn rotated_bounds(&self) -> (Vec2, Vec2) {
        self.rotated_bounds
    }
    pub fn bounds(&self) -> (Vec2, Vec2) {
        (
            self.rotated_bounds.0 + self.shift,
            self.rotated_bounds.1 + self.shift,
        )
    }
    // Move the whole print to another world origin without posing it again.
    pub fn relocate(&mut self, by: Vec2) {
        for v in &mut self.points {
            *v += by.extend(0.);
        }
        for bounds in [&mut self.bounds, &mut self.rotated_bounds] {
            bounds.0 += by;
            bounds.1 += by;
        }
        self.pivot += by;
        self.pin = self.pin.map(|p| p + by);
        for tip in &mut self.tips {
            tip.edge += by;
        }
        for sprite in &mut self.sprites {
            sprite.relocate(by);
        }
        self.revision = Self::next_revision();
    }
    pub fn turn(&mut self, angle: f32, pivot: Vec2) {
        self.pivot = pivot;
        self.rotation = Vec2::from_angle(angle);
        if angle.abs() < 1e-6 {
            self.rotated_bounds = self.bounds;
            return;
        }
        // The tight bounds are important at the floor. The corners of a
        // rotated bounding box would push a raised leg off the pointer.
        let mut lo = Vec2::splat(f32::MAX);
        let mut hi = -lo;
        for v in &self.points {
            let q = self.rotation.rotate(v.truncate() - pivot);
            lo = lo.min(q);
            hi = hi.max(q);
        }
        self.rotated_bounds = (lo + pivot, hi + pivot);
    }
    pub fn screen_point(&self, point: Vec2) -> Vec2 {
        self.pivot + self.rotation.rotate(point - self.pivot) + self.shift
    }
    fn local_point(&self, point: Vec2) -> Vec2 {
        self.pivot
            + Vec2::new(self.rotation.x, -self.rotation.y).rotate(point - self.shift - self.pivot)
    }
    pub fn pick(&self, rig: &Rig, point: Vec2) -> Option<Hit> {
        let mut hit = rig.pick(&self.points, self.local_point(point))?;
        hit.pos = point.extend(hit.pos.z);
        Some(hit)
    }
    pub fn pick_near(&self, rig: &Rig, point: Vec2, radius: f32) -> Option<Hit> {
        let mut hit = rig.pick_near(&self.points, self.local_point(point), radius)?;
        hit.pos = self.screen_point(hit.pos.truncate()).extend(hit.pos.z);
        Some(hit)
    }
}
pub async fn adapter(
    instance: &Instance,
    surface: Option<&Surface<'_>>,
) -> Result<Adapter, RequestAdapterError> {
    instance
        .request_adapter(&RequestAdapterOptions {
            compatible_surface: surface,
            power_preference: PowerPreference::LowPower,
            ..Default::default()
        })
        .await
}
struct Tile {
    paint: TextureView,
    parts: TextureView,
    depth: TextureView,
    seams: TextureView,
    seam_group: BindGroup,
    group: BindGroup,
    edge: u32,
}
impl Tile {
    fn new(d: &Device, layout: &BindGroupLayout, seam_layout: &BindGroupLayout, edge: u32) -> Self {
        let layer = |format, edge| {
            d.create_texture(&TextureDescriptor {
                label: Some("Supersampled cel"),
                size: Extent3d {
                    width: edge,
                    height: edge,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default())
        };
        let paint = layer(TextureFormat::Rgba8Unorm, edge);
        let parts = layer(TextureFormat::Rg16Float, edge);
        let depth = layer(TextureFormat::Depth32Float, edge);
        let seams = layer(TextureFormat::Rgba8Unorm, edge / 4);
        let seam_group = d.create_bind_group(&BindGroupDescriptor {
            label: Some("Stroke samples"),
            layout: seam_layout,
            entries: &[BindGroupEntry {
                binding: 0,
                resource: BindingResource::TextureView(&seams),
            }],
        });
        let group = d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(&paint),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(&parts),
                },
            ],
        });
        Self {
            paint,
            parts,
            depth,
            seams,
            seam_group,
            group,
            edge,
        }
    }
}
pub fn pass<'a>(
    encoder: &'a mut CommandEncoder,
    output: &TextureView,
    load: LoadOp<Color>,
) -> RenderPass<'a> {
    encoder.begin_render_pass(&RenderPassDescriptor {
        label: Some("Ink"),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: output,
            depth_slice: None,
            resolve_target: None,
            ops: Operations {
                load,
                store: StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}
pub struct Renderer {
    pub d: Device,
    pub q: Queue,
    uniforms: Buffer,
    group: BindGroup,
    tile: Tile,
    prepared_pose: Option<u64>,
    /// Draw at a lower resolution, where the processor does it all.
    pub frugal: bool,
    tile_layout: BindGroupLayout,
    seam_layout: BindGroupLayout,
    figure: RenderPipeline,
    trace: RenderPipeline,
    outline: RenderPipeline,
    overlay: RenderPipeline,
    doodles: RenderPipeline,
    stickers: Buffer,
    positions: Buffer,
    attributes: Buffer,
    indices: Buffer,
    count: u32,
}
impl Renderer {
    pub fn new(d: Device, q: Queue, rig: &Rig, format: TextureFormat) -> Self {
        let buf = |usage, contents: &[u8]| {
            d.create_buffer_init(&util::BufferInitDescriptor {
                label: None,
                usage,
                contents,
            })
        };
        let uniforms = buf(BufferUsages::UNIFORM | BufferUsages::COPY_DST, &[0; 96]);
        let positions = buf(
            BufferUsages::VERTEX | BufferUsages::COPY_DST,
            &vec![0; rig.skin.len() * 12],
        );
        let attributes = buf(BufferUsages::VERTEX, bytemuck::cast_slice(&rig.fabric));
        let visible = rig.visible_indices();
        let indices = buf(BufferUsages::INDEX, bytemuck::cast_slice(visible));
        // Share the ink function and frame uniform, including the optional
        // boiling phase, between the figure and the comic marks.
        let shader = d.create_shader_module(ShaderModuleDescriptor {
            label: Some("Migu ink"),
            source: ShaderSource::Wgsl(
                concat!(
                    include_str!("shaders/cel.wgsl"),
                    "\n",
                    include_str!("shaders/doodles.wgsl")
                )
                .into(),
            ),
        });
        let tex = |binding, filterable| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::FRAGMENT,
            count: None,
            ty: BindingType::Texture {
                sample_type: TextureSampleType::Float { filterable },
                view_dimension: TextureViewDimension::D2,
                multisampled: false,
            },
        };
        let layout = d.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::VERTEX_FRAGMENT,
                    count: None,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::FRAGMENT,
                    count: None,
                    ty: BindingType::Sampler(SamplerBindingType::Filtering),
                },
                tex(2, true),
                tex(3, true),
            ],
        });
        let sampler = d.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        let prints: Vec<_> = rig
            .images
            .iter()
            .map(|p| {
                let t = d.create_texture_with_data(
                    &q,
                    &TextureDescriptor {
                        label: Some("Cotton print"),
                        size: Extent3d {
                            width: p.size[0],
                            height: p.size[1],
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: TextureDimension::D2,
                        format: TextureFormat::Rgba8Unorm,
                        usage: TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    },
                    util::TextureDataOrder::LayerMajor,
                    &p.pixels,
                );
                t.create_view(&Default::default())
            })
            .collect();
        let mut entries = vec![
            BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            },
            BindGroupEntry {
                binding: 1,
                resource: BindingResource::Sampler(&sampler),
            },
        ];
        entries.extend(prints.iter().enumerate().map(|(n, t)| BindGroupEntry {
            binding: 2 + n as u32,
            resource: BindingResource::TextureView(t),
        }));
        let group = d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &entries,
        });
        let tile_layout = d.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: None,
            entries: &[tex(0, false), tex(1, false)],
        });
        let seam_layout = d.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("Contour samples"),
            entries: &[tex(0, false)],
        });
        let tile = Tile::new(&d, &tile_layout, &seam_layout, 1024);
        let pipeline = |shader: &ShaderModule,
                        name,
                        vs,
                        fs,
                        groups: &[&BindGroupLayout],
                        buffers: &[VertexBufferLayout],
                        formats: &[TextureFormat],
                        blend,
                        depth| {
            let pl = d.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some(name),
                bind_group_layouts: groups,
                push_constant_ranges: &[],
            });
            let targets: Vec<_> = formats
                .iter()
                .map(|&f| {
                    Some(ColorTargetState {
                        format: f,
                        blend,
                        write_mask: ColorWrites::ALL,
                    })
                })
                .collect();
            d.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(name),
                layout: Some(&pl),
                vertex: VertexState {
                    module: shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: PrimitiveState::default(),
                depth_stencil: depth,
                multisample: MultisampleState::default(),
                fragment: Some(FragmentState {
                    module: shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                multiview: None,
                cache: None,
            })
        };
        let figure = pipeline(
            &shader,
            "Fabric",
            "figure",
            "flats",
            &[&layout],
            &[
                VertexBufferLayout {
                    array_stride: 12,
                    step_mode: VertexStepMode::Vertex,
                    attributes: &vertex_attr_array![0=>Float32x3],
                },
                VertexBufferLayout {
                    array_stride: size_of::<Fabric>() as u64,
                    step_mode: VertexStepMode::Vertex,
                    attributes: &vertex_attr_array![1=>Float32x2,2=>Float32x3,3=>Uint32,4=>Uint32,5=>Float32x2,6=>Uint32x2],
                },
            ],
            &[TextureFormat::Rgba8Unorm, TextureFormat::Rg16Float],
            None,
            Some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: CompareFunction::Less,
                stencil: Default::default(),
                bias: Default::default(),
            }),
        );
        let trace = pipeline(
            &shader,
            "Trace boundaries",
            "quad",
            "trace",
            &[&layout, &tile_layout],
            &[],
            &[TextureFormat::Rgba8Unorm],
            None,
            None,
        );
        let film = |blend| {
            pipeline(
                &shader,
                "Line art",
                "quad",
                if format.is_srgb() {
                    "film_srgb"
                } else {
                    "film"
                },
                &[&layout, &tile_layout, &seam_layout],
                &[],
                &[format],
                blend,
                None,
            )
        };
        let outline = film(None);
        let overlay = film(Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING));
        let doodles = pipeline(
            &shader,
            "Comic accents",
            "sticker",
            if format.is_srgb() {
                "doodle_srgb"
            } else {
                "doodle"
            },
            &[&layout],
            &[VertexBufferLayout {
                array_stride: size_of::<InstanceData>() as u64,
                step_mode: VertexStepMode::Instance,
                attributes: &vertex_attr_array![0=>Float32x4,1=>Float32x4,2=>Float32x2],
            }],
            &[format],
            Some(BlendState::ALPHA_BLENDING),
            None,
        );
        let stickers = buf(
            BufferUsages::VERTEX | BufferUsages::COPY_DST,
            &[0; CAPACITY * size_of::<InstanceData>()],
        );
        Self {
            d,
            q,
            stickers,
            doodles,
            uniforms,
            group,
            tile,
            prepared_pose: None,
            frugal: false,
            tile_layout,
            seam_layout,
            figure,
            trace,
            outline,
            overlay,
            positions,
            attributes,
            indices,
            count: visible.len() as u32,
        }
    }
    pub fn paint(
        &mut self,
        encoder: &mut CommandEncoder,
        output: &TextureView,
        view: &View,
        drawing: &Drawing,
    ) {
        self.print(encoder, output, view, drawing, Some(view.paper));
    }
    /// Keep what is already on the target and lay her on top of it.
    pub fn paint_over(
        &mut self,
        encoder: &mut CommandEncoder,
        output: &TextureView,
        view: &View,
        drawing: &Drawing,
    ) {
        self.print(encoder, output, view, drawing, None);
    }
    fn print(
        &mut self,
        encoder: &mut CommandEncoder,
        output: &TextureView,
        view: &View,
        drawing: &Drawing,
        backing: Option<Color>,
    ) {
        let paper = backing.unwrap_or(Color::TRANSPARENT);
        let (lo, hi) = drawing.pose_bounds();
        let center = (lo + hi) * 0.5;
        let pixel = view.screen(drawing.screen_point(center));
        let span = (hi - lo).max_element().max(1.6) + 0.15;
        let edge = if self.frugal {
            if view.scale < 150. { 512 } else { 768 }
        } else if view.scale < 207. {
            1024
        } else if view.scale < 400. {
            1536
        } else {
            2048
        };
        if self.tile.edge != edge {
            self.prepared_pose = None;
            self.tile = Tile::new(&self.d, &self.tile_layout, &self.seam_layout, edge);
        }
        let line = 0.0108_f32.max(0.75 / view.scale);
        let data = [
            [center.x, center.y, pixel.x, pixel.y],
            [view.scale, span, line, drawing.phase],
            drawing.face,
            [
                drawing.fringe,
                crate::rig::FOLD,
                drawing.speech,
                edge as f32,
            ],
            [
                drawing.rotation.x,
                drawing.rotation.y,
                drawing.blink[0],
                drawing.blink[1],
            ],
            [
                paper.r as f32,
                paper.g as f32,
                paper.b as f32,
                paper.a as f32,
            ],
        ];
        self.q
            .write_buffer(&self.uniforms, 0, bytemuck::cast_slice(&data));
        let color = |view, clear| {
            Some(RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(clear),
                    store: StoreOp::Store,
                },
            })
        };
        // A translation only needs the final composition pass. Reuse the
        // object-space paint and contours, including on high refresh displays.
        if self.prepared_pose != Some(drawing.revision) {
            self.prepared_pose = Some(drawing.revision);
            self.q
                .write_buffer(&self.positions, 0, bytemuck::cast_slice(&drawing.points));
            {
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some("Flat fabric"),
                    color_attachments: &[
                        color(&self.tile.paint, Color::TRANSPARENT),
                        color(&self.tile.parts, Color::TRANSPARENT),
                    ],
                    depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                        view: &self.tile.depth,
                        depth_ops: Some(Operations {
                            load: LoadOp::Clear(1.),
                            store: StoreOp::Discard,
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });
                pass.set_pipeline(&self.figure);
                pass.set_bind_group(0, &self.group, &[]);
                pass.set_vertex_buffer(0, self.positions.slice(..));
                pass.set_vertex_buffer(1, self.attributes.slice(..));
                pass.set_index_buffer(self.indices.slice(..), IndexFormat::Uint32);
                pass.draw_indexed(0..self.count, 0, 0..1);
            }
            {
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some("Trace contours"),
                    color_attachments: &[color(&self.tile.seams, Color::TRANSPARENT)],
                    ..Default::default()
                });
                pass.set_pipeline(&self.trace);
                pass.set_bind_group(0, &self.group, &[]);
                pass.set_bind_group(1, &self.tile.group, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        let load = backing.map_or(LoadOp::Load, LoadOp::Clear);
        let mut pass = pass(encoder, output, load);
        // Bound ink sampling to the figure so cost stays low even on a Retina desktop.
        let (lo, hi) = drawing.bounds();
        let a = view.screen(Vec2::new(lo.x, hi.y)) - Vec2::splat(0.04 * view.scale + 2.);
        let b = view.screen(Vec2::new(hi.x, lo.y)) + Vec2::splat(0.04 * view.scale + 2.);
        let [w, h] = view.size;
        let (x, y) = (a.x as u32, a.y as u32);
        let (x1, y1) = ((b.x as u32).min(w), (b.y as u32).min(h));
        if x1 > x && y1 > y {
            pass.set_scissor_rect(x, y, x1 - x, y1 - y);
            pass.set_pipeline(if backing.is_some() {
                &self.outline
            } else {
                &self.overlay
            });
            pass.set_bind_group(0, &self.group, &[]);
            pass.set_bind_group(1, &self.tile.group, &[]);
            pass.set_bind_group(2, &self.tile.seam_group, &[]);
            pass.draw(0..3, 0..1);
        }
        if drawing.comics && !drawing.sprites.is_empty() {
            let mut decals = [InstanceData::default(); CAPACITY];
            let n = drawing.sprites.len();
            for (target, sprite) in decals.iter_mut().zip(&drawing.sprites) {
                *target = sprite.instance(view, drawing);
            }
            self.q
                .write_buffer(&self.stickers, 0, bytemuck::cast_slice(&decals[..n]));
            pass.set_scissor_rect(0, 0, w, h);
            pass.set_pipeline(&self.doodles);
            pass.set_bind_group(0, &self.group, &[]);
            pass.set_vertex_buffer(0, self.stickers.slice(..));
            pass.draw(0..6, 0..n as u32);
        }
    }
}
