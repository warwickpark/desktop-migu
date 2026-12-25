//! Small secondary motions on top of the authored animation. The long
//! twin-tails have a separate world-space solver in tails.rs.
use crate::{
    acting::Acting,
    brain::{Action, Brain, DT},
    rig::{BANG, Pose, Rig, TIE},
};
use glam::{Mat4, Quat, Vec3};
use serde_json::Value;

// One clock and one down direction for free fall, the pin and the fabric.
// Model metres, seconds. The sculpted doll has the same snappy fall as its jumps.
pub const GRAVITY: f32 = 12.8;
pub const SUBSTEPS: usize = 120 / crate::timing::FPS;
pub const H: f32 = DT / SUBSTEPS as f32;

#[derive(Default)]
pub struct Bell {
    pub angle: f32,
    velocity: f32,
    last_peak: f32,
    height: f32,
    cooldown: f32,
}
impl Bell {
    // The cape rocks with the shoulders. Let the bell lag behind, and ring
    // only when the clapper has travelled far enough to hit the other side.
    pub fn tick(&mut self, b: &Brain, a: &Acting, turn: f32) -> Option<f32> {
        let lift = a.height - self.height;
        self.height = a.height;
        let target = (-7.2 * a.roll - turn.sin() + 4. * lift * b.side).clamp(-0.42, 0.42);
        if b.act == Action::Poke && b.t <= DT && b.dent.is_some_and(|h| h.part == TIE) {
            self.velocity = -6. * b.side;
        }
        self.cooldown = (self.cooldown - DT).max(0.);
        let mut strike = None;
        for _ in 0..SUBSTEPS {
            let old = self.velocity;
            self.velocity += (152. * (target - self.angle) - 8. * self.velocity) * H;
            if old.signum() != self.velocity.signum() {
                let travel = (self.angle - self.last_peak).abs();
                self.last_peak = self.angle;
                if travel > 0.22 && self.angle.abs() > 0.15 && self.cooldown <= 0. {
                    strike = Some(self.angle);
                    self.cooldown = 0.42;
                }
            }
            self.angle = (self.angle + self.velocity * H).clamp(-0.56, 0.56);
        }
        strike
    }
}

#[derive(Clone, Copy)]
pub struct Interval<'a> {
    pub brain: &'a Brain,
    pub steps: usize,
}

#[derive(Clone, Copy)]
pub struct Capsule {
    pub a: Vec3,
    pub b: Vec3,
    pub radius: f32,
}
impl Capsule {
    pub fn relocate(&mut self, by: Vec3) {
        self.a += by;
        self.b += by;
    }
    pub(crate) fn closest(self, p: Vec3) -> Vec3 {
        let axis = self.b - self.a;
        self.a + axis * ((p - self.a).dot(axis) / axis.length_squared().max(1e-9)).clamp(0., 1.)
    }
}
struct Collider {
    bone: usize,
    shape: Capsule,
}
struct Spring {
    child: usize,
    weights: Vec<usize>,
    radius: f32,
    k: f32,
    friction: f32,
    gravity: f32,
    limit: f32,
    rest: Option<Vec3>,
    offset: Vec3,
    v: Vec3,
    kind: Kind,
}
#[derive(PartialEq, Copy, Clone)]
enum Kind {
    Cheek,
    Bang,
    Tie,
    Skirt,
}
pub struct Physics {
    colliders: Vec<Collider>,
    springs: Vec<Option<Spring>>,
    previous: Option<(Vec3, Quat)>,
}
fn vector(v: &Value) -> Vec3 {
    Vec3::from_array([0, 1, 2].map(|i| v[i].as_f64().unwrap() as f32))
}
fn num(v: &Value) -> f32 {
    v.as_f64().unwrap() as f32
}
impl Physics {
    pub fn new(r: &Rig) -> Self {
        let root = &r.springs;
        let colliders = root["colliders"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| {
                let c = &item["shape"]["capsule"];
                Collider {
                    bone: item["node"].as_u64().unwrap() as usize,
                    shape: Capsule {
                        a: vector(&c["offset"]),
                        b: vector(&c["tail"]),
                        radius: num(&c["radius"]),
                    },
                }
            })
            .collect();
        let mut springs: Vec<Option<Spring>> = r.order.iter().map(|_| None).collect();
        for chain in root["springs"].as_array().unwrap() {
            let name = chain["name"].as_str().unwrap();
            let (kind, limit) = match name.split_whitespace().next().unwrap() {
                "Twin-tail" => continue,
                "Cheek" => (Kind::Cheek, 0.064),
                "Tie" => (Kind::Tie, 0.28),
                "Skirt" => (Kind::Skirt, 0.109),
                _ => (Kind::Bang, 0.042),
            };
            let weights: Vec<_> = chain["colliderGroups"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|group| {
                    root["colliderGroups"][group.as_u64().unwrap() as usize]["colliders"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|x| x.as_u64().unwrap() as usize)
                })
                .collect();
            for pair in chain["joints"].as_array().unwrap().windows(2) {
                let j = &pair[0];
                let idx = j["node"].as_u64().unwrap() as usize;
                springs[idx] = Some(Spring {
                    kind,
                    limit,
                    weights: weights.clone(),
                    child: pair[1]["node"].as_u64().unwrap() as usize,
                    radius: num(&j["hitRadius"]),
                    k: num(&j["stiffness"]) * 54.,
                    friction: num(&j["dragForce"]) * 24.,
                    gravity: num(&j["gravityPower"]) * 3.6 * GRAVITY,
                    rest: None,
                    offset: Vec3::ZERO,
                    v: Vec3::ZERO,
                });
            }
        }
        Self {
            colliders,
            springs,
            previous: None,
        }
    }
    pub fn relocate(&mut self, by: Vec3) {
        if let Some((pos, _)) = &mut self.previous {
            *pos += by;
        }
    }
    pub fn shapes(&self, g: &[Mat4]) -> Vec<Capsule> {
        self.colliders
            .iter()
            .map(|c| {
                let m = g[c.bone];
                Capsule {
                    a: m.transform_point3(c.shape.a),
                    b: m.transform_point3(c.shape.b),
                    // The head grows uniformly. Shortened leg capsules only
                    // change along their local Y axis, never across the radius.
                    radius: c.shape.radius * m.x_axis.length(),
                }
            })
            .collect()
    }
    pub fn solve(
        &mut self,
        r: &Rig,
        a: &Acting,
        pos: Vec3,
        rot: Quat,
        pivot: Vec3,
        interval: Interval<'_>,
    ) -> Pose {
        let Interval { brain, steps } = interval;
        let pin_fringe = brain.hold.is_some_and(|hit| hit.part == BANG);
        let (old, q) = self.previous.replace((pos, rot)).unwrap_or((pos, rot));
        let mut base = r.globals(&a.pose);
        r.fit_capsules(&mut base);
        let caps = self.shapes(&base);
        let mut out = a.pose.clone();
        let mut world = vec![Mat4::IDENTITY; base.len()];
        for &i in &r.order {
            let parent = r.parent[i].map_or(Mat4::IDENTITY, |j| world[j]);
            let m = parent * out.nodes[i].matrix();
            world[i] = m;
            let Some(s) = &mut self.springs[i] else {
                continue;
            };
            let root = m.w_axis.truncate();
            let goal = m.transform_point3(out.nodes[s.child].p);
            let length = goal.distance(root).max(0.001);
            let forward = (goal - root) / length;
            // Position and velocity are in world space. Interpolate the
            // rotating anchor on its arc, then project constraints in local
            // cloth coordinates. Gravity never rotates with the camera.
            let ref_pt = base[s.child].w_axis.truncate() - pivot;
            let last = s.rest.replace(ref_pt).unwrap_or(ref_pt);
            // The seized forelock supports the skull. If it also springs
            // freely, each correction of the pin accelerates its own root.
            // Keep updating its reference so release carries no old impulse.
            if pin_fringe && s.kind == Kind::Bang {
                s.offset = Vec3::ZERO;
                s.v = Vec3::ZERO;
                continue;
            }
            let mut prev = old + q * last;
            let mut projected = forward;
            for step in 1..=steps {
                let u = step as f32 / steps as f32;
                let orientation = q.slerp(rot, u);
                let anchor = old.lerp(pos, u) + orientation * last.lerp(ref_pt, u);
                let travel = (anchor - prev).clamp_length_max(0.16);
                prev = anchor;
                s.offset -= travel;
                let relative = s.v - travel * (0.82 / H);
                let force = Vec3::NEG_Y * s.gravity - s.offset * s.k - relative * s.friction;
                s.v += force * H;
                s.offset += s.v * H;
                let mut end = goal + orientation.conjugate() * s.offset;
                // An authored anchor already touching a collider must not be displaced
                // just by starting the simulation.
                for &n in &s.weights {
                    let c = caps[n];
                    let min = (c.radius + s.radius).min(goal.distance(c.closest(goal)));
                    let dv = end - c.closest(end);
                    let len = dv.length();
                    if len < min {
                        end += dv.normalize_or_zero() * (min - len);
                    }
                }
                if s.kind == Kind::Tie {
                    end.z = end.z.max(goal.z);
                }
                if s.kind == Kind::Skirt {
                    let away = Vec3::new(goal.x, 0., goal.z).normalize_or_zero();
                    end -= away * (end - goal).dot(away).min(0.);
                }
                if matches!(s.kind, Kind::Bang | Kind::Cheek) {
                    let normal = (goal - caps[0].closest(goal)).normalize_or_zero();
                    end -= normal * (end - goal).dot(normal).min(0.);
                }
                let v = (end - root).try_normalize().unwrap_or(forward);
                let swing = Quat::from_rotation_arc(forward, v);
                let angle = forward.dot(v).clamp(-1., 1.).acos();
                let limit = if s.kind == Kind::Bang {
                    s.limit * (1. - a.pose.keys[3] - a.pose.keys[4]).max(0.)
                } else {
                    s.limit
                };
                projected =
                    Quat::IDENTITY.slerp(swing, (limit / angle.max(1e-6)).min(1.)) * forward;
                let constrained = orientation * ((projected - forward) * length);
                // Dissipate the blocked normal component, retaining the
                // tangential velocity for follow-through on release.
                let blocked = (s.offset - constrained).normalize_or_zero();
                s.v -= blocked * (s.v - travel / H).dot(blocked).max(0.) * 0.7;
                s.offset = constrained;
                s.v = s.v.clamp_length_max(12.);
            }
            let basis = m.to_scale_rotation_translation().1.normalize();
            out.nodes[i].r = (out.nodes[i].r
                * basis.inverse()
                * Quat::from_rotation_arc(forward, projected)
                * basis)
                .normalize();
            world[i] = parent * out.nodes[i].matrix();
        }
        out
    }
}
