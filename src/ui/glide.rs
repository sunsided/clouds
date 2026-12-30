//! The highlight that flows from one choice to the next.

use game_toolkit::prelude::egui::{Rect, Ui, pos2};

/// Stiffness of the edge that runs ahead, per second squared.
const LEAD: f32 = 900.0;
/// Stiffness of the edge that follows. The difference stretches the highlight.
const TRAIL: f32 = 300.0;
/// Part of the critical damping. Below 1 the highlight overshoots a little.
const DAMPING: f32 = 0.74;
/// Longest step of the springs, in seconds. Longer ones would not be stable.
const MAX_STEP: f32 = 0.008;

/// One edge of the highlight, on a spring.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Edge {
    /// Position in points.
    at: f32,
    /// Points per second.
    speed: f32,
}

/// The left and the right edge, relative to the row.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Glide {
    /// The left edge.
    left: Edge,
    /// The right edge.
    right: Edge,
}

impl Edge {
    /// An edge that rests at `at`.
    const fn resting(at: f32) -> Self {
        Self { at, speed: 0.0 }
    }

    /// Lets the spring pull towards `goal` for `dt` seconds.
    fn pull(&mut self, goal: f32, stiffness: f32, dt: f32) {
        let drag = 2.0 * DAMPING * stiffness.sqrt();
        self.speed += ((goal - self.at) * stiffness - self.speed * drag) * dt;
        self.at += self.speed * dt;

        if (goal - self.at).abs() < 0.05 && self.speed.abs() < 1.0 {
            *self = Self::resting(goal);
        }
    }
}

impl Glide {
    /// A highlight that rests between `left` and `right`.
    const fn resting(left: f32, right: f32) -> Self {
        Self {
            left: Edge::resting(left),
            right: Edge::resting(right),
        }
    }

    /// Moves towards the place between `left` and `right` for `dt` seconds.
    fn step(&mut self, left: f32, right: f32, dt: f32) {
        // The edge in the direction of the movement runs ahead.
        let to_right = left + right > self.left.at + self.right.at;
        let (stiff_left, stiff_right) = if to_right {
            (TRAIL, LEAD)
        } else {
            (LEAD, TRAIL)
        };

        let mut rest = dt.clamp(0.0, 0.1);
        while rest > 0.0 {
            let step = rest.min(MAX_STEP);
            self.left.pull(left, stiff_left, step);
            self.right.pull(right, stiff_right, step);
            rest -= step;
        }
    }
}

/// Moves the highlight of this row towards `target` and returns where it is now.
///
/// While it stretches it gets thinner, as a drop would. Without animations it jumps.
pub fn flow(ui: &Ui, target: Rect) -> Rect {
    let id = ui.scope_id().with("glide");
    let origin = ui.min_rect().left();
    let (left, right) = (target.left() - origin, target.right() - origin);

    let still = ui.style().animation_time <= 0.0;
    let mut glide = ui
        .data(|data| data.get_temp::<Glide>(id))
        .filter(|_| !still)
        .unwrap_or(Glide::resting(left, right));
    glide.step(left, right, ui.input(|input| input.stable_dt));
    ui.data_mut(|data| data.insert_temp(id, glide));
    if glide != Glide::resting(left, right) {
        ui.ctx().request_repaint();
    }

    let stretch = (glide.right.at - glide.left.at) / target.width() - 1.0;
    let inset = target.height() * (stretch.max(0.0) * 0.16).min(0.17);
    Rect::from_min_max(
        pos2(origin + glide.left.at, target.top() + inset),
        pos2(origin + glide.right.at, target.bottom() - inset),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The highlight must stretch on its way, and come to rest exactly on the choice.
    #[test]
    fn the_highlight_stretches_and_arrives() {
        let mut glide = Glide::resting(0.0, 84.0);
        let mut widest = 0.0_f32;
        for _ in 0..120 {
            glide.step(172.0, 256.0, 1.0 / 60.0);
            widest = widest.max(glide.right.at - glide.left.at);
        }

        assert!(widest > 110.0, "{widest}");
        assert_eq!(glide, Glide::resting(172.0, 256.0));
    }

    /// A click on the way back must not break it, not even with long frames.
    #[test]
    fn a_change_of_mind_is_fine() {
        let mut glide = Glide::resting(0.0, 84.0);
        glide.step(172.0, 256.0, 0.06);
        for _ in 0..40 {
            glide.step(0.0, 84.0, 0.1);
            assert!(glide.right.at > glide.left.at);
        }

        assert_eq!(glide, Glide::resting(0.0, 84.0));
    }
}
