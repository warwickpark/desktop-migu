//! Decision layer. All distances (including pointer thresholds) are independent of DPI.
//! Actions own their time, and complete important beats before the next utility draw.
use crate::{
    ledges::{Ledge, Wall},
    physics::GRAVITY,
    rig::Hit,
};
use glam::Vec2;
use std::f32::consts::{PI, TAU};

pub const FPS: f32 = crate::timing::FPS as f32;
const PALM_HEIGHT: f32 = 0.965;
pub const DT: f32 = 1. / FPS;
pub const PRESS_TIME: f32 = 0.40;
pub const CRY_TIME: f32 = 2.75;
// The forehead reaches the glass before the stuffing compresses.
const HEAD_REACH: f32 = 0.51;
pub const BUMP_REACH: f32 = 0.445;
pub const BUMP_HEIGHT: f32 = 1.;
pub const BUMP_SEAT: f32 = 0.46;
pub const BUMP_TIME: f32 = 2.25;
pub const SCREEN_MARGIN: f32 = 0.027;
const FRINGE_SOOTHE_TIME: f32 = 1.35;

pub fn hop_height(t: f32) -> f32 {
    0.392 * beat(t % 1.25, 0.27, 0.593, 0.936)
}

pub fn smooth(x: f32) -> f32 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
pub fn ease(t: f32, a: f32, b: f32) -> f32 {
    smooth((t - a) / (b - a))
}
pub fn beat(t: f32, a: f32, peak: f32, b: f32) -> f32 {
    ease(t, a, peak) * (1. - ease(t, peak, b))
}
fn towards(from: f32, to: f32, step: f32) -> f32 {
    from + (to - from).clamp(-step, step)
}
pub fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Rest,
    Rise,
    Stand,
    Sit,
    Watch,
    Wave,
    Walk,
    Run,
    Skip,
    Hop,
    Lie,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "Prone pose used only in animation tests")
    )]
    Flop,
    Notice,
    Chase,
    Trip,
    Bump,
    Tiptoe,
    Leap,
    Hang,
    Pant,
    Pat,
    Poke,
    Press,
    Brush,
    Fix,
    Hold,
    Drop,
    Land,
    Stamp,
    Sulk,
    Cry,
    Delight,
}
use Action::*;
impl Action {
    #[cfg(test)]
    pub const ALL: [Self; 32] = [
        Rest, Rise, Stand, Sit, Watch, Wave, Walk, Run, Skip, Hop, Lie, Flop, Notice, Chase, Trip,
        Tiptoe, Leap, Hang, Pant, Pat, Poke, Press, Brush, Fix, Hold, Drop, Land, Stamp, Sulk, Cry,
        Delight, Bump,
    ];
    pub fn travels(self) -> bool {
        self == Walk || self.runs()
    }
    fn runs(self) -> bool {
        matches!(self, Run | Chase | Skip)
    }
    pub fn lying(self) -> bool {
        matches!(self, Lie | Flop | Trip)
    }
    pub fn direct(self) -> bool {
        matches!(self, Hold | Press | Brush | Hang)
    }
    pub fn calm(self) -> bool {
        matches!(
            self,
            Rest | Stand | Watch | Wave | Walk | Skip | Run | Flop | Lie
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Intent {
    Call,
    Pat,
    Poke(Hit),
    Press(Hit, f32),
    Brush(f32),
    Tug(Hit),
    Grab(Hit),
    Shake(f32),
    Release(Vec2),
    Cancel,
}
#[derive(Clone, Copy)]
pub struct Feelings {
    pub curiosity: f32,
    pub joy: f32,
    pub fatigue: f32,
    pub irritation: f32,
    pub attention: f32,
}
#[derive(Clone, Copy)]
pub struct Rebound {
    pub at: f32,
    pub point: Vec2,
    pub side: f32,
}
pub struct Brain {
    pub act: Action,
    pub t: f32,
    pub serial: u64,
    pub clock: f32,
    pub x: f32,
    pub y: f32,
    ledges: Vec<Ledge>,
    pub walls: Vec<Wall>,
    pub bump_x: f32,
    support: Option<Ledge>,
    carried_from: Option<u64>,
    airborne_head: Vec2,
    pub rebound: Option<Rebound>,
    pub yaw: f32,
    pub pointer: Option<Vec2>,
    pub limits: Vec2,
    // Stay within reach during the tutorial, without naps or wandering off.
    pub attentive: bool,
    // Never get up or be lifted, like the one in the box on the website.
    pub settled: bool,
    pub mood: Feelings,
    pub manual: bool,
    pub view_angle: Option<f32>,
    pub cursor_velocity: Vec2,
    pub hold: Option<Hit>,
    // A horizontal drag along the ground keeps the seated silhouette until
    // there is room under the grip for the legs to unfold.
    pub pickup: f32,
    pub tail_grip: Option<Hit>,
    pub dent: Option<Hit>,
    pub pressure: f32,
    pub fringe: f32,
    pub sway: f32,
    pub spin: crate::suspension::Spin,
    pub shakes: u64,
    pub stride: f32,
    pub look: Vec2,
    pub side: f32,
    pub efforts: u8,
    pub chase_active: bool,
    pub seated: bool,
    pub blink: f32,
    pub hard_landing: bool,
    pub dizzy_drop: bool,
    pub speed: f32,
    pub lift: f32,
    rng: u64,
    end: f32,
    dest: f32,
    after: Action,
    velocity: Vec2,
    swing_v: f32,
    previous: [Action; 3],
    next_blink: f32,
    pat_until: f32,
    fringe_upset: bool,
    next_trip: f32,
    next_meet: f32,
    chase_until: f32,
    horizon: f32,
    last_poke: f32,
    pokes: u8,
    hop_origin: f32,
    hop_target: f32,
    next_turn: f32,
    gaze_offset: f32,
    // Kept apart from the user's pointer so a friend can receive a wave
    // without turning the rest of the interaction system into a fake cursor.
    greeting_toward: Option<f32>,
}
impl Brain {
    pub fn new(seed: u64, limits: Vec2) -> Self {
        Self {
            act: Rest,
            t: 0.,
            serial: 0,
            clock: 0.,
            x: 0.,
            y: 0.,
            ledges: vec![],
            walls: vec![],
            bump_x: 0.,
            support: None,
            carried_from: None,
            airborne_head: Vec2::Y * BUMP_HEIGHT,
            rebound: None,
            yaw: 0.13,
            pointer: None,
            limits,
            attentive: false,
            settled: false,
            mood: Feelings {
                curiosity: 0.68,
                joy: 0.48,
                fatigue: 0.1,
                irritation: 0.,
                attention: 0.,
            },
            manual: false,
            view_angle: None,
            cursor_velocity: Vec2::ZERO,
            hold: None,
            pickup: 1.,
            tail_grip: None,
            dent: None,
            pressure: 0.,
            fringe: 0.,
            sway: 0.,
            spin: Default::default(),
            shakes: 0,
            stride: 0.,
            look: Vec2::ZERO,
            side: 1.,
            efforts: 0,
            chase_active: false,
            seated: true,
            blink: 0.,
            hard_landing: false,
            dizzy_drop: false,
            speed: 0.,
            lift: 0.,
            rng: seed.max(1),
            end: 2.3,
            dest: 0.,
            after: Wave,
            velocity: Vec2::ZERO,
            swing_v: 0.,
            previous: [Rest; 3],
            next_blink: 1.63,
            pat_until: 0.,
            fringe_upset: false,
            next_trip: 0.,
            next_meet: 4.,
            chase_until: 0.,
            horizon: 0.,
            last_poke: -10.,
            pokes: 0,
            hop_origin: 0.,
            hop_target: 0.,
            next_turn: 1.2,
            gaze_offset: 0.,
            greeting_toward: None,
        }
    }
    fn random(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / 16777216.
    }
    pub fn edge(&self) -> f32 {
        (self.limits.x - 0.91).max(0.15)
    }

    pub fn floor(&self) -> f32 {
        self.support.map_or(0., |s| s.y)
    }

    pub fn tracking_window(&self) -> bool {
        self.support.is_some() || matches!(self.act, Hold | Hang | Drop | Leap | Hop)
    }

    /// The window and distance from its left edge, before screen clipping.
    pub fn window_contact(&self) -> Option<(u64, f32)> {
        self.support.map(|s| (s.id, self.x - s.anchor))
    }

    fn shift_x(&mut self, dx: f32) {
        self.x += dx;
        self.bump_x += dx;
        self.dest += dx;
        self.hop_origin += dx;
        self.hop_target += dx;
    }

    pub fn resize_floor(&mut self, ratio: f32) {
        if self.support.is_none() {
            let edge = self.edge();
            self.shift_x((self.x * ratio).clamp(-edge, edge) - self.x);
        }
    }

    /// The window she is on and her own place in the world.
    pub fn seat(&self) -> Option<(u64, Vec2)> {
        self.support.map(|s| (s.id, Vec2::new(self.x, self.y)))
    }

    // Preserve the contact's distance from the window frame through movement,
    // zoom and changes to the visible parts of a partially covered edge.
    pub fn set_ledges(&mut self, ledges: Vec<Ledge>, scale_ratio: f32) {
        self.ledges = ledges;
        let Some(old) = self.support else { return };
        let offset = (self.x - old.anchor) * scale_ratio;
        let limit = if self.act.runs() || self.act == Bump {
            (self.limits.x - BUMP_REACH - SCREEN_MARGIN).max(0.)
        } else {
            self.edge()
        };
        for &new in &self.ledges {
            let contact = new.anchor + offset;
            let x = contact.clamp(-limit, limit);
            if new.id != old.id || contact.abs() > self.limits.x || !new.supports(contact) {
                continue;
            }
            self.shift_x(x - self.x);
            self.y += new.y - old.y;
            // Keep the displayed feet and their support in the same space.
            // The frame-relative offset survives clipping and the next tick.
            let shift = x - contact;
            self.support = Some(Ledge {
                anchor: x - offset,
                left: new.left + shift,
                right: new.right + shift,
                ..new
            });
            return;
        }
        self.step_off();
    }

    fn step_off(&mut self) {
        let speed = self.speed;
        if self.act == Hop {
            self.y += hop_height(self.t);
        }
        self.velocity = Vec2::new(speed, 0.);
        self.enter(Drop);
        self.hard_landing = false;
        self.dizzy_drop = false;
    }

    // One-way platforms. Test the horizontal position where the descending
    // feet actually crossed the edge, including a fast throw between cels.
    pub fn catch_ledge(&mut self, from: Vec2, to: Vec2) -> bool {
        if self.manual || to.y >= from.y || self.ledges.is_empty() {
            return false;
        }
        let crossing = |y| from.x + (to.x - from.x) * ((from.y - y) / (from.y - to.y));
        let Some(ledge) = self
            .ledges
            .iter()
            .copied()
            .filter(|s| s.y > self.floor() && (to.y..=from.y).contains(&s.y))
            .filter(|s| {
                let x = crossing(s.y);
                x.abs() <= self.edge() && s.supports(x)
            })
            .max_by(|a, b| a.y.total_cmp(&b.y))
        else {
            return false;
        };
        self.support = Some(ledge);
        self.x = crossing(ledge.y);
        self.enter(Land);
        true
    }
    // Dizzy eyes and the orbiting stars share one priority decision.
    pub fn dizzy(&self) -> bool {
        self.spin.dizzy > 0.
            && match self.act {
                Hold | Hang | Drop => self.mood.irritation <= 0.65,
                Land | Stand | Rest | Watch => true,
                _ => false,
            }
    }
    // A comforting stroke gives this sulk its own end time. Use the same
    // easing for the face, the turn back towards the user and the mood.
    pub fn fringe_recovery(&self) -> f32 {
        if self.act == Sulk && self.fringe_upset && self.end > 0. {
            ease(self.t, self.end - FRINGE_SOOTHE_TIME, self.end)
        } else {
            0.
        }
    }

    /// Whether a nearby companion may start a brief greeting without
    /// interrupting play, a tutorial, or a reaction already in progress.
    pub fn can_greet(&self) -> bool {
        let nearby_active_pointer = self.pointer.is_some_and(|pointer| {
            (pointer - Vec2::new(self.x, self.floor() + 1.08)).length() < 1.4
                && self.clock < self.horizon + 0.5
        });
        matches!(self.act, Rest | Stand | Watch)
            && self.clock >= 0.5
            && !self.manual
            && !self.attentive
            && !self.settled
            && self.hold.is_none()
            && self.tail_grip.is_none()
            && !self.chase_active
            && self.spin.dizzy <= 0.
            && (self.y - self.floor()).abs() < 0.01
            && !nearby_active_pointer
            && self.mood.fatigue < 0.8
            && self.mood.irritation < 0.45
    }

    /// Turn toward a companion and wave. Calls made after the situation has
    /// changed are harmless, which keeps coordination outside the brain
    /// straightforward.
    pub fn greet(&mut self, toward: f32) {
        if !self.can_greet() || !toward.is_finite() || toward == 0. {
            return;
        }
        self.greeting_toward = Some(toward.signum());
        self.go(Wave);
    }

    /// A companion-initiated greeting, including the short stand-up lead-in.
    /// Coordinators use this to avoid replying after user input interrupted it.
    pub fn is_greeting(&self) -> bool {
        self.greeting_toward.is_some() && matches!(self.act, Rise | Wave)
    }

    pub fn enter(&mut self, next: Action) {
        let next = match next {
            _ if !self.settled => next,
            Chase => Watch,
            Rest | Watch | Wave | Notice | Pat | Poke | Press | Brush | Fix | Stamp | Sulk
            | Cry | Delight => next,
            _ => Rest,
        };
        if !matches!(next, Wave | Rise) {
            self.greeting_toward = None;
        }
        self.fringe_upset = match next {
            Fix => self.act == Brush,
            Stamp | Sulk => self.fringe_upset,
            _ => false,
        };
        self.dizzy_drop &= matches!(next, Drop | Land);
        self.hard_landing &= matches!(next, Drop | Land | Sulk);
        if matches!(next, Stamp | Sulk | Cry) {
            self.spin.clear_dizziness();
        }
        let old = self.act;
        // Grabbing detaches the feet. Only a throw from a window keeps
        // access to the other windows' sides until the next landing.
        self.carried_from = match (old, next) {
            (Hold | Hang, Hold | Hang | Drop) => self.carried_from,
            (_, Hold | Hang) if !self.manual => self.support.map(|s| s.id),
            _ => None,
        };
        self.rebound = None;
        if next == Trip && old.travels() && self.manual {
            self.stride = self.t;
        }
        // A summons lasts through one pursuit, including stumbles and retries.
        // Catching the cursor or switching to unrelated play consumes it.
        if !matches!(next, Notice | Rise | Chase | Trip | Tiptoe | Leap | Pant) {
            self.chase_active = false;
        }
        self.act = next;
        self.tail_grip = None;
        self.t = 0.;
        self.serial += 1;
        let u = self.random();
        self.end = match next {
            Rest => 3.2 + 4. * u,
            Stand => 1.6 + 2. * u,
            Watch => 2.6 + 2.6 * u,
            Lie | Flop => 4.5 + 4. * u,
            Cry => CRY_TIME,
            Wave => 2.58,
            Hop => 1.25,
            Delight => 1.22,
            Walk | Run | Skip | Chase => 10.,
            Hang => 4.1 + 1.7 * u,
            _ => 0.,
        };
        if self.manual || matches!(next, Drop | Hold | Hang) {
            self.support = None;
        }
        if !matches!(next, Drop | Hold | Hang) {
            self.y = self.floor();
        }
        if next != Hold {
            self.hold = None;
        }
        if !matches!(next, Press | Poke) {
            self.dent = None;
        }
        if !matches!(next, Brush | Fix) {
            self.fringe = 0.;
        }
        if next != Press {
            self.pressure = 0.;
        }
        if next.travels() && !old.travels() {
            self.stride = 0.;
            self.speed = 0.;
        }
        if !next.travels() && next != Trip {
            self.speed = 0.;
        }
        match next {
            Rest | Watch | Sit | Pant | Sulk | Lie | Land => self.seated = true,
            // Keep the landing pose through the tears. After a sulk she stands up.
            Cry => self.seated = old == Land,
            Stand | Walk | Run | Skip | Hop | Wave | Chase | Rise | Hang | Leap | Tiptoe | Hold
            | Drop | Stamp | Fix | Trip | Flop => self.seated = false,
            _ => {}
        }
        self.seated |= self.settled;
        match next {
            Wave => {
                self.next_meet = self.clock + 5.;
                // Raise the near sleeve so the face stays visible. Keep
                // this hand throughout the wave even if the cursor crosses.
                let right = self.greeting_toward.map_or_else(
                    || self.pointer.is_some_and(|p| p.x > self.x + 0.08),
                    |toward| toward > 0.,
                );
                self.side = if right { -1. } else { 1. };
            }
            Hang => {
                self.next_meet = self.clock + 9.;
                self.mood.joy = 0.95;
            }
            Pant => {
                self.mood.fatigue = 0.98;
                self.next_meet = self.clock + 5.;
            }
            Trip => {
                self.next_trip = self.clock + 26.;
                self.mood.fatigue += 0.13;
                if self.speed.abs() > 0.1 {
                    self.side = self.speed.signum();
                } else if self.manual {
                    // Start isolated test poses in mid-stride.
                    self.speed = self.side * 1.24;
                }
            }
            Bump => {
                self.bump_x = self.x;
                self.seated = false;
                self.next_meet = self.clock + 4.;
                self.spin.clear_dizziness();
                if self.manual {
                    self.yaw = self.side * 1.28;
                }
            }
            Stamp => {
                self.mood.irritation = 0.95;
                self.next_meet = self.clock + 6.;
            }
            Sulk => {
                self.mood.irritation = 0.69;
                self.side = if self.x > 0. { 1. } else { -1. };
            }
            Cry => {
                self.mood.irritation = self.mood.irritation.min(0.42);
            }
            Pat | Delight => {
                self.mood.joy = 1.;
                self.mood.irritation = 0.;
            }
            Land => {
                // Let the plush settle before a nearby pointer invites a wave.
                self.next_meet = self.clock + 3.2;
            }
            Leap => {
                self.efforts += 1;
                self.hop_origin = self.x;
                let dest = self.pointer.unwrap_or(Vec2::new(self.x, 1.6));
                self.hop_target =
                    (self.x + (dest.x - self.x).clamp(-0.6, 0.6)).clamp(-self.edge(), self.edge());
                self.lift = (dest.y - self.floor() - PALM_HEIGHT)
                    .clamp(0.21, if self.efforts > 1 { 1.16 } else { 1.04 });
            }
            _ => {}
        }
    }
    fn go(&mut self, act: Action) {
        if self.settled {
            self.enter(act);
        } else if self.seated
            && matches!(
                act,
                Stand | Wave | Walk | Run | Hop | Skip | Chase | Flop | Tiptoe
            )
        {
            self.after = act;
            self.enter(Rise);
        } else if !self.seated && matches!(act, Rest | Watch | Lie) {
            self.after = act;
            self.enter(Sit);
        } else {
            self.enter(act);
        }
    }
    pub fn pointer_event(&mut self, pos: Vec2, v: Vec2) {
        self.pointer = Some(pos);
        self.cursor_velocity = v.clamp_length_max(12.);
        self.horizon = self.clock + 2.;
        self.mood.attention = (self.mood.attention + 0.045).min(1.);
    }
    fn drop(&mut self, v: Vec2) {
        self.velocity = Vec2::new(v.x * 0.48, v.y * 0.4).clamp_length_max(3.);
        self.hard_landing = v.length() > 3.8 || self.mood.irritation > 0.7;
        // Keep the result of the play through the short fall and landing.
        // The visual dizziness naturally fades while she is in the air.
        self.dizzy_drop = self.spin.dizzy > 0.;
        self.enter(Drop);
    }
    pub fn time_to_floor(&self) -> f32 {
        let v = self.velocity.y;
        let time = |y: f32| (v + (v * v + 2. * GRAVITY * (self.y - y).max(0.)).sqrt()) / GRAVITY;
        self.ledges
            .iter()
            .filter(|s| s.y <= self.y)
            .filter_map(|s| {
                let t = time(s.y);
                let x = self.x + self.velocity.x * t;
                (s.supports(x) && x.abs() <= self.edge()).then_some(t)
            })
            .fold(time(0.), f32::min)
    }
    pub fn compression(&self) -> f32 {
        let force = if self.manual { 0.93 } else { self.pressure };
        if self.seated {
            force
        } else {
            force.max(0.83 * ease(self.t, 0., PRESS_TIME))
        }
    }
    pub fn respond(&mut self, action: Intent) {
        use Intent as I;
        match action {
            // Only the repeated pointer shake in Gesture can start a pursuit.
            I::Call
                if self.pointer.is_some()
                    && !self.act.direct()
                    && !matches!(self.act, Drop | Fix | Stamp | Sulk | Trip | Bump) =>
            {
                self.efforts = 0;
                self.chase_active = true;
                self.chase_until = self.clock + 11.;
                self.mood.attention = 1.;
                self.mood.curiosity = 1.;
                self.next_meet = self.clock + 9.;
                self.enter(Notice);
            }
            I::Pat if self.fringe_upset => {
                self.pat_until = self.clock + 0.62;
                self.pokes = 0;
                if self.act != Sulk {
                    self.enter(Sulk);
                }
                if self.end == 0. {
                    self.end = self.t + FRINGE_SOOTHE_TIME;
                }
            }
            I::Pat
                if !matches!(self.act, Hold | Drop | Hang | Brush | Fix | Leap | Trip)
                    && (self.act != Bump || self.seated) =>
            {
                self.pat_until = self.clock + 0.62;
                self.pokes = 0;
                if self.act != Pat {
                    self.enter(Pat);
                }
            }
            I::Poke(hit) if !matches!(self.act, Drop | Fix | Hold) => {
                if self.act == Hang {
                    self.drop(Vec2::ZERO);
                    return;
                }
                if self.clock - self.last_poke > 0.85 {
                    self.pokes = 0;
                }
                self.pokes = self.pokes.saturating_add(1);
                self.last_poke = self.clock;
                self.side = if hit.pos.x < self.x { -1. } else { 1. };
                if self.pokes >= 3 {
                    self.pokes = 0;
                    self.enter(Stamp);
                } else {
                    self.dent = Some(hit);
                    self.mood.irritation = (self.mood.irritation + 0.24).min(1.);
                    self.enter(Poke);
                }
            }
            I::Press(hit, w) => {
                if self.act != Press {
                    self.enter(Press);
                }
                self.dent = Some(hit);
                self.pressure = w.clamp(0., 1.);
            }
            I::Brush(w) => {
                if self.act != Brush {
                    self.enter(Brush);
                }
                self.fringe = w.clamp(-1., 1.);
            }
            I::Tug(h) => {
                // A small tug first takes up the slack. A longer pull commits
                // to Grab with this same material point, even off the hair.
                self.chase_active = false;
                if !matches!(self.act, Stand | Rest | Watch | Flop | Lie) {
                    self.enter(if self.seated { Rest } else { Stand });
                }
                self.tail_grip = Some(h);
            }
            I::Release(_) | I::Cancel if self.tail_grip.is_some() => {
                self.tail_grip = None;
                self.end = self.end.max(self.t + 0.98);
                self.next_meet = self.clock + 1.25;
            }
            // The end of a long pull just slips out of the hand.
            I::Grab(_) if self.settled => {
                self.tail_grip = None;
                self.end = self.end.max(self.t + 0.98);
            }
            I::Grab(h) => {
                self.pickup = ease(self.y - self.floor(), 0., 0.15);
                self.enter(Hold);
                self.hold = Some(h);
            }
            I::Shake(severity) if matches!(self.act, Hang | Hold) && !self.spin.circling() => {
                self.shakes += 1;
                self.mood.irritation = (self.mood.irritation + severity).min(1.);
                if self.act == Hang && self.mood.irritation > 0.8 {
                    self.drop(self.cursor_velocity);
                }
            }
            I::Release(_) | I::Cancel if matches!(self.act, Hold | Hang) => {
                let v = if let I::Release(v) = action {
                    v
                } else {
                    Vec2::ZERO
                };
                self.drop(v);
            }
            I::Release(_) | I::Cancel => match self.act {
                Brush if self.fringe.abs() > 0.21 => self.enter(Fix),
                // The knees have already given way. Even a short downstroke
                // finishes the compression before the seat hits the floor.
                Press if !self.seated => {}
                Press | Brush => self.enter(Delight),
                _ => {}
            },
            _ => {}
        }
    }
    /// Change the world origin, such as when the tutorial's stage gives way
    /// to the desktop. Windows are found again in the new coordinates.
    pub fn relocate(&mut self, by: Vec2) {
        self.ledges.clear();
        self.walls.clear();
        self.support = None;
        self.shift_x(by.x);
        self.y += by.y;
        self.pointer = self.pointer.map(|p| p + by);
        for hit in [&mut self.hold, &mut self.tail_grip, &mut self.dent]
            .into_iter()
            .flatten()
        {
            hit.pos += by.extend(0.);
        }
        if let Some(rebound) = &mut self.rebound {
            rebound.point += by;
        }
        self.spin.relocate(by);
    }

    /// Reading a lesson should not cost the grip she has just won.
    pub fn keep_grip(&mut self) {
        if self.act == Hang {
            self.end = self.end.max(self.t + 1.);
        }
    }
    pub fn lost_pointer(&mut self) {
        self.pointer = None;
        self.cursor_velocity = Vec2::ZERO;
        if self.act.direct() || self.tail_grip.is_some() {
            self.respond(Intent::Cancel);
        }
        if self.chase_active {
            self.chase_active = false;
            if self.act == Notice {
                self.go(Watch);
            } else if self.act == Rise && self.after == Chase {
                self.after = Stand;
            }
        }
    }
    fn choose(&mut self) {
        let m = self.mood;
        let r = 0.08 + m.fatigue * m.fatigue * 2.6;
        let play = (1. - m.fatigue).powi(2);
        let weights = [
            (Rest, 0.5 + r),
            (Stand, 0.3),
            (Watch, 0.2 + m.attention * 1.4),
            // Sleep on the back. The prone pose is only used by pose tests.
            (Lie, r * 1.25),
            (Wave, 0.13 + m.attention * 0.40),
            (Walk, 0.86 * play + 0.2),
            (Run, 0.41 * play),
            (Skip, play * (0.45 + m.joy)),
            (Hop, 0.42 * play),
        ];
        let scores = weights.map(|(a, w)| {
            let recent = match self.previous.iter().position(|p| *p == a) {
                Some(0) => 0.03,
                Some(1) => 0.24,
                Some(_) => 0.61,
                None => 1.,
            };
            let w = if self.attentive && (a.travels() || a.lying())
                || self.settled && !matches!(a, Rest | Watch | Wave)
            {
                0.
            } else {
                w
            };
            (a, w * recent)
        });
        let mut dart = self.random() * scores.iter().map(|e| e.1).sum::<f32>();
        let action = scores
            .into_iter()
            .find(|&(_, s)| {
                dart -= s;
                dart < 0.
            })
            .map_or(Rest, |x| x.0);
        self.previous.rotate_right(1);
        self.previous[0] = action;
        self.side = if self.random() > 0.5 { 1. } else { -1. };
        if action.travels() {
            let toward =
                if self.x.abs() > self.edge() * 0.42 && !(action.runs() && self.random() < 0.24) {
                    -self.x.signum()
                } else {
                    self.side
                };
            let limit = if action.runs() {
                self.limits.x
            } else {
                self.edge()
            };
            self.dest = (self.x + toward * (0.65 + self.random() * 2.1)).clamp(-limit, limit);
        }
        self.go(action);
    }
    fn travel(&mut self) {
        let chase = self.act == Chase;
        if chase && (!self.chase_active || self.pointer.is_none() || self.clock > self.chase_until)
        {
            self.chase_active = false;
            self.go(Watch);
            return;
        }
        let dest = if chase {
            self.pointer.unwrap().x.clamp(-self.limits.x, self.limits.x)
        } else {
            self.dest
        };
        let gap = dest - self.x;
        if gap.abs() < if chase { 0.17 } else { 0.021 } || self.t > self.end {
            if chase {
                self.enter(Tiptoe);
            } else {
                self.enter(Stand);
            }
            return;
        }
        if chase && self.t > 0.48 && self.clock > self.next_trip && self.speed.abs() > 1.14 {
            let sudden = gap.signum() != self.speed.signum();
            if self.random() < if sudden { 0.19 } else { 0.0026 } {
                self.enter(Trip);
                self.stumble();
                return;
            }
        }
        let run = self.act.runs();
        let desired = gap.signum() * if run { 1.24 } else { 0.43 };
        self.speed = towards(self.speed, desired, DT * 6.9);
        let aligning = (self.yaw.sin() * self.speed.signum()).clamp(0., 1.);
        let step = (self.speed * DT * aligning).clamp(-gap.abs(), gap.abs());
        if run && self.hit_wall(step) {
            return;
        }
        self.x += step;
        // Contact-phase sole travel in the shortened clips, in metres per
        // animation second. Turn-in-place frames consume no stride.
        self.stride += step.abs() / if run { 0.86 } else { 0.28 };
        self.mood.fatigue += DT * if run { 0.089 } else { 0.024 };
    }
    // Sweep the head, ignoring hair, the supporting window and edges already
    // behind it. Test the height at the crossing, even on a diagonal throw.
    fn window_hit(&self, dx: f32, dy: f32) -> Option<(f32, Vec2)> {
        if dx == 0. {
            return None;
        }
        let side = dx.signum();
        let (owner, head) = if self.act == Drop {
            (self.carried_from?, self.airborne_head)
        } else {
            (self.support?.id, Vec2::Y * BUMP_HEIGHT)
        };
        let front = self.x + head.x + side * HEAD_REACH;
        self.walls
            .iter()
            .filter(|w| w.side == side && w.id != owner)
            .filter_map(|w| {
                let fraction = (w.x - front) / dx;
                let height = self.y + head.y + dy * fraction;
                ((0. ..=1.).contains(&fraction) && (w.bottom..=w.top).contains(&height))
                    .then_some((fraction, Vec2::new(w.x, height)))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }

    fn hit_wall(&mut self, step: f32) -> bool {
        if step == 0. || self.speed * self.yaw.sin() < 0.78 {
            return false;
        }
        let side = step.signum();
        let from = self.x * side + HEAD_REACH;
        let edge = self
            .window_hit(step, 0.)
            .map_or(self.limits.x - SCREEN_MARGIN, |(_, point)| point.x * side);
        if !(from..=from + step.abs()).contains(&edge) {
            return false;
        }
        self.x = side * (edge - BUMP_REACH);
        self.side = side;
        self.enter(Bump);
        true
    }
    fn stumble(&mut self) {
        // The caught toe slows the stride first. The centre keeps moving
        // until the belly lands, followed by a short, higher-friction skid.
        let decel = if self.t < 0.33 { 0.48 } else { 3.75 };
        let next = towards(self.speed, 0., DT * decel);
        let step = (self.speed + next) * 0.5 * DT;
        let edge = self.edge().max(self.x.abs());
        self.x = (self.x + step).clamp(-edge, edge);
        self.speed = next;
        self.stride += (1. - ease(self.t, 0.015, 0.145)) * step.abs() / 0.86;
    }
    fn facing(&mut self) {
        let pt = self.pointer.unwrap_or(Vec2::new(self.x, 1.));
        let active =
            self.pointer.is_some() && (self.act == Wave || self.clock < self.horizon + 2.5);
        if self.clock >= self.next_turn {
            self.gaze_offset = (self.random() - 0.5) * 0.51;
            self.next_turn = self.clock + 1.3 + self.random() * 2.2;
        }
        let want = if let Some(toward) = self.greeting_toward.filter(|_| self.act == Wave) {
            Vec2::new(toward * 0.78, 0.)
        } else if active || self.chase_active {
            Vec2::new(
                ((pt.x - self.x) * 0.68).clamp(-1., 1.),
                ((pt.y - self.y - if self.seated { 0.66 } else { 1.08 }) * 0.9).clamp(-1., 1.),
            )
        } else if self.act == Wave {
            Vec2::ZERO
        } else {
            Vec2::new(self.gaze_offset, 0.)
        };
        self.look = self
            .look
            .lerp(want, if self.act == Wave { 0.35 } else { 0.22 });
        if self.tail_grip.is_some() {
            return;
        }
        let goal = match self.act {
            a if a.travels() => {
                let dir = if a == Chase {
                    pt.x - self.x
                } else {
                    self.dest - self.x
                };
                dir.signum() * if a == Walk { 1.16 } else { 1.28 }
            }
            Sulk if self.fringe_upset && self.end > 0. => {
                self.side * 1.12 * (1. - self.fringe_recovery())
            }
            Sulk => self.side * (PI - 1.47 * beat(self.t, 1.3, 1.93, 2.65)),
            Cry => self.look.x * 0.20,
            Lie => self.side * 1.16,
            Flop => -self.side * 1.21,
            Trip => self.side * 1.22,
            Bump => {
                self.side
                    * (1.28 - 1.04 * ease(self.t, 0.08, 0.56)
                        + 0.27 * beat(self.t, 1.05, 1.52, 2.14))
            }
            Hold | Drop => 0.14 * self.sway,
            Hang => 0.76 * self.sway,
            Wave => self.look.x * 0.62,
            Notice | Rest | Watch | Stand => self.look.x * 0.51 + 0.11,
            Pant | Tiptoe | Leap => self.look.x * 0.28,
            _ => 0.,
        };
        let delta = wrap(goal - self.yaw);
        let max_rate = if matches!(self.act, Sulk | Cry) {
            5.8
        } else {
            7.5
        };
        self.yaw = wrap(self.yaw + (delta * 0.33).clamp(-max_rate * DT, max_rate * DT));
    }
    fn rebound_at(&mut self, point: Vec2) {
        if self.velocity.x.abs() < 0.16 {
            self.velocity.x = 0.;
            return;
        }
        self.rebound = Some(Rebound {
            at: self.t + DT,
            point,
            side: self.velocity.x.signum(),
        });
        self.velocity.x *= -0.34;
    }

    // Pose changes between motion steps can carry the silhouette into
    // the monitor edge or rotate the head across a window's side.
    pub fn pose_head(&mut self, head: Vec2, feet: Vec2) {
        if self.act == Drop && !self.manual && feet.y > 0. {
            let shift = feet + head - (Vec2::new(self.x, self.y) + self.airborne_head);
            if self.velocity.x * (self.x - feet.x) > 1e-6 {
                let x = self.velocity.x.signum() * (self.limits.x - SCREEN_MARGIN);
                self.rebound_at(Vec2::new(x, feet.y + head.y));
            } else if self.velocity.x * shift.x > 0.
                && let Some((_, point)) = self.window_hit(shift.x, shift.y)
            {
                self.rebound_at(point);
            }
        }
        self.airborne_head = head;
    }

    fn fall_segment(&mut self, dt: f32) {
        let from = Vec2::new(self.x, self.y);
        self.y += (self.velocity.y - 0.5 * GRAVITY * dt) * dt;
        self.velocity.y -= GRAVITY * dt;
        self.x += self.velocity.x * dt;
        self.catch_ledge(from, Vec2::new(self.x, self.y));
    }

    // The pin, body swing and angular velocity run on presentation time.
    // Reversals transfer momentum to a damped pendulum, even between cels.
    pub fn move_pin(&mut self, lever: Vec2, dt: f32) {
        let carried = matches!(self.act, Hang | Hold);
        self.spin.advance(
            self.pointer.filter(|_| carried),
            lever,
            dt,
            self.act == Drop,
        );
        if self.act == Hang && (self.spin.velocity.length() > 0.09 || self.spin.circling()) {
            // Deliberate play renews the grip. A quiet pointer eventually
            // lets her climb down, and a click can still end the game.
            self.end = self.end.max(self.t + 3.9);
            self.mood.joy = (self.mood.joy + 0.16 * dt).min(1.);
        }
        if self.act == Drop && !self.manual {
            let dx = self.velocity.x * dt;
            let dy = (self.velocity.y - 0.5 * GRAVITY * dt) * dt;
            if let Some((f, point)) = self.window_hit(dx, dy) {
                // A ledge can catch her on either side of the impact time.
                self.fall_segment(dt * f);
                if self.act == Drop && self.y > 0. {
                    self.rebound_at(point);
                    self.fall_segment(dt * (1. - f));
                }
            } else {
                self.fall_segment(dt);
            }
            self.swing_v *= (-1.8 * dt).exp();
            self.sway = (self.sway + self.swing_v * dt).clamp(-0.89, 0.89);
            return;
        }
        // Tangential acceleration of a pendulum with a moving suspension
        // point. Constant-speed travel has no sustained sideways force.
        let length = if self.act == Hang {
            0.34
        } else {
            0.23 + 0.22 * lever.length().min(1.)
        };
        let damping = if self.act == Hang { 4.15 } else { 7.3 };
        let coupling = if carried {
            1. - ease(self.spin.angular_velocity().abs(), 1.5, 7.)
        } else {
            0.
        };
        let acceleration = self.spin.acceleration.clamp_length_max(36.)
            * coupling
            * if self.act == Hang { 0.50 } else { 0.36 };
        let steps = (dt * 144.).ceil().max(1.) as usize;
        let h = dt / steps as f32;
        for _ in 0..steps {
            let (s, c) = self.sway.sin_cos();
            let force = acceleration.x * c - (GRAVITY + acceleration.y) * s;
            self.swing_v += (force / length - damping * self.swing_v) * h;
            self.sway = (self.sway + self.swing_v * h).clamp(-0.81, 0.81);
        }
        if self.sway.abs() < 0.0004 && self.swing_v.abs() < 0.003 && acceleration.length() < 0.01 {
            self.sway = 0.;
            self.swing_v = 0.;
        }
    }
    pub fn tick(&mut self) {
        self.t += DT;
        self.clock += DT;
        let t = self.t;
        // Expose a full closure even when the next blink falls between cels.
        let lid = self.clock - self.next_blink;
        self.blink = ease(lid, 0., 0.085) * (1. - ease(lid, 0.135, 0.245));
        if lid > 0.245 {
            self.next_blink = self.clock + 1.7 + self.random() * 2.35;
        }
        let fringe_recovery = self.fringe_recovery();
        let m = &mut self.mood;
        m.irritation = (m.irritation - DT * (0.106 + 0.72 * fringe_recovery)).max(0.);
        m.fatigue = (m.fatigue
            - DT * if self.act.lying() || self.seated {
                0.107
            } else {
                0.009
            })
        .clamp(0., 1.);
        m.joy += (0.55 + 0.13 * fringe_recovery - m.joy) * DT * 0.18;
        m.curiosity =
            (m.curiosity + DT * if self.chase_active { -0.09 } else { 0.026 }).clamp(0.1, 1.);
        m.attention = (m.attention - DT * 0.13).max(0.);
        if let (Some(hit), Some(pt)) = (self.hold, self.pointer) {
            self.pickup = self.pickup.max(ease(pt.y - hit.pos.y, 0.012, 0.43));
        } else {
            self.pickup = 1.;
        }
        self.facing();
        if let Some(a) = self.view_angle {
            self.yaw = a;
        }
        if self.act == Trip && self.speed != 0. {
            self.stumble();
        }
        if self.act == Bump {
            let recoil = ((t - 0.085) / 0.53).clamp(0., 1.);
            self.x = self.bump_x - self.side * 0.70 * (1. - (1. - recoil).powi(2));
            self.seated = t >= BUMP_SEAT;
        }
        self.cursor_velocity *= 0.54;
        // Keep the seated drawing available for frame captures.
        if self.act == Press && !self.seated && t >= PRESS_TIME {
            self.enter(Land);
            return;
        }
        if self.manual || self.tail_grip.is_some() {
            return;
        }
        match self.act {
            a if a.travels() => self.travel(),
            Notice if t > 0.32 => self.go(Chase),
            Rise if t >= if self.after == Chase { 0.66 } else { 1.25 } => self.enter(self.after),
            Sit if t >= 1.25 => self.enter(self.after),
            Trip if t > 1.64 => self.enter(if self.chase_active { Chase } else { Stand }),
            Bump if t >= BUMP_TIME => self.enter(Rest),
            Tiptoe if !self.chase_active || self.pointer.is_none() => self.enter(Stand),
            Tiptoe if t > 0.54 => {
                let goal = self.pointer.unwrap();
                if (goal.x - self.x).abs() > 0.75 {
                    self.enter(Chase);
                } else if goal.y - self.floor() <= 0.54 {
                    self.chase_active = false;
                    self.go(Watch);
                } else if goal.y - self.floor() <= PALM_HEIGHT && (goal.x - self.x).abs() < 0.32 {
                    // A low pointer can be caught without jumping past it.
                    self.enter(Hang);
                } else {
                    self.enter(Leap);
                }
            }
            Leap => {
                let u = ((t - 0.16) / 0.73).clamp(0., 1.);
                let from = Vec2::new(self.x, self.y);
                self.y = self.floor() + self.lift * 4. * u * (1. - u);
                self.x = self.hop_origin + (self.hop_target - self.hop_origin) * smooth(u);
                if self.chase_active
                    && let Some(p) = self.pointer
                    && (0.18..0.84).contains(&t)
                    && (p.x - self.x).abs() < 0.53
                    && (p.y - PALM_HEIGHT - self.y).abs() < 0.22
                    && p.y < self.limits.y - 0.69
                    && p.y > 0.49
                {
                    self.enter(Hang);
                } else if self.catch_ledge(from, Vec2::new(self.x, self.y)) {
                    return;
                } else if t >= 0.95 {
                    if self.efforts >= 2 || self.clock >= self.chase_until {
                        self.enter(Pant);
                    } else if self.chase_active {
                        self.enter(Chase);
                    } else {
                        self.enter(Stand);
                    }
                }
            }
            Hang if self.pointer.is_none() || t > self.end => self.drop(self.cursor_velocity),
            Pant => {
                if self.pointer.is_some_and(|p| {
                    (0.55..1.66).contains(&(p.y - self.floor())) && (p.x - self.x).abs() < 1.3
                }) && t > 1.0
                    && self.chase_active
                {
                    self.efforts = 0;
                    self.chase_until = self.clock + 5.;
                    self.go(Chase);
                } else if t > 3.5 {
                    self.chase_active = false;
                    self.enter(Rest);
                }
            }
            Drop if self.y <= 0. => self.enter(Land),
            Land if t >= 0.90 => {
                // An upset doll can turn her back without getting to her feet.
                self.enter(if self.dizzy_drop {
                    Cry
                } else if self.hard_landing {
                    Sulk
                } else {
                    Rest
                })
            }
            Press if self.pressure > 0.93 && t > 2.1 => self.mood.irritation = 0.48,
            Fix if t > 1.62 => self.enter(Stamp),
            Stamp if t > 0.88 => self.enter(Sulk),
            Sulk if self.fringe_upset && self.end > 0. => {
                if t >= self.end {
                    self.enter(if self.clock < self.pat_until {
                        Pat
                    } else {
                        Rest
                    });
                }
            }
            // A hard throw gets a clear seated glare, then she cools off.
            // Keep the longer tearful branch for the fringe and poke reactions.
            Sulk if t > 2.82 => self.enter(if self.hard_landing { Rest } else { Cry }),
            Cry if t > self.end => self.enter(if self.seated { Rest } else { Stand }),
            Pat if self.clock >= self.pat_until => self.enter(Delight),
            Poke if t > 0.49 => self.enter(if self.seated { Rest } else { Stand }),
            Delight if t >= self.end => self.enter(if self.seated { Watch } else { Stand }),
            a if a.calm()
                && self.spin.dizzy <= 0.
                && self.pointer.is_some_and(|p| {
                    (p.x - self.x).abs() < 0.93 && (0.68..1.98).contains(&(p.y - self.floor()))
                })
                && self.clock > self.next_meet
                && self.clock < self.horizon
                && t > 1.1
                && self.mood.fatigue < 0.8 =>
            {
                self.next_meet = self.clock + 6.;
                let watch = self.random() < 0.39 * self.mood.curiosity;
                self.go(if watch { Watch } else { Wave });
            }
            a if (a.calm() || a == Hop) && t >= self.end && self.spin.dizzy <= 0. => {
                if self.previous == [Rest; 3] && self.clock < 3. {
                    self.go(Wave);
                } else {
                    self.choose();
                }
            }
            _ => {}
        }
        self.x = self.x.clamp(-self.limits.x, self.limits.x);
        if self.act == Hop && !self.ledges.is_empty() {
            self.catch_ledge(
                Vec2::new(self.x, self.y + hop_height(t - DT)),
                Vec2::new(self.x, self.y + hop_height(t)),
            );
        }
        if self.support.is_some_and(|s| !s.supports(self.x)) && self.act != Leap {
            self.step_off();
        }
    }
    pub fn rising_fast(&self) -> bool {
        self.after == Chase
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn running(side: f32) -> Brain {
        let mut b = Brain::new(44, Vec2::new(4., 4.));
        b.enter(Run);
        b.dest = side * b.limits.x;
        b.yaw = side * 1.28;
        b.speed = side * 1.24;
        b
    }

    fn on_window(b: &mut Brain) {
        b.support = Some(Ledge {
            id: 2,
            left: -3.,
            right: 3.,
            y: 1.,
            anchor: -3.,
        });
        b.y = b.floor();
    }

    #[test]
    fn companion_greeting_waits_for_idle_and_faces_the_friend() {
        for toward in [-1., 1.] {
            let mut brain = Brain::new(31, Vec2::splat(3.));
            brain.clock = 0.5;
            assert!(brain.can_greet());

            brain.greet(toward);
            assert_eq!(brain.act, Rise);
            assert!(brain.is_greeting());
            while brain.act == Rise {
                brain.tick();
            }
            assert_eq!(brain.act, Wave);
            assert!(brain.is_greeting());
            assert_eq!(brain.side, -toward);
            for _ in 0..4 {
                brain.tick();
            }
            assert!(brain.look.x * toward > 0.);
        }
    }

    #[test]
    fn companion_greeting_never_interrupts_recent_or_direct_play() {
        let mut brain = Brain::new(37, Vec2::splat(3.));
        brain.clock = 0.5;
        brain.pointer_event(Vec2::new(0., 1.), Vec2::ZERO);
        assert!(!brain.can_greet());
        brain.greet(1.);
        assert_eq!(brain.act, Rest);

        brain.horizon = 0.;
        brain.enter(Hold);
        assert!(!brain.can_greet());
        brain.greet(-1.);
        assert_eq!(brain.act, Hold);
        assert!(!brain.is_greeting());
    }

    #[test]
    fn distant_pointer_does_not_block_a_companion_greeting() {
        let mut brain = Brain::new(41, Vec2::splat(4.));
        brain.clock = 0.5;
        brain.pointer_event(Vec2::new(3.5, 3.5), Vec2::ZERO);
        assert!(brain.can_greet());

        brain.pointer_event(Vec2::new(0., 1.08), Vec2::ZERO);
        assert!(!brain.can_greet());
    }

    #[test]
    fn bump_recoils_once_then_rests_without_anger_or_tears() {
        for side in [-1., 1.] {
            for monitor in [false, true] {
                let mut b = running(side);
                let edge = if monitor { b.limits.x - 0.027 } else { 1.45 };
                if !monitor {
                    on_window(&mut b);
                    b.walls.push(Wall {
                        id: 1,
                        x: edge * side,
                        side,
                        bottom: 1.6,
                        top: 2.35,
                    });
                }
                for _ in 0..80 {
                    b.tick();
                    if b.act != Run {
                        break;
                    }
                }
                assert_eq!(b.act, Bump);
                assert!((b.x * side + BUMP_REACH - edge).abs() < 0.001);
                assert_eq!(b.side, side);
                let contact = b.x;
                let irritation = b.mood.irritation;
                for _ in 0..50 {
                    b.tick();
                    assert!(matches!(b.act, Bump | Rest));
                    assert!(b.mood.irritation <= irritation);
                    assert!((b.x - contact) * side <= 0.);
                }
                assert_eq!(b.act, Rest);
                assert!(b.seated && (contact - b.x) * side > 0.50);
            }
        }
    }

    #[test]
    fn bump_requires_a_fast_approach_from_the_exposed_side_at_head_height() {
        let wall = Wall {
            id: 1,
            x: 0.8,
            side: 1.,
            bottom: 0.,
            top: 2.4,
        };
        for (perched, act, obstacle) in [
            (false, Run, wall),
            (true, Walk, wall),
            (true, Run, Wall { id: 2, ..wall }),
            (true, Run, Wall { side: -1., ..wall }),
            (
                true,
                Run,
                Wall {
                    bottom: 2.25,
                    ..wall
                },
            ),
            (true, Run, Wall { top: 1.45, ..wall }),
            (true, Run, Wall { x: 0.1, ..wall }),
        ] {
            let mut b = running(1.);
            if perched {
                on_window(&mut b);
            }
            b.enter(act);
            b.walls.push(obstacle);
            for _ in 0..24 {
                b.tick();
            }
            assert_eq!(b.act, act);
            assert!(b.x > 0.40);
        }
        let mut b = running(1.);
        b.walls.push(Wall {
            bottom: 1.7,
            top: 2.4,
            ..wall
        });
        on_window(&mut b);
        for _ in 0..24 {
            b.tick();
        }
        assert_eq!((b.act, b.floor()), (Bump, 1.));
        assert!(b.seated);
    }

    #[test]
    fn rebound_keeps_gravity_and_landing_reaction_on_both_sides() {
        for side in [-1., 1.] {
            for dizzy in [false, true] {
                let mut b = Brain::new(7, Vec2::splat(4.));
                on_window(&mut b);
                b.enter(Hold);
                b.x = 0.;
                b.y = 1.8;
                b.spin.dizzy = if dizzy { 0.2 } else { 0. };
                b.respond(Intent::Release(Vec2::new(side * 6., -1.)));
                let v = b.velocity;
                let wall = Wall {
                    id: 9,
                    side,
                    x: side * (HEAD_REACH + 0.06),
                    bottom: 2.7,
                    top: 3.,
                };
                b.walls = vec![
                    Wall {
                        x: side * (HEAD_REACH + 0.12),
                        ..wall
                    },
                    Wall {
                        id: 2,
                        x: side * (HEAD_REACH + 0.03),
                        ..wall
                    },
                    wall,
                ];
                b.move_pin(Vec2::ZERO, DT);
                let hit = b.rebound.unwrap();
                assert!((hit.point.x - wall.x).abs() < 1e-5);
                assert!(b.x * side < 0.06 && b.velocity.x * side < 0.);
                assert!(b.velocity.x.abs() < 0.5 * v.x.abs());
                assert!((b.velocity.y - (v.y - GRAVITY * DT)).abs() < 1e-5);
                assert!((b.y - (1.8 + (v.y - 0.5 * GRAVITY * DT) * DT)).abs() < 1e-5);
                assert_eq!(b.act, Drop);
                assert!(b.hard_landing);
                for _ in 0..35 {
                    b.move_pin(Vec2::ZERO, DT);
                    b.tick();
                }
                assert_eq!(b.act, if dizzy { Cry } else { Sulk });
                assert!(b.rebound.is_none() && b.carried_from.is_none());
            }
        }
    }

    #[test]
    fn dizzy_drop_stays_seated_through_tears_and_recovery() {
        let mut brain = Brain::new(7, Vec2::new(2., 2.));
        brain.spin.dizzy = 0.01;
        brain.drop(Vec2::ZERO);
        assert!(brain.dizzy_drop);
        brain.y = 0.;
        brain.tick();
        assert_eq!(brain.act, Land);
        while brain.act == Land {
            brain.tick();
        }
        assert_eq!(brain.act, Cry);
        assert!(brain.seated);
        assert!(!brain.dizzy_drop);
        for _ in 0..=(CRY_TIME / DT) as usize {
            brain.tick();
            assert!(brain.seated);
        }
        assert_eq!(brain.act, Rest);
    }

    #[test]
    fn ordinary_drop_returns_to_rest() {
        let mut brain = Brain::new(7, Vec2::new(2., 2.));
        brain.drop(Vec2::ZERO);
        assert!(!brain.dizzy_drop);
        brain.y = 0.;
        brain.tick();
        while brain.act == Land {
            brain.tick();
        }
        assert_eq!(brain.act, Rest);
    }

    #[test]
    fn hard_throw_sulks_while_a_dizzy_throw_still_cries() {
        let mut brain = Brain::new(7, Vec2::new(2., 2.));
        brain.drop(Vec2::X * 4.);
        assert!(brain.hard_landing && !brain.dizzy_drop);
        brain.y = 0.;
        brain.tick();
        while brain.act == Land {
            brain.tick();
        }
        assert_eq!(brain.act, Sulk);
        for _ in 0..=(2.83 / DT) as usize {
            brain.tick();
        }
        assert_eq!(brain.act, Rest);
        assert!(!brain.hard_landing);

        brain.spin.dizzy = 0.5;
        brain.drop(Vec2::X * 4.);
        brain.y = 0.;
        brain.tick();
        while brain.act == Land {
            brain.tick();
        }
        assert_eq!(brain.act, Cry);
        assert!(brain.seated);
    }

    #[test]
    fn repeated_strokes_can_win_her_over_after_the_fringe_sulk() {
        let mut brain = Brain::new(17, Vec2::splat(3.));
        brain.respond(Intent::Brush(1.));
        brain.respond(Intent::Release(Vec2::ZERO));
        for _ in 0..35 {
            brain.tick();
        }
        assert_eq!(brain.act, Stamp);
        for _ in 0..25 {
            brain.respond(Intent::Pat);
            brain.tick();
            assert_eq!(brain.act, Sulk);
        }
        for _ in 0..4 {
            brain.tick();
        }
        assert_eq!(brain.act, Pat);
    }

    #[test]
    fn prompt_petting_after_a_fringe_lift_recovers_through_a_sulk() {
        let mut brain = Brain::new(19, Vec2::splat(3.));
        brain.respond(Intent::Brush(0.85));
        brain.respond(Intent::Release(Vec2::ZERO));
        assert_eq!(brain.act, Fix);

        brain.respond(Intent::Pat);
        assert_eq!(brain.act, Sulk);
        assert!(brain.fringe_upset);
        assert!(brain.mood.irritation > 0.5);
        let recovery_at = brain.end;

        for _ in 0..5 {
            brain.tick();
            brain.respond(Intent::Pat);
        }
        assert_eq!(brain.end, recovery_at);
        assert_eq!(brain.act, Sulk);

        for _ in 0..23 {
            brain.tick();
        }
        assert_eq!(brain.act, Rest);
        assert!(!brain.fringe_upset);
        assert!(brain.mood.joy < 0.8);
    }

    #[test]
    fn fringe_upset_clears_when_another_interaction_interrupts_it() {
        let mut brain = Brain::new(21, Vec2::splat(3.));
        brain.respond(Intent::Brush(0.85));
        brain.respond(Intent::Release(Vec2::ZERO));
        brain.respond(Intent::Pat);
        assert!(brain.fringe_upset);

        brain.enter(Stand);
        assert!(!brain.fringe_upset);
        assert_eq!(brain.fringe_recovery(), 0.);
    }

    #[test]
    fn ordinary_petting_still_turns_into_delight_without_a_wait() {
        let mut brain = Brain::new(23, Vec2::splat(3.));
        brain.enter(Stand);
        brain.respond(Intent::Pat);
        assert_eq!(brain.act, Pat);
        for _ in 0..13 {
            brain.tick();
        }
        assert_eq!(brain.act, Delight);
        assert_eq!(brain.mood.irritation, 0.);
    }
}
