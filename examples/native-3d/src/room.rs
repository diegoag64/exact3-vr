use exact_game_3d::{Material, Shape, Solids};
use exact_game_core::math::{Pose, Vec3};
use exact_vr_native::{Model, Scene};

pub const CENTRE: Vec3 = Vec3::new(0., 0., -1.5);

pub fn room() -> Result<(Scene, Vec<Model>), String> {
    let mut solids = Solids::new();
    let mut models = Vec::new();
    for (pos, half, rgb) in [
        (CENTRE, Vec3::new(0.17, 0.17, 0.17), [1., 0.21, 0.03]),
        (
            Vec3::new(0., -0.36, -2.),
            Vec3::new(1.35, 0.10, 0.85),
            [0.1, 0.23, 0.4],
        ),
        (
            Vec3::new(-0.65, -0.07, -2.1),
            Vec3::new(0.13, 0.19, 0.13),
            [0.05, 0.7, 0.5],
        ),
        (
            Vec3::new(0.65, -0.07, -2.1),
            Vec3::new(0.13, 0.19, 0.13),
            [0.05, 0.7, 0.5],
        ),
    ] {
        models.push(Model::new(
            Pose {
                translation: pos,
                ..Pose::IDENTITY
            },
            solids.shape(Shape::cuboid(half)),
            solids.material(Material::new(rgb).roughness(0.8)),
        ));
    }
    Ok((Scene::new(solids)?, models))
}

pub fn motion(n: u32) -> f32 {
    (n as f32 * std::f32::consts::TAU / 180.).sin() * 0.14
}
