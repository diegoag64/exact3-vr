use super::*;

#[test]
fn separate_eyes_reuse_their_own_targets() {
    let camera = EyeCamera::frustum(
        exact_game_core::math::Pose::IDENTITY,
        [-1., 1., -1., 1.],
        0.035,
        [640, 640],
    )
    .unwrap();
    for first in [true, false] {
        let pair = frames(ShaderKey([0; 32]), [camera; 2], &[], first, Output::Shared);
        for (eye, frame) in pair.iter().enumerate() {
            assert_eq!(
                frame
                    .commands
                    .iter()
                    .filter(|c| matches!(c, CreateTexture(..)))
                    .count(),
                if first { 2 } else { 0 }
            );
            assert!(
                matches!(frame.commands.last(),Some(Present{target:PresentTarget::SharedTexture(t)}) if t.index==eye as u32 * 3)
            );
        }
    }
}
