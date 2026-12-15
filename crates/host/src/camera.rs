use exact_game_core::math::Vec3;

/// An asymmetric eye projection in Exact's column-major, reversed-depth convention.
#[derive(Clone, Copy, Debug)]
pub struct EyeCamera {
    matrix: [f32; 16],
    pixels: [u32; 2],
    pose: exact_game_core::math::Pose,
    slopes: [f32; 4],
    near: f32,
}
impl EyeCamera {
    /// Perspective from signed plane slopes [left, right, down, up] at unit
    /// distance. The optical center and angular aspect come from the lens,
    /// independently of the texture size. Depth is near / distance.
    pub fn frustum(
        pose: exact_game_core::math::Pose,
        slopes: [f32; 4],
        near: f32,
        pixels: [u32; 2],
    ) -> Option<Self> {
        let [l, r, b, t] = slopes;
        let q = pose.rotation;
        if pixels.contains(&0)
            || !near.is_finite()
            || near <= 0.0
            || !slopes.iter().all(|s| s.is_finite())
            || l >= r
            || b >= t
            || !q.dot(q).is_finite()
            || (q.dot(q) - 1.0).abs() >= 0.01
        {
            return None;
        }
        let q = q.normalize();
        let w = -q.rotate(Vec3::Z);
        let x = (q.rotate(Vec3::X) * 2.0 - w * (r + l)) / (r - l);
        let y = (q.rotate(Vec3::Y) * 2.0 - w * (t + b)) / (t - b);
        let p = pose.translation;
        let matrix = [
            x.x,
            y.x,
            0.,
            w.x,
            x.y,
            y.y,
            0.,
            w.y,
            x.z,
            y.z,
            0.,
            w.z,
            -x.dot(p),
            -y.dot(p),
            near,
            -w.dot(p),
        ];
        matrix.iter().all(|v| v.is_finite()).then_some(Self {
            matrix,
            pixels,
            pose: exact_game_core::math::Pose {
                rotation: q,
                ..pose
            },
            slopes,
            near,
        })
    }

    /// Predicted pose, signed plane slopes and near distance used for rendering.
    pub fn frustum_parts(&self) -> (exact_game_core::math::Pose, [f32; 4], f32) {
        (self.pose, self.slopes, self.near)
    }

    pub fn size(&self) -> [u32; 2] {
        self.pixels
    }
    pub fn matrix(&self) -> &[f32; 16] {
        &self.matrix
    }
    /// Top-left pixel coordinates and reversed depth. Reject points behind the eye.
    pub fn project(&self, world: Vec3) -> Option<[f32; 3]> {
        let m = &self.matrix;
        let clip = |i: usize| m[i] * world.x + m[i + 4] * world.y + m[i + 8] * world.z + m[i + 12];
        let w = clip(3);
        if w <= 0.0 {
            return None;
        }
        let p = [
            (clip(0) / w * 0.5 + 0.5) * self.pixels[0] as f32,
            (0.5 - clip(1) / w * 0.5) * self.pixels[1] as f32,
            clip(2) / w,
        ];
        p.iter().all(|v| v.is_finite()).then_some(p)
    }
}
