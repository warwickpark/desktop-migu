//! Window frames arrive in front-to-back order in overlay pixels. Keep the
//! original left edge as the anchor even if another window splits the sill.
use crate::{render::View, rig::HEIGHT};
use glam::Vec2;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowRect {
    pub id: u64,
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub fullscreen: bool,
    pub platform: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ledge {
    pub id: u64,
    pub anchor: f32,
    pub left: f32,
    pub right: f32,
    pub y: f32,
}

/// An exposed, vertical piece of a normal desktop window frame. `side` is the
/// direction an approaching pet travels: right into a left edge, or left into
/// a right edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wall {
    pub id: u64,
    pub x: f32,
    pub bottom: f32,
    pub top: f32,
    pub side: f32,
}

impl Ledge {
    pub fn supports(self, x: f32) -> bool {
        // Leave room for the feet. The hair can hang over either end.
        x >= self.left + 0.14 && x <= self.right - 0.14
    }
}

fn subtract(spans: &mut Vec<(f32, f32)>, a: f32, b: f32) {
    for i in (0..spans.len()).rev() {
        let (left, right) = spans[i];
        if b <= left || a >= right {
            continue;
        }
        spans.swap_remove(i);
        if left < a {
            spans.push((left, a));
        }
        if b < right {
            spans.push((b, right));
        }
    }
}

pub fn fullscreen(windows: &[WindowRect], size: [u32; 2]) -> bool {
    windows
        .iter()
        .find(|w| {
            w.platform
                && w.right > 0.
                && w.left < size[0] as f32
                && w.bottom > 0.
                && w.top < size[1] as f32
        })
        .is_some_and(|w| w.fullscreen)
}

pub fn visible(windows: &[WindowRect], view: &View) -> Vec<Ledge> {
    let mut ledges = Vec::new();
    let mut spans = Vec::new();
    for (i, w) in windows.iter().enumerate() {
        let origin = view.world(Vec2::new(w.left, w.top));
        // Clip for visibility only. A monitor seam is not a window edge:
        // the supporting part of a straddling frame can span both displays.
        let (left, right) = (w.left, w.right);
        if !w.platform
            || w.fullscreen
            || origin.y <= 0.03
            || w.top < (HEIGHT + 0.12) * view.scale
            || right <= left
            || right <= 0.
            || left >= view.size[0] as f32
            || w.bottom - w.top < 0.30 * view.scale
        {
            continue;
        }
        spans.clear();
        spans.push((left, right));
        for front in &windows[..i] {
            if front.top > w.top
                || front.bottom <= w.top
                || front.right <= left
                || front.left >= right
            {
                continue;
            }
            subtract(&mut spans, front.left, front.right);
            if spans.is_empty() {
                break;
            }
        }
        for &(a, b) in &spans {
            if b > 0. && a < view.size[0] as f32 && b - a >= 0.55 * view.scale {
                ledges.push(Ledge {
                    id: w.id,
                    anchor: origin.x,
                    left: (a - view.origin.x) / view.scale,
                    right: (b - view.origin.x) / view.scale,
                    y: origin.y,
                });
            }
        }
    }
    ledges
}

/// Return only the visible parts of window sides. The platform reports all
/// windows front-to-back, so a later wall is cut wherever an earlier window
/// covers its outline.
pub fn walls(windows: &[WindowRect], view: &View) -> Vec<Wall> {
    let mut result = Vec::new();
    let mut spans = Vec::new();
    let width = view.size[0] as f32;
    let height = view.size[1] as f32;
    let minimum = 0.36 * view.scale;

    for (i, window) in windows.iter().enumerate() {
        if !window.platform || window.fullscreen || window.bottom - window.top < minimum {
            continue;
        }

        for (x, side) in [(window.left, 1.), (window.right, -1.)] {
            // A monitor edge is already handled by the desktop limit. It is
            // not an app-window wall and would otherwise duplicate that limit.
            if x <= 0. || x >= width {
                continue;
            }
            spans.clear();
            spans.push((window.top.max(0.), window.bottom.min(height)));
            if spans[0].1 - spans[0].0 < minimum {
                continue;
            }
            for front in &windows[..i] {
                // Adjacent frames may touch. A coincident edge on the same
                // side, however, belongs to the frontmost window.
                let covers = if side > 0. {
                    front.left <= x && x < front.right
                } else {
                    front.left < x && x <= front.right
                };
                if covers {
                    subtract(&mut spans, front.top.max(0.), front.bottom.min(height));
                }
                if spans.is_empty() {
                    break;
                }
            }
            for (top, bottom) in spans.drain(..) {
                if bottom - top >= minimum {
                    let upper = view.world(Vec2::new(x, top));
                    result.push(Wall {
                        id: window.id,
                        x: upper.x,
                        bottom: view.world(Vec2::new(x, bottom)).y,
                        top: upper.y,
                        side,
                    });
                }
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop;

    fn window(id: u64, left: f32, right: f32, top: f32, bottom: f32) -> WindowRect {
        WindowRect {
            id,
            left,
            right,
            top,
            bottom,
            platform: true,
            fullscreen: false,
        }
    }

    #[test]
    fn exposed_segments_keep_the_frame_anchor_through_occlusion_and_zoom() {
        let view = desktop::view(1200, 900, 1., 1.);
        let mut dialog = window(3, 750., 900., 240., 580.);
        dialog.platform = false;
        let stack = [
            window(1, 300., 500., 225., 620.),
            window(2, 450., 620., 0., 510.),
            dialog,
            window(4, -100., 1400., 420., 800.),
        ];
        let pieces = visible(&stack, &view);
        assert_eq!(pieces.len(), 4);
        let back: Vec<_> = pieces.iter().filter(|s| s.id == 4).collect();
        assert_eq!(back.len(), 3);
        for x in [125., 402., 533., 695., 830., 1000.] {
            let q = view.world(Vec2::new(x, 420.));
            assert_eq!(
                back.iter().any(|s| s.supports(q.x)),
                matches!(x, 125. | 695. | 1000.)
            );
            assert!(
                back.iter()
                    .all(|s| s.y == q.y && s.anchor == -700. / view.scale)
            );
        }
        let big = desktop::view(1200, 900, 1., 1.6);
        assert!(visible(&stack, &big).iter().all(|s| s.id == 4));
        let retina = desktop::view(2400, 1800, 2., 1.);
        let twice =
            stack.map(|w| window(w.id, w.left * 2., w.right * 2., w.top * 2., w.bottom * 2.));
        let mut twice = twice;
        twice[2].platform = false;
        assert_eq!(pieces, visible(&twice, &retina));
    }

    #[test]
    fn maximization_masks_rear_windows_and_only_foreground_fullscreen_pauses() {
        let view = desktop::view(1200, 900, 1., 1.);
        let back = window(1, 300., 740., 360., 700.);
        let max = window(2, 0., 1200., 0., 900.);
        let full = WindowRect {
            fullscreen: true,
            ..max
        };
        let elsewhere = window(3, -700., -120., 84., 600.);
        assert!(visible(&[max, back], &view).is_empty());
        assert!(!fullscreen(&[max, back], view.size));
        assert!(!fullscreen(&[back, full], view.size));
        assert!(fullscreen(&[elsewhere, full, back], view.size));
        assert!(!fullscreen(&[], view.size));
        assert!(visible(&[window(4, 111., 139., 420., 720.)], &view).is_empty());
    }

    #[test]
    fn walls_keep_only_exposed_vertical_frame_segments() {
        let view = desktop::view(1200, 900, 1., 1.);
        let stack = [
            window(2, 750., 850., 340., 520.),
            window(3, 450., 550., 400., 560.),
            window(1, 500., 800., 240., 700.),
        ];
        let walls = walls(&stack, &view);
        let left: Vec<_> = walls
            .iter()
            .filter(|wall| wall.id == 1 && wall.side > 0.)
            .collect();
        assert_eq!(left.len(), 2);
        assert_eq!(left[0].x, view.world(Vec2::new(500., 0.)).x);
        assert!(left[0].top > left[0].bottom);

        let right: Vec<_> = walls
            .iter()
            .filter(|wall| wall.id == 1 && wall.side < 0.)
            .collect();
        assert_eq!(right.len(), 2);
        let gap_top = view.world(Vec2::new(800., 340.)).y;
        let gap_bottom = view.world(Vec2::new(800., 520.)).y;
        assert!(right.iter().any(|wall| wall.bottom == gap_top));
        assert!(right.iter().any(|wall| wall.top == gap_bottom));
    }

    #[test]
    fn walls_ignore_screen_edges_but_allow_high_normal_windows() {
        let view = desktop::view(1200, 900, 1., 1.);
        let mut full = window(1, 0., 1200., 0., 900.);
        full.fullscreen = true;
        let walls = walls(
            &[
                window(2, 0., 340., 40., 510.),
                window(3, 880., 1200., 30., 520.),
                window(4, 500., 700., 12., 660.),
                full,
            ],
            &view,
        );
        assert_eq!(walls.len(), 4);
        assert!(walls.iter().all(|wall| wall.id != 1));
        assert!(walls.iter().any(|wall| wall.id == 4));
        assert!(walls.iter().all(|wall| wall.x.abs() < view.limits().x));
    }
}
