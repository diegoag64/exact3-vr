//! A throwing lane built from one unit box and a fixed set of lit materials.
use super::game::{Board, RESET, TARGET};
use exact_game_3d::{Material, MaterialId, Shape, ShapeId, Solids};
use exact_game_core::math::{Pose, Vec3};
use exact_game_xr::{XrInput, XrPose};
use exact_vr_interaction::ray_hit;
use exact_vr_native::{Model, Scene};

const INK: usize = 0;
const TEAL: usize = 1;
const MINT: usize = 2;
const GOLD: usize = 3;
const WHITE: usize = 4;
const BLUE: usize = 5;
const CORAL: usize = 6;

pub struct Lane {
    pub scene: Scene,
    shape: ShapeId,
    materials: [MaterialId; 7],
    pub models: Vec<Model>,
}

impl Lane {
    pub fn new() -> Result<Self, String> {
        let mut solids = Solids::new();
        let shape = solids.shape(Shape::cuboid(Vec3::ONE * 0.5));
        let materials = [
            [0.018, 0.033, 0.09],
            [0.05, 0.22, 0.32],
            [0.05, 0.9, 0.62],
            [1., 0.35, 0.018],
            [0.92, 0.97, 1.],
            [0.1, 0.44, 1.],
            [1., 0.06, 0.18],
        ]
        .map(|rgb| solids.material(Material::new(rgb).roughness(0.76)));
        Ok(Self {
            scene: Scene::new(solids)?,
            shape,
            materials,
            models: Vec::new(),
        })
    }
    fn cube(&mut self, pose: XrPose, offset: Vec3, scale: Vec3, tint: usize) {
        self.models.push(Model::new(
            Pose {
                translation: pose.point(offset),
                rotation: pose.rotation,
                scale,
            },
            self.shape,
            self.materials[tint],
        ));
    }
    pub fn draw(&mut self, board: Board, input: XrInput) {
        self.models.clear();
        let mut block = |x, y, z, w, h, d, color| {
            self.cube(board.anchor, Vec3::new(x, y, z), Vec3::new(w, h, d), color)
        };
        block(0., -1.62, 0., 8., 0.04, 8., INK);
        block(0., 0., -3., 8., 4., 0.15, INK);
        for i in -6..=6 {
            block(i as f32 * 0.48, 0., -2.89, 0.04, 3.9, 0.05, TEAL);
        }
        block(0., -0.37, -0.84, 1.35, 0.12, 1.28, TEAL);
        block(0., -0.36, -0.19, 1.35, 0.012, 0.02, MINT);
        for side in [-1., 1.] {
            block(0.58 * side, -1., -0.83, 0.1, 1.2, 1.08, INK);
            block(0.66 * side, -0.29, -0.84, 0.035, 0.05, 1.28, MINT);
            block(1.6 * side, 0., -0.8, 0.1, 4., 4.2, TEAL);
            for i in 0..6 {
                block(
                    1.53 * side,
                    0.,
                    0.85 - i as f32 * 0.61,
                    0.04,
                    3.6,
                    0.042,
                    if i % 2 == 0 { MINT } else { BLUE },
                );
            }
            for i in 0..4 {
                block(
                    TARGET.x + side * 0.16,
                    -0.304,
                    -0.38 - i as f32 * 0.115,
                    0.012,
                    0.008,
                    0.057,
                    WHITE,
                );
            }
        }
        let hit = board.scene == 3;
        for (i, width) in [0.38, 0.32, 0.25, 0.18, 0.11].into_iter().enumerate() {
            block(
                TARGET.x,
                -0.309 + i as f32 * 0.002,
                TARGET.z,
                width,
                0.002,
                width,
                if i % 2 != 0 {
                    INK
                } else if hit {
                    MINT
                } else {
                    GOLD
                },
            );
        }
        let hot = input
            .hands
            .iter()
            .any(|c| ray_hit(c, [((), board.panel())], 3.).is_some());
        let accent = if hot { GOLD } else { MINT };
        block(RESET.x, RESET.y, RESET.z - 0.02, 0.44, 0.15, 0.035, accent);
        block(RESET.x, RESET.y, RESET.z, 0.428, 0.138, 0.009, INK);
        for (letter, rows) in [
            [6, 5, 6, 5, 5],
            [7, 4, 6, 4, 7],
            [7, 4, 7, 1, 7],
            [7, 4, 6, 4, 7],
            [7, 2, 2, 2, 2],
        ]
        .iter()
        .enumerate()
        {
            for (y, row) in rows.iter().enumerate() {
                for x in 0..3 {
                    if row & (4 >> x) != 0 {
                        block(
                            (letter as f32 * 4. + x as f32 - 9.) * 0.018,
                            RESET.y + (2. - y as f32) * 0.018,
                            RESET.z + 0.008,
                            0.017,
                            0.017,
                            0.006,
                            WHITE,
                        );
                    }
                }
            }
        }

        let cube = board.object;
        self.cube(
            cube,
            Vec3::ZERO,
            Vec3::ONE * 0.116,
            if board.owner.is_some() { MINT } else { GOLD },
        );
        for dy in [-0.028, 0.028] {
            self.cube(cube, Vec3::Y * dy, Vec3::new(0.118, 0.009, 0.118), WHITE);
        }
        for (i, c) in input.hands.iter().enumerate() {
            if !c.active || !c.tracked {
                continue;
            }
            let tint = if i == 0 { BLUE } else { CORAL };
            self.cube(c.grip, Vec3::ZERO, Vec3::new(0.048, 0.072, 0.096), tint);
            let length = ray_hit(c, [((), board.panel())], 3.).map_or(0.22, |h| h.distance);
            self.cube(
                c.aim,
                Vec3::Z * (-length * 0.5),
                Vec3::new(0.004, 0.004, length),
                tint,
            );
        }
    }
}
