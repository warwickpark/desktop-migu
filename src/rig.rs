//! Runtime reader for the supplied Miku Plush asset. Positions are in GLB metres,
//! +Y up, +Z out of the screen. Every part shares the same skin.
use anyhow::{Context, Result, ensure};
use glam::{Mat4, Quat, Vec2, Vec3};
use gltf::animation::util::ReadOutputs;
use std::{collections::HashMap, ops::Range};

const MODEL: &[u8] = include_bytes!("../assets/models/miku-plush.glb");
const SANTA: &[u8] = include_bytes!("../assets/models/santa.glb");
const HAT: usize = 9;
// Reference dimensions for interactions and framing. The GLB supplies the pose scales.
pub const HEAD_SCALE: f32 = 1.14;
pub const BODY_SCALE: f32 = 0.82;
pub const HEIGHT: f32 = 0.756 * BODY_SCALE + 0.84 * HEAD_SCALE;
pub const FACE: usize = 0;
pub const CAP: usize = 1;
pub const BANG: usize = 2;
// In bind space, the line joining the two corners of the centre fringe.
pub const FOLD: f32 = 1.289;
pub const LOCKS: [usize; 2] = [3, 4];
pub const TAILS: [usize; 2] = [5, 6];
pub const VEST: usize = 11;
pub const TIE: usize = 12;
pub const SKIRT: usize = 13;
pub const LEGS: [usize; 2] = [14, 15];
pub const BOOTS: [usize; 2] = [16, 17];
pub const SKIN: usize = 18;
pub const SLEEVES: [usize; 2] = [19, 20];
pub const WAIST_RIBBON: usize = 21;

pub fn bounds(points: &[Vec3]) -> (Vec2, Vec2) {
    points.iter().fold(
        (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)),
        |(lo, hi), p| (lo.min(p.truncate()), hi.max(p.truncate())),
    )
}

#[derive(Clone, Copy)]
pub struct Local {
    pub p: Vec3,
    pub r: Quat,
    pub s: Vec3,
}
impl Local {
    pub fn matrix(self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.s, self.r, self.p)
    }
    pub fn mix(&mut self, other: Self, t: f32) {
        self.p = self.p.lerp(other.p, t);
        self.r = self.r.slerp(other.r, t).normalize();
        self.s = self.s.lerp(other.s, t);
    }
}
#[derive(Clone)]
pub struct Pose {
    pub nodes: Vec<Local>,
    // Blinks, mouth, forelock pair and the shared seated outfit drape.
    pub keys: [f32; 6],
}
impl Pose {
    pub fn blend(&mut self, to: &Pose, t: f32) {
        for (a, b) in self.nodes.iter_mut().zip(&to.nodes) {
            a.mix(*b, t);
        }
        for (a, b) in self.keys.iter_mut().zip(to.keys) {
            *a += (b - *a) * t;
        }
    }
    pub fn brush(&mut self, signed: f32) {
        self.keys[3] = signed.clamp(0., 1.);
        self.keys[4] = (-signed).clamp(0., 1.);
    }
}
enum TrackData {
    Pos(Vec<Vec3>),
    Rot(Vec<Quat>),
    Scale(Vec<Vec3>),
    Morph(usize, usize, Vec<f32>),
}
struct Track {
    node: usize,
    step: bool,
    times: Vec<f32>,
    data: TrackData,
}
struct Clip {
    tracks: Vec<Track>,
    duration: f32,
}
pub struct Weight {
    pub bind: Vec3,
    pub joints: [u16; 4],
    pub w: [f32; 4],
    pub stocking_height: f32,
}
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Fabric {
    pub uv: [f32; 2],
    pub contour: [f32; 3],
    pub part: u32,
    pub mat: u32,
    pub print_uv: [f32; 2],
    // Blender material properties: separate outline and printed reverse.
    pub print_style: [u32; 2],
}
pub struct Part {
    pub vertices: Range<usize>,
    pub indices: Range<usize>,
    deltas: Vec<(usize, Vec<Vec3>)>,
    bend: Vec<Vec3>,
}
pub struct Picture {
    pub size: [u32; 2],
    pub pixels: Vec<u8>,
}
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub part: usize,
    pub pos: Vec3,
    pub tri: usize,
    pub bary: Vec3,
}
impl Hit {
    pub fn on_fringe(self, r: &Rig) -> bool {
        if self.part != BANG {
            return false;
        }
        // Only the tapered last third of the hanging tuft is a handle.
        // Bind space keeps this footprint on the same cloth as she turns.
        self.bind_position(r).y < 1.135
    }
    pub fn bind_position(self, r: &Rig) -> Vec3 {
        (0..3)
            .map(|j| r.skin[r.indices[self.tri + j] as usize].bind * self.bary[j])
            .sum()
    }
    pub fn position(self, rig: &Rig, p: &[Vec3]) -> Vec3 {
        let [a, b, c] = rig.triangle(p, self.tri);
        a * self.bary.x + b * self.bary.y + c * self.bary.z
    }
}

struct Leg {
    joints: [usize; 3],
    bind_lengths: [f32; 2],
}

pub struct Rig {
    pub santa: bool,
    bell_pin: Option<Vec3>,
    legs: [Leg; 2],
    pub rest: Pose,
    pub order: Vec<usize>,
    pub parent: Vec<Option<usize>>,
    pub ids: HashMap<String, usize>,
    joints: Vec<(usize, Mat4)>,
    clips: HashMap<String, Clip>,
    pub skin: Vec<Weight>,
    pub fabric: Vec<Fabric>,
    pub indices: Vec<u32>,
    pub parts: Vec<Part>,
    pub images: [Picture; 2],
    pub springs: serde_json::Value,
    pub cushions: Vec<(usize, usize, f32)>,
}
fn key_range(part: usize) -> (usize, usize) {
    match part {
        FACE => (0, 3),
        BANG => (3, 2),
        VEST | SKIRT | WAIST_RIBBON => (5, 1),
        p if LEGS.contains(&p) || BOOTS.contains(&p) => (5, 1),
        _ => (0, 0),
    }
}

fn decode(data: &[u8]) -> Result<Picture> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(data));
    decoder.set_transformations(png::Transformations::ALPHA | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info()?;
    let mut pixels = vec![0; reader.output_buffer_size().context("PNG too large")?];
    let info = reader.next_frame(&mut pixels)?;
    ensure!(
        info.color_type == png::ColorType::Rgba,
        "Unexpected print format"
    );
    Ok(Picture {
        size: [info.width, info.height],
        pixels,
    })
}
impl Rig {
    pub fn load() -> Result<Self> {
        Self::read_model(None)
    }
    pub fn for_christmas(santa: bool) -> Result<Self> {
        if !santa {
            return Self::load();
        }
        let outfit = gltf::Gltf::from_slice(SANTA)?;
        Self::read_model(Some(&outfit))
    }
    fn read_model(outfit: Option<&gltf::Gltf>) -> Result<Self> {
        let doc = gltf::Gltf::from_slice(MODEL)?;
        let bin = doc.blob.as_deref().context("No binary section")?;
        let read = |_: gltf::Buffer<'_>| Some(bin);
        let mut ids = HashMap::new();
        let mut parent = vec![None; doc.nodes().len()];
        let mut nodes = Vec::new();
        let mut cushions = vec![];
        let mut mesh_ids = HashMap::new();
        for n in doc.nodes() {
            ids.insert(n.name().context("Node without name")?.to_owned(), n.index());
            for c in n.children() {
                parent[c.index()] = Some(n.index());
            }
            if let Some(mesh) = n.mesh() {
                mesh_ids.insert(n.index(), mesh.index());
            }
            let (p, r, s) = n.transform().decomposed();
            nodes.push(Local {
                p: p.into(),
                r: Quat::from_array(r).normalize(),
                s: s.into(),
            });
            if let Some(c) = n.extension_value("VRMC_node_constraint") {
                let rot = &c["constraint"]["rotation"];
                cushions.push((
                    n.index(),
                    rot["source"].as_u64().context("Missing elbow source")? as usize,
                    rot["weight"].as_f64().unwrap_or(1.) as f32,
                ));
            }
        }
        let rest = Pose {
            nodes,
            keys: [0.; 6],
        };
        let mut order: Vec<_> = (0..parent.len()).collect();
        order.sort_by_key(|&i| std::iter::successors(parent[i], |&k| parent[k]).count());
        let arm = doc.skins().next().context("No skeleton")?;
        let joints: Vec<_> = arm
            .joints()
            .zip(
                arm.reader(read)
                    .read_inverse_bind_matrices()
                    .context("No bind pose")?,
            )
            .map(|(n, m)| (n.index(), Mat4::from_cols_array_2d(&m)))
            .collect();
        ensure!(
            joints.len() == 65
                && mesh_ids.len() == WAIST_RIBBON + 1
                && doc.nodes().any(|node| {
                    node.name()
                        .is_some_and(|name| name.starts_with("B09  Waist ribbon"))
                        && node.mesh().is_some_and(|mesh| mesh.index() == WAIST_RIBBON)
                }),
            "Expected the Miku Plush rig with a separate waist ribbon"
        );
        // Blender tags replacement meshes with their original panel. The
        // wardrobe shares the plush rig and clips, independent of export order.
        let mut panels = HashMap::new();
        let mut bell_pin = None;
        if let Some(suit) = outfit {
            let bytes = suit.blob.as_deref().context("Missing wardrobe data")?;
            for mesh in suit.meshes() {
                let props: serde_json::Value = serde_json::from_str(
                    mesh.extras()
                        .as_ref()
                        .context("Missing wardrobe properties")?
                        .get(),
                )?;
                let part: usize = serde_json::from_value(props["panel"].clone())?;
                ensure!(part < mesh_ids.len(), "Unknown wardrobe panel {part}");
                if part == TIE {
                    let pin: [f32; 3] = serde_json::from_value(props["swingPivot"].clone())?;
                    bell_pin = Some(Vec3::from(pin));
                }
                ensure!(
                    panels.insert(part, (mesh, bytes)).is_none(),
                    "Duplicate wardrobe panel {part}"
                );
            }
            ensure!(
                bell_pin.is_some() && panels.contains_key(&VEST),
                "Incomplete Santa outfit"
            );
        }
        let panel = |part: usize| -> Result<_> {
            if let Some(replacement) = panels.get(&part) {
                return Ok(replacement.clone());
            }
            Ok((doc.meshes().nth(part).context("Missing panel")?, bin))
        };
        let print = |part: usize| -> Result<Picture> {
            let (mesh, bin) = panel(part)?;
            let material = mesh.primitives().next().context("Empty mesh")?.material();
            let tex = material
                .pbr_metallic_roughness()
                .base_color_texture()
                .context("Missing print")?;
            let image = tex.texture().source();
            let gltf::image::Source::View { view, .. } = image.source() else {
                anyhow::bail!("External texture")
            };
            decode(&bin[view.offset()..view.offset() + view.length()])
        };
        let images = [print(FACE)?, print(VEST)?];
        let (mut fabric, mut skin, mut indices, mut parts) = (vec![], vec![], vec![], vec![]);
        for part in 0..doc.meshes().len() {
            let (m, bin) = panel(part)?;
            let read = |_: gltf::Buffer<'_>| Some(bin);
            let v0 = skin.len();
            let i0 = indices.len();
            let (key, count) = key_range(part);
            let count = if part == BANG {
                let meta: serde_json::Value = serde_json::from_str(
                    m.extras().as_ref().context("Missing brush metadata")?.get(),
                )?;
                let n = meta["brushShapes"]
                    .as_u64()
                    .context("Missing brush shapes")? as usize;
                ensure!(
                    n >= 3 && n <= m.weights().unwrap_or_default().len(),
                    "Missing brush in-betweens"
                );
                n
            } else {
                count
            };
            let mut deltas: Vec<_> = (0..count).map(|j| (key + j, Vec::new())).collect();
            let mut bend = Vec::new();
            for prim in m.primitives() {
                let r = prim.reader(read);
                let mat = prim.material();
                let mut slot = mat.index().context("Missing fabric material")? as u32;
                let mut print_style = [0; 2];
                if let Some(extras) = mat.extras() {
                    let props: serde_json::Value = serde_json::from_str(extras.get())?;
                    // A wardrobe export can reorder the shared fabric slots.
                    if let Some(id) = props.get("fabricSlot") {
                        slot = serde_json::from_value(id.clone())?;
                    }
                    print_style = ["separateOutline", "printedBack"]
                        .map(|key| u32::from(props[key].as_bool().unwrap_or(false)));
                }
                let base = mat.pbr_metallic_roughness();
                let uv_index = base
                    .base_color_texture()
                    .context("Untextured panel")?
                    .tex_coord();
                let offset = skin.len() as u32;
                let pos = r.read_positions().context("Missing position")?;
                let bones = r.read_joints(0).context("Missing joints")?.into_u16();
                let weights = r.read_weights(0).context("Missing weights")?.into_f32();
                let uv = r
                    .read_tex_coords(0)
                    .context("Missing pattern UV")?
                    .into_f32();
                let print_uv = r
                    .read_tex_coords(uv_index)
                    .context("Missing print UV")?
                    .into_f32();
                // Contours and knee weights follow the fabric through every pose.
                let mut ink = prim
                    .get(&gltf::Semantic::Extras("INK".into()))
                    .and_then(|a| gltf::accessor::Iter::<[f32; 3]>::new(a, read));
                ensure!(
                    !matches!(part, CAP | BANG) || ink.is_some(),
                    "Missing hair ink coordinates"
                );
                let mut knee = prim
                    .get(&gltf::Semantic::Extras("KNEE".into()))
                    .and_then(|a| gltf::accessor::Iter::<f32>::new(a, read));
                ensure!(
                    !LEGS.contains(&part) || knee.is_some(),
                    "Missing knee weights"
                );
                if LEGS.contains(&part) {
                    let attr = prim
                        .get(&gltf::Semantic::Extras("BEND".into()))
                        .context("Missing knee corrective")?;
                    bend.extend(
                        gltf::accessor::Iter::<[f32; 3]>::new(attr, read)
                            .context("Invalid knee corrective")?
                            .map(Vec3::from),
                    );
                }
                for (((p, j), w), (uv, print_uv)) in
                    pos.zip(bones).zip(weights).zip(uv.zip(print_uv))
                {
                    let contour = if part == SKIN {
                        [p[0].abs(), p[1], p[0]]
                    } else {
                        ink.as_mut().and_then(Iterator::next).unwrap_or_default()
                    };
                    fabric.push(Fabric {
                        uv,
                        contour,
                        part: part as u32,
                        mat: slot,
                        print_uv,
                        print_style,
                    });
                    skin.push(Weight {
                        bind: p.into(),
                        stocking_height: knee.as_mut().and_then(Iterator::next).unwrap_or_default(),
                        joints: j,
                        w,
                    });
                }
                indices.extend(
                    r.read_indices()
                        .context("Missing indices")?
                        .into_u32()
                        .map(|i| i + offset),
                );
                for ((_, delta), (positions, _, _)) in deltas.iter_mut().zip(r.read_morph_targets())
                {
                    delta.extend(positions.context("Missing corrective")?.map(Vec3::from));
                }
            }
            ensure!(
                deltas.iter().all(|x| x.1.len() == skin.len() - v0),
                "Invalid morph"
            );
            parts.push(Part {
                vertices: v0..skin.len(),
                indices: i0..indices.len(),
                deltas,
                bend,
            });
        }
        let mut clips = HashMap::new();
        for a in doc.animations() {
            // The desktop preview includes baked spring motion for standalone viewers.
            if a.name() == Some("Desktop Migu") {
                continue;
            }
            let mut duration = 0_f32;
            let mut tracks = vec![];
            for c in a.channels() {
                let node = c.target().node().index();
                let r = c.reader(read);
                let times: Vec<_> = r.read_inputs().unwrap().collect();
                duration = duration.max(*times.last().unwrap());
                let data = match r.read_outputs().unwrap() {
                    ReadOutputs::Translations(ts) => TrackData::Pos(ts.map(Vec3::from).collect()),
                    ReadOutputs::Rotations(qs) => TrackData::Rot(
                        qs.into_f32()
                            .map(|q| Quat::from_array(q).normalize())
                            .collect(),
                    ),
                    ReadOutputs::Scales(ss) => TrackData::Scale(ss.map(Vec3::from).collect()),
                    ReadOutputs::MorphTargetWeights(ws) => {
                        // All seated correctives share the skirt's animation curve.
                        let part = mesh_ids[&node];
                        if !matches!(part, FACE | BANG | SKIRT) {
                            continue;
                        }
                        let (start, n) = key_range(part);
                        // The GLB includes in-betweens and standalone preview keys.
                        // Only import the controls that drive the interactive poses.
                        let all: Vec<_> = ws.into_f32().collect();
                        let stride = all.len() / times.len();
                        ensure!(
                            stride >= n && stride * times.len() == all.len(),
                            "Invalid morph weights"
                        );
                        let controls = all
                            .chunks_exact(stride)
                            .flat_map(|row| row[..n].iter().copied())
                            .collect();
                        TrackData::Morph(start, n, controls)
                    }
                };
                tracks.push(Track {
                    node,
                    times,
                    step: c.sampler().interpolation() == gltf::animation::Interpolation::Step,
                    data,
                });
            }
            clips.insert(a.name().unwrap().to_owned(), Clip { duration, tracks });
        }
        for name in [
            "Sit", "StandUp", "Idle", "Walk", "Run", "Jump", "Wave", "Brush.L", "Brush.R",
            "SitDown",
        ] {
            ensure!(clips.contains_key(name), "Missing {name}");
        }
        let springs = doc
            .extension_value("VRMC_springBone")
            .context("No spring data")?
            .clone();
        let legs = [
            ["Thigh.L", "Shin.L", "Foot.L"],
            ["Thigh.R", "Shin.R", "Foot.R"],
        ]
        .map(|names| {
            let indices = names.map(|name| {
                joints
                    .iter()
                    .position(|&(i, _)| i == ids[name])
                    .expect("Missing leg joint")
            });
            let [hip, knee, foot] = indices.map(|i| joints[i].1.inverse().w_axis);
            Leg {
                joints: indices,
                bind_lengths: [hip.distance(knee), knee.distance(foot)],
            }
        });
        Ok(Self {
            santa: outfit.is_some(),
            bell_pin,
            legs,
            rest,
            parent,
            order,
            ids,
            joints,
            clips,
            skin,
            fabric,
            indices,
            parts,
            images,
            springs,
            cushions,
        })
    }
    pub fn id(&self, name: &str) -> usize {
        self.ids[name]
    }
    pub fn duration(&self, name: &str) -> f32 {
        self.clips[name].duration
    }
    pub fn sample(&self, name: &str, time: f32) -> Pose {
        let mut out = self.rest.clone();
        for t in &self.clips[name].tracks {
            let a = t.times.partition_point(|&v| v <= time).saturating_sub(1);
            let b = (a + 1).min(t.times.len() - 1);
            let u = if t.step || a == b {
                0.
            } else {
                ((time - t.times[a]) / (t.times[b] - t.times[a])).clamp(0., 1.)
            };
            let v = &mut out.nodes[t.node];
            match &t.data {
                TrackData::Pos(k) => v.p = k[a].lerp(k[b], u),
                TrackData::Rot(k) => v.r = k[a].slerp(k[b], u).normalize(),
                TrackData::Scale(k) => v.s = k[a].lerp(k[b], u),
                TrackData::Morph(start, n, k) => {
                    for i in 0..*n {
                        out.keys[start + i] = k[a * n + i] * (1. - u) + k[b * n + i] * u;
                    }
                }
            }
        }
        out
    }
    pub fn looping(&self, name: &str, time: f32) -> Pose {
        self.sample(name, time.rem_euclid(self.duration(name)))
    }
    pub fn globals(&self, p: &Pose) -> Vec<Mat4> {
        let mut out = vec![Mat4::IDENTITY; p.nodes.len()];
        for &i in &self.order {
            let m = p.nodes[i].matrix();
            out[i] = self.parent[i].map_or(m, |j| out[j] * m);
        }
        out
    }
    pub fn turn(&self, pose: &mut Pose, idx: usize, rot: Quat) {
        // Rotate around axes in rig space, independent of local joint roll.
        let mut basis = Quat::IDENTITY;
        let mut next = self.parent[idx];
        while let Some(i) = next {
            basis = pose.nodes[i].r * basis;
            next = self.parent[i];
        }
        pose.nodes[idx].r = (basis.inverse() * rot * basis * pose.nodes[idx].r).normalize();
    }
    pub fn elbows(&self, p: &mut Pose) {
        for &(dst, src, weight) in &self.cushions {
            let delta = self.rest.nodes[src].r.inverse() * p.nodes[src].r;
            p.nodes[dst].r = self.rest.nodes[dst].r * Quat::IDENTITY.slerp(delta, weight);
        }
    }
    pub fn swing_bell(&self, g: &[Mat4], points: &mut [Vec3], angle: f32) {
        // The top ring of the Santa panel is sewn to the chest. Swing both
        // the shell and its clapper around that pin, in the plane of the cape.
        let Some(anchor) = self.bell_pin else { return };
        let bell = self.parts[TIE].vertices.clone();
        let (node, inv) = self.joints[self.skin[bell.start].joints[0] as usize];
        let chest = g[node] * inv;
        let pin = chest.transform_point3(anchor);
        let swing = Quat::from_axis_angle(chest.z_axis.truncate().normalize(), angle);
        for p in &mut points[bell] {
            *p = pin + swing * (*p - pin);
        }
    }
    pub fn deform(&self, p: &Pose, g: &[Mat4], out: &mut [Vec3]) {
        let pal: Vec<_> = self.joints.iter().map(|&(i, m)| g[i] * m).collect();

        let mut active = Vec::with_capacity(4);
        for (id, part) in self.parts.iter().enumerate() {
            active.clear();
            if id == BANG {
                // Blender stores left/right endpoints and uniformly spaced
                // arc correctives. Interpolate just the two surrounding shapes.
                let step = (p.keys[3] + p.keys[4]).clamp(0., 1.) * (part.deltas.len() - 1) as f32;
                for (i, (key, delta)) in part.deltas.iter().enumerate() {
                    let w = if i < 2 {
                        p.keys[*key]
                    } else {
                        1. - (step - (i - 1) as f32).abs()
                    };
                    if w > 0. {
                        active.push((w, delta));
                    }
                }
            } else {
                active.extend(part.deltas.iter().map(|(key, delta)| (p.keys[*key], delta)));
            }
            for i in part.vertices.clone() {
                let v = &self.skin[i];
                let mut pt = v.bind;
                for &(weight, delta) in &active {
                    pt += delta[i - part.vertices.start] * weight;
                }
                let mut sum = Vec3::ZERO;
                for j in 0..4 {
                    let w = v.w[j];
                    if w > 0. {
                        sum += pal[v.joints[j] as usize].transform_point3(pt) * w;
                    }
                }
                out[i] = sum;
            }
        }
        // Correct the blend between the two rotating bones in each stocking.
        // The seated drape already includes its own knee shape.
        for (side, id) in LEGS.into_iter().enumerate() {
            let [thigh, shin, _] = self.legs[side].joints.map(|i| pal[i]);
            let part = &self.parts[id];
            for (i, &delta) in part.vertices.clone().zip(&part.bend) {
                out[i] += (thigh.transform_vector3(delta) - shin.transform_vector3(delta))
                    * (1. - p.keys[5]);
            }
        }
    }
    fn leg(&self, side: usize) -> [usize; 3] {
        self.legs[side].joints.map(|i| self.joints[i].0)
    }
    /// Match collision lengths to the animated links without moving any joints.
    pub fn fit_capsules(&self, g: &mut [Mat4]) {
        for side in 0..2 {
            let [hip, knee, ankle] = self.leg(side);
            for ((from, to), rest) in [(hip, knee), (knee, ankle)]
                .into_iter()
                .zip(self.legs[side].bind_lengths)
            {
                let length = (g[from].w_axis - g[to].w_axis).length();
                g[from].y_axis = g[from].y_axis.normalize() * (length / rest);
            }
        }
    }
    /// Ease the stocking over a moving knee. Link lengths and boot positions
    /// are authored in the model and its animation tracks.
    pub fn bend_knees(&self, g: &[Mat4], pts: &mut [Vec3]) {
        for (side, part) in LEGS.into_iter().enumerate() {
            let [hip, knee, ankle] = self.leg(side).map(|i| g[i].w_axis.truncate());
            let span = ankle - hip;
            let knee_t = (knee - hip).dot(span) / span.length_squared().max(1e-8);
            let bend = knee - hip.lerp(ankle, knee_t);
            for i in self.parts[part].vertices.clone() {
                let t = ((0.47 - self.skin[i].stocking_height) / 0.324).clamp(0., 1.);
                let around = (1. - ((t - knee_t) / 0.48).powi(2)).max(0.);
                pts[i] -= bend * (0.27 * around * around);
            }
        }
    }
    pub fn triangle(&self, pts: &[Vec3], tri: usize) -> [Vec3; 3] {
        [0, 1, 2].map(|k| pts[self.indices[tri + k] as usize])
    }
    // The Christmas belt replaces the side ribbon. Keep the ribbon's contact
    // geometry for posing, but exclude it from drawing and picking.
    pub fn visible_indices(&self) -> &[u32] {
        if self.santa {
            &self.indices[..self.parts[WAIST_RIBBON].indices.start]
        } else {
            &self.indices
        }
    }
    // Orthographic screen picking on the *final* deformed mesh, frontmost triangle wins.
    pub fn pick(&self, p: &[Vec3], q: Vec2) -> Option<Hit> {
        self.pick_near(p, q, 0.)
    }
    pub fn pick_near(&self, p: &[Vec3], q: Vec2, radius: f32) -> Option<Hit> {
        let mut best = radius * radius;
        let mut near = f32::NEG_INFINITY;
        let mut hit = None;
        for (part, panel) in self.parts.iter().enumerate() {
            if panel.indices.start >= self.visible_indices().len() {
                break;
            }
            let (mut lo, mut hi) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
            for v in &p[panel.vertices.clone()] {
                lo = lo.min(v.truncate());
                hi = hi.max(v.truncate());
            }
            if q.distance_squared(q.clamp(lo, hi)) > best {
                continue;
            }
            for tri in panel.indices.clone().step_by(3) {
                let [a, b, c] = self.triangle(p, tri);
                let (ab, ac, r) = ((b - a).truncate(), (c - a).truncate(), q - a.truncate());
                let det = ab.perp_dot(ac);
                if det.abs() < 1e-10 {
                    continue;
                }
                let mut u = r.perp_dot(ac) / det;
                let mut v = ab.perp_dot(r) / det;
                let mut distance = 0.;
                if u < 0. || v < 0. || u + v > 1. {
                    if best == 0. {
                        continue;
                    }
                    // A finger can overlap a silhouette without its centre
                    // touching it. Keep the actual edge and material weights
                    // so a later lift has a real point of suspension.
                    let lo = Vec2::ZERO.min(ab).min(ac);
                    let hi = Vec2::ZERO.max(ab).max(ac);
                    if r.distance_squared(r.clamp(lo, hi)) > best {
                        continue;
                    }
                    distance = f32::INFINITY;
                    let xy = [Vec2::ZERO, ab, ac];
                    let uv = [Vec2::ZERO, Vec2::X, Vec2::Y];
                    for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                        let edge = xy[j] - xy[i];
                        let t = ((r - xy[i]).dot(edge) / edge.length_squared()).clamp(0., 1.);
                        let d = r.distance_squared(xy[i] + edge * t);
                        if d < distance {
                            distance = d;
                            let weights = uv[i].lerp(uv[j], t);
                            (u, v) = (weights.x, weights.y);
                        }
                    }
                    if distance > best {
                        continue;
                    }
                }
                let pos = a + (b - a) * u + (c - a) * v;
                let bary = Vec3::new(1. - u - v, u, v);
                // Use the same temple overlap order as the ink pass, even at
                // the outer corners where a cheek lock sits just underneath.
                let mut depth = pos.z;
                if matches!(part, CAP | BANG) {
                    let bias =
                        [0, 1, 2].map(|k| self.fabric[self.indices[tri + k] as usize].contour[2]);
                    depth += bary.dot(Vec3::from_array(bias)) / 0.14;
                }
                // A direct hit always wins. Depth resolves equal-distance hits.
                if distance < best || depth > near {
                    best = distance;
                    near = depth;
                    hit = Some(Hit {
                        // Stroking the hat is still a pat on the head.
                        part: if self.santa && (HAT..VEST).contains(&part) {
                            CAP
                        } else {
                            part
                        },
                        pos,
                        tri,
                        bary,
                    });
                }
            }
        }
        hit
    }
}
