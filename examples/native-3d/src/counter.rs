//! A small prep counter for stressing the native renderer without a game dependency.
use crate::fixture::{assets, at};
use exact_game_3d::{Material, Shape, ShapeId, Solids};
use exact_game_core::math::{Vec2, Vec3};
use exact_game_quest_vulkan::{
    gpu::SampleCount,
    input::{Panel, XrPose},
};
use exact_vr_native::{Model, Rigid, Scene};

const X: f32 = 0.31;
const Y: f32 = 0.075;
const Z: f32 = -0.93;
fn ticket() -> Panel {
    Panel {
        pose: XrPose {
            position: Vec3::new(X, Y, Z),
            ..Default::default()
        },
        size: Vec2::new(0.39, 0.148),
    }
}
#[derive(Default)]
pub struct Ticket {
    pressed: bool,
    pub ready: bool,
}
impl Ticket {
    fn update(&mut self, aim: XrPose, pressed: bool) {
        if pressed && !self.pressed && ticket().hit(aim).is_some() {
            self.ready = true;
        }
        self.pressed = pressed;
    }
    pub fn script(&mut self, n: u32) {
        let x = if n < 45 { X - 0.26 } else { X };
        self.update(
            XrPose {
                position: Vec3::new(x, Y, -0.32),
                ..Default::default()
            },
            (30..60).contains(&n) || n == 90,
        );
    }
}

struct Set {
    solids: Solids,
    cube: ShapeId,
    models: Vec<Model>,
}
type V = [f32; 3];
const INK: V = [0.014, 0.043, 0.06];
const WOOD: V = [0.63, 0.31, 0.12];
const CREAM: V = [1., 0.87, 0.58];
const RED: V = [0.96, 0.086, 0.039];
const MINT: V = [0.08, 0.85, 0.47];
impl Set {
    fn item(&mut self, p: V, shape: Shape, rgb: V) {
        self.models.push(Model::new(
            at(p[0], p[1], p[2]),
            self.solids.shape(shape),
            self.solids.material(Material::new(rgb).roughness(0.72)),
        ));
    }
    fn block(&mut self, p: V, h: V, rgb: V) {
        let mut pose = at(p[0], p[1], p[2]);
        pose.scale = Vec3::new(h[0], h[1], h[2]);
        self.models.push(Model::new(
            pose,
            self.cube,
            self.solids.material(Material::new(rgb).roughness(0.72)),
        ));
    }
    fn disk(&mut self, p: V, r: f32, h: f32, rgb: V) {
        self.item(p, Shape::cylinder(r, h, 32), rgb);
    }
    fn sign(&mut self, ready: bool) {
        let face = if ready { MINT } else { CREAM };
        self.block([X, Y, Z - 0.009], [0.195, 0.074, 0.008], face);
        // PREP / DONE. The panel and its hit area share the same plane.
        let letters = if ready {
            [
                [6, 5, 5, 5, 6],
                [7, 5, 5, 5, 7],
                [5, 7, 7, 7, 5],
                [7, 4, 6, 4, 7],
            ]
        } else {
            [
                [7, 5, 7, 4, 4],
                [6, 5, 6, 5, 5],
                [7, 4, 6, 4, 7],
                [7, 5, 7, 4, 4],
            ]
        };
        for (i, letter) in letters.iter().enumerate() {
            for (row, bits) in letter.iter().enumerate() {
                for col in 0..3 {
                    if bits & (4 >> col) != 0 {
                        let x = (4 * i + col) as f32 - 7.;
                        self.block(
                            [X + 0.019 * x, Y + 0.019 * (2. - row as f32), Z],
                            [0.0096, 0.0096, 0.001],
                            INK,
                        );
                    }
                }
            }
        }
    }
}
pub fn build(samples: SampleCount) -> Result<(Scene, [Vec<Model>; 2]), String> {
    let mut solids = Solids::new();
    let mut s = Set {
        cube: solids.shape(Shape::cuboid(Vec3::ONE)),
        solids,
        models: Vec::new(),
    };
    s.block([0., -0.335, -0.88], [1.7, 0.06, 0.65], WOOD);
    s.block([0., -0.53, -0.9], [1.68, 0.14, 0.64], INK);
    s.block([0., 0.335, -1.35], [1.2, 0.022, 0.15], WOOD);
    s.block([0., 0.302, -1.35], [1.2, 0.012, 0.14], INK);
    s.block([X, Y, Z - 0.034], [0.21, 0.089, 0.018], INK);
    for dx in [-0.145, 0.145] {
        s.block([X + dx, 0.266, Z - 0.04], [0.009, 0.11, 0.012], INK);
        s.block([X + dx, 0.325, -1.09], [0.009, 0.012, 0.17], INK);
    }
    // Enamel pot and hob.
    s.block([-0.22, -0.259, -1.04], [0.23, 0.016, 0.205], INK);
    s.disk([-0.22, -0.232, -1.04], 0.165, 0.011, RED);
    s.disk([-0.22, -0.13, -1.04], 0.148, 0.093, [0.95, 0.25, 0.035]);
    s.disk([-0.22, -0.036, -1.04], 0.153, 0.009, CREAM);
    s.disk([-0.22, -0.016, -1.04], 0.139, 0.014, RED);
    s.disk([-0.22, 0.012, -1.04], 0.038, 0.018, INK);
    for x in [-0.391, -0.049] {
        s.block([x, -0.078, -1.04], [0.038, 0.016, 0.04], INK);
    }
    s.block(
        [0.24, -0.261, -0.75],
        [0.211, 0.014, 0.139],
        [0.96, 0.63, 0.32],
    );
    for (x, z, r) in [
        (0.16, -0.79, 0.064),
        (0.27, -0.74, 0.051),
        (0.35, -0.79, 0.043),
    ] {
        s.item([x, r - 0.247, z], Shape::sphere(r, 24), RED);
        s.disk([x, 2. * r - 0.249, z], r * 0.39, 0.005, MINT);
    }
    // Keep the shared cube batch front to back where it matters most.
    // Depth can reject covered tiles and wall fragments before shading.
    for i in -7..=7 {
        for j in -2..=3 {
            let tile = if (i + 2 * j) % 3 == 0 {
                [0.035, 0.31, 0.31]
            } else {
                [0.029, 0.26, 0.28]
            };
            s.block(
                [i as f32 * 0.178, j as f32 * 0.16, -1.5],
                [0.087, 0.078, 0.008],
                tile,
            );
        }
    }
    s.block([0., 0., -1.53], [2.8, 1.5, 0.02], [0.39, 0.64, 0.65]);
    let base = s.models.len();
    s.sign(false);
    let prep = s.models.clone();
    s.models.truncate(base);
    s.sign(true);
    let mut scene = Scene::with_assets(s.solids, samples, assets())?;
    let tins = [
        (-0.61, -0.275, -1.16),
        (-0.83, -0.275, -1.22),
        (0.74, -0.275, -1.29),
        (-0.63, 0.357, -1.34),
        (-0.404, 0.357, -1.33),
        (-0.178, 0.357, -1.34),
        (0.63, 0.357, -1.32),
    ];
    scene.place(&tins.map(|(x, y, z)| Rigid::named("tin.glb", at(x, y, z))))?;
    Ok((scene, [prep, s.models]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crossing_the_sign_while_pressed_requires_a_release() {
        let mut ticket = Ticket::default();
        for n in 0..90 {
            ticket.script(n);
            assert!(!ticket.ready);
        }
        ticket.script(90);
        assert!(ticket.ready);
    }

    #[test]
    fn boxes_batch_in_both_eyes_without_losing_ticket_or_shadow_instances() {
        use exact_game_quest_vulkan::{gpu::Command, EyeCamera};
        use exact_vr_native::Output;
        let eyes = [-0.032, 0.032].map(|x| {
            EyeCamera::frustum(at(x, 0., 0.), [-1., 1., -1., 1.], 0.04, [640, 480]).unwrap()
        });
        for samples in [SampleCount::One, SampleCount::Two] {
            let (mut scene, models) = build(samples).unwrap();
            scene.record_pass_names();
            for (state, expected) in models.iter().zip([177, 182]) {
                let frames = scene.frames(eyes, state, Output::Shared).unwrap();
                assert_eq!(scene.verified_samples(), Some(samples));
                for (eye, frame) in frames.iter().enumerate() {
                    assert_eq!(
                        scene.pass_names().unwrap()[eye],
                        ["sun.0", "post.scene", "post_fragment_6"]
                    );
                    let mut passes = Vec::new();
                    for cmd in &frame.commands {
                        match cmd {
                            Command::BeginRenderPass(p) => passes.push((p.pass, 0, 0)),
                            Command::Draw(_, instances) | Command::DrawIndexed(_, _, instances) => {
                                let (_, draws, count) = passes.last_mut().unwrap();
                                *draws += 1;
                                *count += instances.end - instances.start;
                            }
                            _ => {}
                        }
                    }
                    // Each tin contributes three mesh parts. Boxes share one draw per pass.
                    assert_eq!(passes, [(0, 15, expected), (1, 15, expected), (2, 1, 1)]);
                }
            }
        }
    }
}
