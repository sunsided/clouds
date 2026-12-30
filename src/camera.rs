//! The camera: an orbit around the cloud, or a free flight through it.

use std::f32::consts::FRAC_PI_2;

/// Tangent of half the vertical field of view, for a window that is at least as wide as high.
const TAN_HALF_FOV: f32 = 0.34;
/// The camera stops short of straight up and down, where its heading is not defined.
const MAX_PITCH: f32 = FRAC_PI_2 - 0.05;
/// Radians of rotation for each point the pointer moves.
const TURN_SPEED: f32 = 0.005;
/// How fast the camera settles, per second.
const SETTLE: f32 = 9.0;

/// Position and heading of the camera. Orbit and flight share the angles.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    /// Heading in radians. 0 looks along -z.
    yaw: f32,
    /// Angle of the view above the horizon, in radians.
    pitch: f32,
    /// Distance to the pivot. 0 in flight, where the pivot is the eye.
    distance: f32,
    /// The point the camera turns around.
    pivot: [f32; 3],
}

/// The view as the shaders need it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Position of the eye.
    pub eye: [f32; 3],
    /// Unit vector to the right of the picture.
    pub right: [f32; 3],
    /// Unit vector to the top of the picture.
    pub up: [f32; 3],
    /// Unit vector into the picture.
    pub forward: [f32; 3],
}

/// A camera that follows its controls smoothly.
pub struct Camera {
    /// Where the controls want the camera.
    goal: Pose,
    /// Where the camera is.
    pose: Pose,
}

/// The view that shows a whole cloud.
const START: Pose = Pose {
    yaw: 0.0,
    pitch: 0.02,
    distance: 5.3,
    pivot: [0.0, 0.06, 0.0],
};

impl Pose {
    /// The axes and the eye of this pose.
    fn view(&self) -> View {
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        let forward = [sin_yaw * cos_pitch, sin_pitch, -cos_yaw * cos_pitch];

        View {
            eye: add(self.pivot, forward, -self.distance),
            right: [cos_yaw, 0.0, sin_yaw],
            up: [-sin_yaw * sin_pitch, cos_pitch, cos_yaw * sin_pitch],
            forward,
        }
    }
}

impl Camera {
    /// A camera at the start view.
    pub const fn new() -> Self {
        Self {
            goal: START,
            pose: START,
        }
    }

    /// Glides back to the start view.
    pub fn reset(&mut self) {
        self.enter_orbit();
        self.goal = START;
        // Whole turns do not matter: take the short way back.
        self.pose.yaw = (self.pose.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
    }

    /// Turns around the cloud, or around the eye in flight, by a pointer movement in points.
    pub fn turn(&mut self, dx: f32, dy: f32) {
        let direction = if self.goal.distance > 0.0 { -1.0 } else { 1.0 };

        self.goal.yaw += direction * dx * TURN_SPEED;
        self.goal.pitch = (self.goal.pitch - dy * TURN_SPEED).clamp(-MAX_PITCH, MAX_PITCH);
    }

    /// Moves closer (positive `amount`) or away. In flight this moves along the view.
    pub fn zoom(&mut self, amount: f32) {
        if self.goal.distance > 0.0 {
            self.goal.distance = (self.goal.distance * (-0.12 * amount).exp()).clamp(0.6, 14.0);
        } else {
            self.fly([0.0, 0.0, amount * 0.15]);
        }
    }

    /// Moves a flying camera along its own right, up and forward axes, in world units.
    pub fn fly(&mut self, step: [f32; 3]) {
        /// How far from the middle the camera may go.
        const LIMIT: f32 = 14.0;
        let view = self.pose.view();
        let pivot = &mut self.goal.pivot;

        *pivot = add(*pivot, view.right, step[0]);
        *pivot = add(*pivot, view.up, step[1]);
        *pivot = add(*pivot, view.forward, step[2]);
        *pivot = pivot.map(|p| p.clamp(-LIMIT, LIMIT));
    }

    /// Lets go of the cloud and flies from where the camera is.
    pub fn enter_flight(&mut self) {
        self.pose.pivot = self.pose.view().eye;
        self.pose.distance = 0.0;
        self.goal = self.pose;
    }

    /// Turns around the cloud again, from about where the camera is.
    pub fn enter_orbit(&mut self) {
        if self.pose.distance > 0.0 {
            return;
        }

        // Keep the eye and the heading, and let the pivot glide from the view to the cloud.
        self.pose.distance = START.distance;
        self.pose.pivot = add(self.pose.pivot, self.pose.view().forward, START.distance);
        self.goal = Pose {
            distance: START.distance,
            pivot: START.pivot,
            ..self.pose
        };
    }

    /// Moves the camera towards its goal and returns its view.
    pub fn update(&mut self, dt: f32) -> View {
        let t = 1.0 - (-SETTLE * dt).exp();
        let follow = |from: f32, to: f32| {
            // Arrive, so that a still camera lets the picture settle.
            if (to - from).abs() < 1e-4 {
                to
            } else {
                from + (to - from) * t
            }
        };

        self.pose = Pose {
            yaw: follow(self.pose.yaw, self.goal.yaw),
            pitch: follow(self.pose.pitch, self.goal.pitch),
            distance: follow(self.pose.distance, self.goal.distance),
            pivot: std::array::from_fn(|i| follow(self.pose.pivot[i], self.goal.pivot[i])),
        };

        self.pose.view()
    }
}

/// `a + b * scale`.
fn add(a: [f32; 3], b: [f32; 3], scale: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + b[i] * scale)
}

/// Tangents of half the horizontal and the vertical field of view for a window of this shape.
///
/// A narrow window (a phone) gets a taller view, so that the cloud still fits its width.
pub fn field_of_view(aspect: f32) -> [f32; 2] {
    /// Narrower windows than this widen the view.
    const MIN_ASPECT: f32 = 1.25;
    let vertical = TAN_HALF_FOV * (MIN_ASPECT / aspect).clamp(1.0, 2.8);

    [vertical * aspect, vertical]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A drag down shows the cloud from above, as if the hand turned it.
    #[test]
    fn a_drag_down_raises_the_orbit() {
        let mut camera = Camera::new();
        let before = camera.update(0.1).eye[1];
        camera.turn(0.0, 100.0);

        assert!(camera.update(0.1).eye[1] > before);
    }

    /// A switch of the mode must not make the picture jump.
    #[test]
    fn mode_switches_keep_the_view() {
        let mut camera = Camera::new();
        camera.turn(130.0, 40.0);
        let before = camera.update(0.1);

        camera.enter_flight();
        let flying = camera.pose.view();
        camera.enter_orbit();
        let orbiting = camera.pose.view();

        for view in [flying, orbiting] {
            for axis in 0..3 {
                assert!((view.eye[axis] - before.eye[axis]).abs() < 1e-4);
                assert!((view.forward[axis] - before.forward[axis]).abs() < 1e-4);
            }
        }
    }
}
