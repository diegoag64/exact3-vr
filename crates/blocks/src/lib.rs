//! A minimal sample renderer shared by the starter and the qualification room.
//! One camera matrix and pixel extent per eye. At most 512 boxes per pair.
#![forbid(unsafe_code)]
mod draw;
mod layout;
pub use draw::{frames, Output};
pub use layout::vertices;
pub const SOURCE: &str = include_str!("scene.wgsl");
use exact_game_core::math::Vec3;
use exact_game_xr::XrPose;

// Six flat-shaded faces, wound outwards. All positions are in metres.
pub fn cube(out: &mut Vec<u8>, pose: XrPose, center: Vec3, extent: Vec3, color: [f32; 3]) {
    let [x, y, z] = [
        Vec3::X * extent.x * 0.5,
        Vec3::Y * extent.y * 0.5,
        Vec3::Z * extent.z * 0.5,
    ];
    for (normal, u, v) in [
        (x, y, z),
        (-x, z, y),
        (y, z, x),
        (-y, x, z),
        (z, x, y),
        (-z, y, x),
    ] {
        let light = 0.42
            + 0.58
                * pose
                    .rotation
                    .rotate(normal.normalize_or_zero())
                    .dot(Vec3::new(-0.4, 0.75, 0.52))
                    .max(0.);
        let p = center + normal;
        for point in [
            p - u - v,
            p + u - v,
            p + u + v,
            p - u - v,
            p + u + v,
            p - u + v,
        ] {
            let world = pose.point(point);
            for value in [
                world.x,
                world.y,
                world.z,
                color[0] * light,
                color[1] * light,
                color[2] * light,
            ] {
                out.extend_from_slice(&value.to_le_bytes());
            }
        }
    }
}
