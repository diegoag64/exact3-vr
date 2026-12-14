use super::*;
use exact_game_core::math::{Quat, Vec3};

fn view() -> xr::View {
    xr::View {
        pose: xr::Posef::IDENTITY,
        fov: xr::Fovf {
            angle_left: (-0.5f32).atan(),
            angle_right: 1.5f32.atan(),
            angle_up: 0.75f32.atan(),
            angle_down: (-0.25f32).atan(),
        },
    }
}
const SIZE: Size = Size {
    width: 800,
    height: 800,
};

#[test]
fn asymmetric_rays_hit_edges_independently_of_texture_aspect() {
    let mut eye = view();
    let q = Quat::from_axis_angle(Vec3::Y, 0.65);
    eye.pose.orientation = xr::Quaternionf {
        x: q.x,
        y: q.y,
        z: q.z,
        w: q.w,
    };
    eye.pose.position = xr::Vector3f {
        x: 1.,
        y: 2.,
        z: 3.,
    };
    let camera = camera(eye, SIZE, 0.05).unwrap();
    for (x, y, px, py) in [
        (-0.5, 0.75, 0., 0.),
        (1.5, -0.25, 800., 800.),
        (0., 0., 200., 600.),
    ] {
        let world = Vec3::new(1., 2., 3.) + q.rotate(Vec3::new(x, y, -1.));
        let [u, v, z] = camera.project(world).unwrap();
        assert!((u - px).abs() < 0.001 && (v - py).abs() < 0.001 && (z - 0.05).abs() < 0.00001);
    }
}
#[test]
fn eye_offsets_create_parallax_and_reversed_depth() {
    let mut left = view();
    left.pose.position.x = -0.032;
    let mut right = left;
    right.pose.position.x = 0.032;
    let [l, r] = [left, right].map(|eye| camera(eye, SIZE, 0.05).unwrap());
    let disparity = |d: f32| {
        let p = Vec3::new(0., 0., -d);
        l.project(p).unwrap()[0] - r.project(p).unwrap()[0]
    };
    assert!(disparity(1.) > disparity(2.) && disparity(2.) > 0.);
    assert_eq!(l.project(Vec3::new(0., 0., -0.05)).unwrap()[2], 1.);
    assert!(l.project(Vec3::Z).is_none());
}
#[test]
fn refuses_invalid_projection_and_tracking_data() {
    let mut bad = view();
    bad.fov.angle_up = bad.fov.angle_down;
    assert!(camera(bad, SIZE, 0.05).is_err());
    bad = view();
    bad.pose.orientation.w = f32::NAN;
    assert!(camera(bad, SIZE, 0.05).is_err());
    assert!(camera(view(), SIZE, 0.).is_err());
}

#[test]
fn loss_of_focus_cancels_both_hands_without_losing_the_head() {
    let mut input = XrInput {
        head_tracked: true,
        ..Default::default()
    };
    for hand in &mut input.hands {
        hand.active = true;
        hand.tracked = true;
        hand.trigger = 1.;
        hand.buttons = exact_game_xr::XrButton::Trigger.bit();
    }
    assert_eq!(visible_input(input, true), input);
    let hidden = visible_input(input, false);
    assert!(hidden.head_tracked);
    assert!(hidden
        .hands
        .iter()
        .all(|h| !h.active && !h.tracked && h.trigger == 0. && h.buttons == 0));
}

#[test]
fn preparation_requires_commit_and_propagates_late_failures() {
    let reply = |body| Reply {
        submission: SubmissionId(u64::MAX),
        generation: 1,
        body,
    };
    let committed = || reply(ReplyBody::Committed);
    assert!(prepared(vec![]).is_err());
    assert!(prepared(vec![committed()]).is_ok());
    let lost = reply(ReplyBody::DeviceLost { generation: 2 });
    assert!(prepared(vec![committed(), lost]).is_err());
}

#[test]
fn seeded_focus_loss_without_a_frame() {
    let mut events = Vec::new();
    {
        let mut focus = Focus::new(|value| events.push(value));
        for state in [true, true, false, true] {
            focus.set(state);
        }
        assert_eq!(focus.epoch, 3);
        // No render callback between events. Returning must revoke focus too.
    }
    assert_eq!(events, [false, true, false, true, false]);
}

#[test]
fn uncertain_completion_blocks_reuse_but_reported_errors_do_not() {
    let mut lifecycle = Lifecycle {
        failed: false,
        #[cfg(target_os = "android")]
        activity: None,
    };
    let diagnostics = lifecycle
        .complete(|| Ok(vec!["ERROR: invalid resource".into()]))
        .unwrap();
    assert!(check_messages(diagnostics).is_err());
    assert!(lifecycle.ensure_live().is_ok());
    let failure = lifecycle
        .complete::<()>(|| Err("queue stalled".into()))
        .unwrap_err();
    assert_eq!(failure.to_string(), "queue stalled");
    assert!(lifecycle.ensure_live().is_err());
    assert!(lifecycle
        .complete::<()>(|| panic!("retried failed drain"))
        .is_err());
}

#[test]
fn seeded_frame_timing_epoch() {
    let mut stats = FrameTimings::default();
    let ms = std::time::Duration::from_millis;
    stats.record(ms(12), 11_000_000, 1);
    assert_eq!((stats.frames, stats.over, stats.worst), (1, 1, 12000));
    stats.record(ms(4), 11_000_017, 1);
    assert_eq!((stats.frames, stats.over, stats.worst), (2, 1, 12000));
    stats.record(ms(2), 11_000_000, 3);
    assert_eq!((stats.frames, stats.over, stats.worst), (1, 0, 2000));
    stats.record(ms(12), 13_000_000, 3);
    assert_eq!((stats.frames, stats.over, stats.worst), (1, 0, 12000));
}
