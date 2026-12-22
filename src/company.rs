//! Meet a neighbor without taking over anyone's cursor or movement.
use crate::{Stage, brain::Brain};
use std::time::{Duration, Instant};

/// Start within waving distance. Once the row is crowded, use the largest
/// remaining gap, including space between the outer pets and the edges.
pub fn arrival(edge: f32, neighbors: impl Iterator<Item = f32>) -> f32 {
    let mut xs: Vec<_> = neighbors.map(|x| x.clamp(-edge, edge)).collect();
    if xs.is_empty() {
        return edge * 0.82;
    }
    xs.sort_by(f32::total_cmp);
    let mut best = (-edge, xs[0] + edge);
    for pair in xs.windows(2) {
        let space = (pair[1] - pair[0]) * 0.5;
        if space > best.1 {
            best = (pair[0] + space, space);
        }
    }
    let last = xs[xs.len() - 1];
    if edge - last > best.1 {
        best = (edge, edge - last);
    }
    if best.1 > 2.4 {
        // Approach the nearer neighbor instead of starting a screen away.
        if best.0 == -edge {
            xs[0] - 2.4
        } else if best.0 == edge {
            last + 2.4
        } else {
            best.0 - best.1 + 2.4
        }
    } else {
        best.0
    }
}

#[derive(Default)]
pub struct Company {
    next: Option<Instant>,
    reply: Option<(usize, usize)>,
    turn: usize,
}

impl Company {
    pub fn changed(&mut self, count: usize, now: Instant) {
        // A removed pet's index may now belong to someone else.
        self.reply = None;
        if count < 2 {
            self.next = None;
        } else if self.next.is_none() {
            self.next = Some(now + Duration::from_millis(850));
        }
    }

    pub fn update(&mut self, stages: &mut [Stage], now: Instant) {
        let Some((who, toward)) = self.choose(now, stages.len(), |a, b, reply| {
            let (a, b) = (&stages[a], &stages[b]);
            let available = |s: &Stage| {
                !s.hidden
                    && !s.fullscreen()
                    && s.leaving.is_none()
                    && s.desktop.as_ref().is_some_and(|d| !d.pressed && !d.carried)
            };
            if !available(a)
                || !available(b)
                || !a.desktop.as_ref()?.same_screen(b.desktop.as_ref()?)
            {
                return None;
            }
            direction(&a.pet.brain, &b.pet.brain, reply)
        }) else {
            return;
        };
        stages[who].pet.brain.greet(toward);
    }

    fn choose(
        &mut self,
        now: Instant,
        count: usize,
        direction: impl Fn(usize, usize, bool) -> Option<f32>,
    ) -> Option<(usize, f32)> {
        if now < self.next? {
            return None;
        }
        if let Some((a, b)) = self.reply.take() {
            self.next = Some(now + Duration::from_secs(45));
            return direction(b, a, true).map(|dx| (b, dx));
        }
        // Only one exchange at a time. Rotate who waves first in a crowd.
        for step in 0..count {
            let a = (self.turn + step) % count;
            for offset in 1..count {
                let b = (a + offset) % count;
                if let Some(dx) = direction(a, b, false) {
                    self.turn = a + 1;
                    self.reply = Some((a, b));
                    self.next = Some(now + Duration::from_millis(650));
                    return Some((a, dx));
                }
            }
        }
        self.next = Some(now + Duration::from_secs(2));
        None
    }
}

fn direction(from: &Brain, to: &Brain, reply: bool) -> Option<f32> {
    let dx = to.x - from.x;
    let ready = if reply {
        to.is_greeting()
    } else {
        to.can_greet()
    };
    let level = (from.y - to.y).abs() <= 0.5;
    (from.can_greet() && ready && level && (1.15..=4.25).contains(&dx.abs())).then_some(dx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brain::Action;
    use glam::Vec2;

    #[test]
    fn newcomers_make_room_while_staying_near_a_neighbor() {
        for edge in [0.15, 1., 4., 8., 18.] {
            let mut xs = vec![];
            for _ in 0..12 {
                let x = arrival(edge, xs.iter().copied());
                assert!(x.abs() <= edge);
                if xs.is_empty() {
                    assert_eq!(x, edge * 0.82);
                } else {
                    let nearest = xs
                        .iter()
                        .map(|other| (x - other).abs())
                        .fold(f32::INFINITY, f32::min);
                    assert!(nearest > 0. && nearest <= 2.401);
                }
                xs.push(x);
            }
        }
    }

    fn friends() -> [Brain; 2] {
        [-1., 1.].map(|x| {
            let mut b = Brain::new(31, Vec2::splat(5.));
            b.x = x;
            for _ in 0..17 {
                b.tick();
            }
            b
        })
    }

    #[test]
    fn a_wave_gets_one_delayed_reply_then_quiet() {
        let mut pair = friends();
        let mut group = Company::default();
        let start = Instant::now();
        group.changed(pair.len(), start);
        let mut tick = |ms, pair: &mut [Brain; 2]| {
            let now = start + Duration::from_millis(ms);
            if let Some((who, dx)) =
                group.choose(now, 2, |i, j, reply| direction(&pair[i], &pair[j], reply))
            {
                pair[who].greet(dx);
                return Some(who);
            }
            None
        };
        assert_eq!(tick(500, &mut pair), None);
        assert_eq!(tick(850, &mut pair), Some(0));
        assert_eq!(tick(1_200, &mut pair), None);
        for b in &mut pair {
            for _ in 0..13 {
                b.tick();
            }
        }
        assert_eq!(tick(1_500, &mut pair), Some(1));
        assert!(pair.iter().all(Brain::is_greeting));
        assert_eq!(tick(12_000, &mut friends()), None);
        assert_eq!(tick(49_000, &mut friends()), Some(1));
    }

    #[test]
    fn a_window_high_above_the_other_pet_is_not_a_neighbor() {
        let [mut a, b] = friends();
        a.set_ledges(
            vec![crate::ledges::Ledge {
                id: 1,
                anchor: -3.,
                left: -3.,
                right: 3.,
                y: 2.,
            }],
            1.,
        );
        assert!(a.catch_ledge(Vec2::new(-1., 3.), Vec2::new(-1., 1.)));
        a.enter(Action::Rest);
        assert!(a.can_greet() && b.can_greet());
        assert!(direction(&a, &b, false).is_none());
    }

    #[test]
    fn interruption_distance_and_removal_cancel_a_reply() {
        let [mut a, mut b] = friends();
        a.greet(2.);
        assert!(direction(&b, &a, true).is_some());
        b.x = 4.;
        assert!(direction(&b, &a, true).is_none());
        b.x = 1.;
        a.enter(Action::Hold);
        assert!(direction(&b, &a, true).is_none());

        let mut group = Company::default();
        let now = Instant::now();
        group.changed(2, now);
        assert!(
            group
                .choose(now + Duration::from_secs(1), 2, |_, _, _| Some(2.))
                .is_some()
        );
        group.changed(1, now);
        assert!(
            group
                .choose(now + Duration::from_secs(5), 1, |_, _, _| panic!())
                .is_none()
        );
    }
}
