use super::{nearest_socket, Grab, XrController};
use exact_game_core::{
    math::{Vec2, Vec3},
    Data,
};
use exact_game_xr::{Panel, XrPose};

/// Local rigid transform captured once on a successful grip. Keep this in
/// rollback state. Recompute the world pose from the current hand each tick.
#[derive(Clone, Copy, Debug, Default, Data)]
pub struct Attachment(XrPose);
impl Attachment {
    pub fn capture(hand: XrPose, object: XrPose) -> Self {
        let inv = hand.rotation.inverse();
        Self(XrPose {
            position: inv.rotate(object.position - hand.position),
            rotation: inv * object.rotation,
        })
    }
    pub fn resolve(self, hand: XrPose) -> XrPose {
        XrPose {
            position: hand.point(self.0.position),
            rotation: hand.rotation * self.0.rotation,
        }
    }
}

/// Filter the object's centre displacement in metres per fixed simulation tick.
/// Include the last tracked pose on release. Discard the entire sample history
/// on cancellation, recenter or tracking loss.
#[derive(Clone, Copy, Debug, Default, Data)]
pub struct Throw {
    previous: Vec3,
    delta: Vec3,
}
impl Throw {
    pub fn start(position: Vec3) -> Self {
        Self {
            previous: position,
            delta: Vec3::ZERO,
        }
    }
    pub fn sample(&mut self, position: Vec3) {
        self.delta = (self.delta + (position - self.previous)) * 0.5;
        self.previous = position;
    }
    /// Consume the sample history once. Speed is capped in metres per second.
    pub fn finish(&mut self, decision: Grab, ticks_per_second: u32, max_speed: f32) -> Vec3 {
        let velocity = std::mem::take(self).delta * ticks_per_second as f32;
        let speed = velocity.length();
        if decision != Grab::Release
            || !max_speed.is_finite()
            || max_speed <= 0.
            || !speed.is_finite()
            || speed == 0.
        {
            return Vec3::ZERO;
        }
        velocity * (max_speed / speed).min(1.)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RayHit<T> {
    pub target: T,
    pub uv: Vec2,
    pub distance: f32,
}
/// Use the same nearest hit for hover and activation. Activate only on the
/// trigger edge supplied by the simulation. Feed panels in stable tie order.
pub fn ray_hit<T>(
    hand: &XrController,
    panels: impl IntoIterator<Item = (T, Panel)>,
    reach: f32,
) -> Option<RayHit<T>> {
    if !hand.active || !hand.tracked {
        return None;
    }
    nearest_socket(
        panels.into_iter().filter_map(|(target, panel)| {
            let (distance, uv) = panel.hit(hand.aim)?;
            Some((
                RayHit {
                    target,
                    uv,
                    distance,
                },
                distance,
            ))
        }),
        reach,
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    use exact_game_core::math::Quat;
    #[test]
    fn preserve_offset_and_rotation() {
        let hand = XrPose {
            position: Vec3::Y,
            rotation: Quat::from_axis_angle(Vec3::Y, 1.1),
        };
        let object = XrPose {
            position: Vec3::new(0.1, 1., 0.15),
            rotation: Quat::from_axis_angle(Vec3::X, 0.5),
        };
        let a = Attachment::capture(hand, object);
        let same = a.resolve(hand);
        assert!((same.position - object.position).length() < 1e-5);
        assert!((same.forward() - object.forward()).length() < 1e-5);
        let moved = a.resolve(XrPose::default());
        assert!((hand.point(moved.position) - object.position).length() < 1e-5);
        assert!((hand.rotation.rotate(moved.up()) - object.up()).length() < 1e-5);
    }
    #[test]
    fn throw_is_bounded_cancelled_and_consumed() {
        let mut t = Throw::start(Vec3::Y);
        t.sample(Vec3::Y + Vec3::X * 0.125);
        let mut clean = t;
        assert_eq!(clean.finish(Grab::Release, 120, 10.), Vec3::X * 7.5);
        let mut cancelled = t;
        assert_eq!(cancelled.finish(Grab::Cancel, 120, 4.), Vec3::ZERO);
        assert_eq!(cancelled.finish(Grab::Release, 120, 4.), Vec3::ZERO);
        assert_eq!(t.finish(Grab::Release, 120, 3.), Vec3::X * 3.);
        assert_eq!(t.finish(Grab::Release, 120, 3.), Vec3::ZERO);
    }
    #[test]
    fn panel_ray_obeys_tracking_depth_range_and_ties() {
        let panel = |z| Panel {
            pose: XrPose {
                position: Vec3::Z * z,
                ..Default::default()
            },
            size: Vec2::new(1., 1.),
        };
        let inputs = [
            (0, panel(1.)),
            (1, panel(-2.)),
            (2, panel(-1.)),
            (3, panel(-1.)),
        ];
        let mut c = XrController {
            active: true,
            tracked: true,
            ..Default::default()
        };
        assert_eq!(
            ray_hit(&c, inputs, 2.),
            Some(RayHit {
                target: 2,
                distance: 1.,
                uv: Vec2::new(0.5, 0.5)
            })
        );
        assert_eq!(ray_hit(&c, inputs, 0.9), None);
        c.tracked = false;
        assert_eq!(ray_hit(&c, inputs, 2.), None);
    }
}
