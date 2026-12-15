#[cfg(any(windows, test))]
use exact_game_3d::{AlphaMode, Material, Shape, Solids};
use exact_game_core::math::{Pose, Vec3};
#[cfg(any(windows, test))]
use exact_game_quest_vulkan::gpu::SampleCount;
use exact_vr_native::Assets;
#[cfg(any(windows, test))]
use exact_vr_native::{Model, Rigid, Scene};

pub fn assets() -> Assets<'static> {
    Assets {
        catalogue: include_bytes!(concat!(env!("OUT_DIR"), "/catalogue")),
        records: include!(concat!(env!("OUT_DIR"), "/records.rs")),
        groups: &["start"],
    }
}
pub fn at(x: f32, y: f32, z: f32) -> Pose {
    Pose {
        translation: Vec3::new(x, y, z),
        ..Pose::IDENTITY
    }
}
#[cfg(any(windows, test))]
pub fn display(samples: SampleCount) -> Result<(Scene, Vec<Model>), String> {
    let mut solids = Solids::new();
    let mut models = vec![];
    for (pose, size, material) in [
        (
            at(0., -0.195, -0.85),
            Vec3::new(0.9, 0.025, 0.55),
            Material::new([0.55, 0.39, 0.25]),
        ),
        (
            at(0., 0.15, -1.39),
            Vec3::new(1.1, 0.8, 0.02),
            Material::new([0.06, 0.25, 0.28]),
        ),
        (at(0.235, -0.05, -0.68), Vec3::new(0.14, 0.12, 0.003), {
            let mut m = Material::new([0.04, 0.55, 0.91]).alpha(AlphaMode::Blended);
            m.base[3] = 0.42;
            m
        }),
    ] {
        models.push(Model::new(
            pose,
            solids.shape(Shape::cuboid(size)),
            solids.material(material),
        ));
    }
    let mut scene = Scene::with_assets(solids, samples, assets())?;
    scene.place(&[-0.225, 0., 0.25].map(|x| Rigid::named("tin.glb", at(x, -0.17, -0.82))))?;
    Ok((scene, models))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn check_stereo_attachments_before_submission() {
        use exact_game_quest_vulkan::EyeCamera;
        use exact_vr_native::Output;
        for samples in [SampleCount::One, SampleCount::Two, SampleCount::Four] {
            for output in [Output::Shared, Output::Readback] {
                let (mut scene, models) = display(samples).unwrap();
                let eyes = [-0.032, 0.032].map(|x| {
                    EyeCamera::frustum(at(x, 0., 0.), [-1., 1., -1., 1.], 0.04, [256, 256]).unwrap()
                });
                // Scene checks colour, depth and the resolve in each eye's commands.
                assert_eq!(scene.verified_samples(), None);
                scene.frames(eyes, &models, output).unwrap();
                assert_eq!(scene.verified_samples(), Some(samples));
            }
        }
    }

    #[test]
    fn missing_texture_is_refused() {
        let mut a = assets();
        a.records = &a.records[..a.records.len() - 1];
        assert!(
            matches!(Scene::with_assets(Solids::new(),SampleCount::One,a),Err(e) if e.contains("missing model record"))
        );
    }
    #[test]
    fn missing_model_is_refused() {
        let (mut scene, _) = display(SampleCount::One).unwrap();
        assert!(scene
            .place(&[Rigid::named("absent.glb", Pose::IDENTITY)])
            .is_err());
    }
}
