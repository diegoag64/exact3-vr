//! A tabletop, two landing pads, a striped cube and a ray-operated reset sign.
use super::game::{Board, RESET};
use exact_game_core::math::Vec3;
use exact_game_xr::XrInput;
use exact_vr_blocks::cube;

const INK: [f32; 3] = [0.022, 0.049, 0.096];
const MINT: [f32; 3] = [0.08, 0.9, 0.65];
const GOLD: [f32; 3] = [1., 0.46, 0.06];
const WHITE: [f32; 3] = [0.92, 0.98, 1.];

pub fn draw(out: &mut Vec<u8>, board: Board, input: XrInput) {
    out.clear();
    if !board.ready {
        return;
    }
    let mut block = |x, y, z, w, h, d, rgb| {
        cube(
            out,
            board.anchor,
            Vec3::new(x, y, z),
            Vec3::new(w, h, d),
            rgb,
        )
    };
    block(0., -1.61, 0., 6., 0.02, 6., INK);
    for i in -5..=5 {
        let v = i as f32 * 0.5;
        block(v, -1.595, 0., 0.008, 0.005, 6., [0.08, 0.24, 0.32]);
        block(0., -1.595, v, 6., 0.005, 0.008, [0.08, 0.24, 0.32]);
    }
    for side in [-1., 1.] {
        block(2. * side, -0.3, -1., 0.06, 2.6, 4., [0.06, 0.14, 0.25]);
        for n in 0..6 {
            block(
                1.95 * side,
                -0.3,
                0.4 - n as f32 * 0.56,
                0.05,
                2.6,
                0.04,
                INK,
            );
        }
        block(1.19 * side, -0.3, -2.36, 0.08, 2.6, 0.06, MINT);
        block(0.46 * side, -0.96, -0.5, 0.06, 1.28, 0.38, INK);
        block(
            0.16 * side,
            -0.307,
            -0.46,
            0.218,
            0.01,
            0.20,
            if side > 0. { GOLD } else { MINT },
        );
        block(0.16 * side, -0.301, -0.46, 0.202, 0.006, 0.185, INK);
    }
    block(0., -0.3, -2.45, 4., 2.6, 0.1, [0.09, 0.18, 0.32]);
    block(0., 0.99, -0.5, 4., 0.06, 4., INK);
    block(0., -0.35, -0.49, 1.12, 0.074, 0.51, [0.18, 0.34, 0.47]);
    block(0., -0.37, -0.23, 1.12, 0.014, 0.014, MINT);
    let hot = input
        .hands
        .iter()
        .any(|c| c.active && c.tracked && board.panel().hit(c.aim).is_some());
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
    let mut pose = board.anchor;
    pose.position = board.position;
    cube(
        out,
        pose,
        Vec3::ZERO,
        Vec3::new(0.116, 0.116, 0.116),
        if board.owner.is_some() { MINT } else { GOLD },
    );
    cube(out, pose, Vec3::ZERO, Vec3::new(0.118, 0.016, 0.118), WHITE);
    for (i, c) in input.hands.iter().enumerate() {
        if !c.active || !c.tracked {
            continue;
        }
        let tint = if i == 0 {
            [0.08, 0.55, 1.]
        } else {
            [1., 0.18, 0.3]
        };
        cube(out, c.grip, Vec3::ZERO, Vec3::new(0.05, 0.07, 0.11), tint);
        let length = board.panel().hit(c.aim).map_or(0.28, |(d, _)| d);
        cube(
            out,
            c.aim,
            Vec3::new(0., 0., -length * 0.5),
            Vec3::new(0.004, 0.004, length),
            tint,
        );
    }
}
