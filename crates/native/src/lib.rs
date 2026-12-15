//! Adapt predicted OpenXR views to the native perspective lens.
#![forbid(unsafe_code)]
#![cfg(any(windows, target_os = "linux", target_os = "android"))]
use exact_game_core::{math::Vec2, Camera, Lens};
use exact_game_quest_vulkan::EyeCamera;
mod scene;
pub use scene::{bake_frames, bake_variant, shader_source, Assets, Model, Output, Rigid, Scene};

#[derive(Clone, Copy)]
pub struct Projection {
    pub camera: Camera,
    /// Intermediate shared texture. OpenXR keeps its full image.
    pub pixels: [u32; 2],
}

impl Projection {
    /// Preserve vertical span and optical centre. Round width outwards so
    /// no edge is clipped. Search a few adjacent scanlines to reduce error.
    pub fn fit(eye: EyeCamera) -> Result<Self, String> {
        let (pose, [l, r, b, t], near) = eye.frustum_parts();
        let [w, h] = eye.size();
        let ratio = (r - l) / (t - b);
        let shift = Vec2::new(-(r + l) / (r - l), -(t + b) / (t - b));
        let fov = 2. * ((t - b) * 0.5).atan();
        if !ratio.is_finite()
            || ratio <= 0.
            || !(0. < fov && fov < std::f32::consts::PI)
            || !shift.x.is_finite()
            || !shift.y.is_finite()
        {
            return Err("invalid angular span".into());
        }
        let top = h.min((w as f32 / ratio).floor() as u32);
        // Rounding scales the slopes around the optical axis. Only a
        // symmetric lens places that axis half a viewport from both edges.
        let farthest = w as f32 * (0.5 + 0.5 * shift.x.abs());
        let mut best = None;
        let mut error = f32::INFINITY;
        for height in (top.saturating_sub(7).max(1)..=top).rev() {
            let exact = height as f32 * ratio;
            let width = exact.ceil() as u32;
            if width == 0 || width > w {
                continue;
            }
            let drift = (1. - exact / width as f32).abs() * farthest;
            if drift < error {
                best = Some([width, height]);
                error = drift;
                if drift <= 0.1 {
                    break;
                }
            }
        }
        let pixels = best
            .filter(|_| error <= 0.5)
            .ok_or("cannot represent the frustum within half a pixel")?;
        Ok(Self {
            camera: Camera::new(pose, Lens::perspective(fov, near).with_shift(shift)),
            pixels,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use exact_game_core::math::{tan, Pose, Quat, Vec3};
    use exact_game_render_core::ViewMath;
    #[test]
    fn runtime_eye_edges_project_within_half_a_pixel() {
        // Signed Quest 3 angles from standalone and VirtualDesktopXR.
        for pixels in [[1680, 1760], [2112, 2304]] {
            for [l, r] in [[-0.94247776, 0.6981317], [-0.6981317, 0.94247776]] {
                for yaw in [0., 0.35] {
                    let pose = Pose {
                        translation: Vec3::new(-0.03, 1.6, 0.2),
                        rotation: Quat::from_axis_angle(Vec3::Y, yaw),
                        ..Pose::IDENTITY
                    };
                    let slopes = [l, r, -0.9599311, 0.7679449].map(tan);
                    let eye = EyeCamera::frustum(pose, slopes, 0.04, pixels).unwrap();
                    let fit = Projection::fit(eye).unwrap();
                    let native = ViewMath::of(&fit.camera, fit.pixels);
                    let [left, right, bottom, top] = slopes;
                    for x in [left, 0., right] {
                        for y in [bottom, 0., top] {
                            let p = pose.translation + pose.rotation.rotate(Vec3::new(x, y, -1.));
                            let expected = eye.project(p).unwrap();
                            let got = native.project(p).unwrap();
                            for i in 0..2 {
                                assert!(
                                    (got[i] * pixels[i] as f32 / fit.pixels[i] as f32
                                        - expected[i])
                                        .abs()
                                        < 0.5
                                );
                            }
                            assert!((got[2] - expected[2]).abs() < 1e-5);
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn asymmetric_limit_applies_to_the_farther_edge() {
        // At 1680 square the centred estimate is 0.462 px, but the
        // farther edge moves by 0.601 px. Mirror to cover either eye.
        for [left, right] in [[-1.3, 0.6989], [-0.6989, 1.3]] {
            let eye =
                EyeCamera::frustum(Pose::IDENTITY, [left, right, -1., 1.], 0.04, [1680, 1760])
                    .unwrap();
            assert!(Projection::fit(eye).is_err());
        }
        let centred = EyeCamera::frustum(
            Pose::IDENTITY,
            [-0.99945, 0.99945, -1., 1.],
            0.04,
            [1680, 1760],
        )
        .unwrap();
        assert!(Projection::fit(centred).is_ok());
    }
    #[test]
    fn refuses_unrepresentable_aspect() {
        let eye = EyeCamera::frustum(
            Pose::IDENTITY,
            [-100., 100., -0.001, 0.001],
            0.04,
            [640, 480],
        )
        .unwrap();
        assert!(Projection::fit(eye).is_err());
    }
}
