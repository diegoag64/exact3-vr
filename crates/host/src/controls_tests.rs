use super::*;

#[test]
fn frame_dpad_reports_independent_edges_after_focus_loss() {
    let mut gate = ready();
    let mut hand = held();
    let mut mask = 0;
    for (key, _, button) in FRAME_DPAD {
        assert_eq!(
            key,
            match button {
                XrButton::DpadUp => "dpad_up",
                XrButton::DpadDown => "dpad_down",
                XrButton::DpadLeft => "dpad_left",
                XrButton::DpadRight => "dpad_right",
                _ => panic!("D-pad alias"),
            }
        );
        let bit = button.bit();
        assert_eq!(mask & bit, 0);
        mask |= bit;
        hand.buttons = bit;
        gate.filter(0, &mut hand, u32::MAX);
        assert_eq!(hand.buttons, bit);
    }
    assert_eq!(mask, 0b1111 << 6);
    gate.interrupt();
    hand.buttons = XrButton::DpadLeft.bit();
    gate.filter(0, &mut hand, mask);
    assert_eq!(hand.buttons, 0);
    hand.buttons = XrButton::DpadLeft.bit() | XrButton::DpadUp.bit();
    gate.filter(0, &mut hand, mask);
    assert_eq!(hand.buttons, XrButton::DpadUp.bit());
    hand.buttons = 0;
    gate.filter(0, &mut hand, mask);
    hand.buttons = mask;
    gate.filter(0, &mut hand, mask);
    assert_eq!(hand.buttons, mask);
}

#[test]
fn frame_normal_pull_releases_and_requires_rearming_after_focus_loss() {
    let profiles = super::super::frame::FrameControllers::default();
    let view = profiles.clone();
    profiles.update(1, super::super::frame::FRAME_PROFILE);
    assert_eq!(view.active(), [false, true]);
    let mut trigger = FramePress::default();
    let mut gate = ready();
    let mut sample = |v: f32, focus_lost: bool| {
        if focus_lost {
            gate.interrupt();
        }
        let mut hand = XrController {
            trigger: v,
            buttons: 0,
            ..held()
        };
        let mut observed = 0;
        trigger.sample(
            view.active()[1],
            XrButton::Trigger,
            Some(v),
            &mut hand,
            &mut observed,
        );
        gate.filter(1, &mut hand, observed);
        hand.buttons & XrButton::Trigger.bit() != 0
    };
    assert!(!sample(0.2, false));
    assert!(sample(0.25, false));
    assert!(sample(0.15, false));
    assert!(!sample(0.1, false));
    assert!(!sample(0.6, true));
    assert!(!sample(0.35, false));
    assert!(!sample(0.0, false));
    assert!(sample(0.5, false));
    profiles.update(1, "/interaction_profiles/oculus/touch_controller");
    assert!(!sample(0.8, false));
}

fn held() -> XrController {
    XrController {
        active: true,
        tracked: true,
        trigger: 1.,
        squeeze: 1.,
        buttons: XrButton::Trigger.bit() | XrButton::Squeeze.bit(),
        ..Default::default()
    }
}

fn ready() -> Buttons {
    let mut gate = Buttons::default();
    for i in 0..2 {
        let mut neutral = XrController {
            active: true,
            tracked: true,
            ..Default::default()
        };
        gate.filter(i, &mut neutral, u32::MAX);
    }
    gate
}

#[test]
fn held_at_launch_requires_an_observed_release() {
    let mut gate = Buttons::default();
    let mut sample = held();
    gate.filter(0, &mut sample, u32::MAX);
    assert_eq!(
        (sample.buttons, sample.trigger, sample.squeeze),
        (0, 0., 0.)
    );
    gate.gap(0, &mut held(), sample, &mut Some(0), 1, u32::MAX);
    let mut back = held();
    gate.filter(0, &mut back, u32::MAX);
    assert_eq!(back.buttons, 0);
}

#[test]
fn missing_pose_releases_once_and_requires_a_real_up_sample() {
    for (active, elapsed) in [(true, 100_000_000), (false, 1)] {
        let mut gate = ready();
        let mut lost = XrController { active, ..held() };
        gate.gap(0, &mut lost, held(), &mut Some(0), elapsed, u32::MAX);
        assert_eq!(lost.buttons, 0);
        let mut other = held();
        gate.filter(1, &mut other, u32::MAX);
        assert_eq!(other, held());
        for _ in 0..2 {
            let mut back = held();
            gate.filter(0, &mut back, u32::MAX);
            assert_eq!((back.buttons, back.trigger, back.squeeze), (0, 0., 0.));
        }
        // A missing action is not proof of release.
        let mut neutral = XrController {
            active: true,
            tracked: true,
            ..Default::default()
        };
        gate.filter(0, &mut neutral, XrButton::Trigger.bit());
        let mut partial = held();
        gate.filter(0, &mut partial, u32::MAX);
        assert_eq!(partial.buttons, XrButton::Trigger.bit());
        assert_eq!((partial.trigger, partial.squeeze), (1., 0.));
        gate.filter(0, &mut neutral, u32::MAX);
        let mut fresh = held();
        gate.filter(0, &mut fresh, u32::MAX);
        assert_eq!(fresh, held());
    }
}

#[test]
fn a_short_gap_preserves_holds_but_focus_loss_cancels_both_hands() {
    let mut gate = ready();
    let grip = XrController {
        buttons: XrButton::Squeeze.bit(),
        trigger: 0.,
        ..held()
    };
    let mut brief = held();
    gate.gap(0, &mut brief, grip, &mut Some(0), 99_999_999, u32::MAX);
    assert_eq!(brief, grip);
    let mut back = held();
    gate.filter(0, &mut back, u32::MAX);
    assert_eq!(back, held());
    gate.interrupt();
    for i in 0..2 {
        let mut back = held();
        gate.filter(i, &mut back, u32::MAX);
        assert_eq!(back.buttons, 0);
    }
}

#[cfg(windows)]
#[test]
fn frame_soft_squeeze_is_independent_of_trigger_and_keeps_click_fallback() {
    let mut press = FramePress::default();
    let mut sample = |frame, value, click| {
        let mut hand = XrController {
            buttons: if click { XrButton::Squeeze.bit() } else { 0 },
            ..held()
        };
        let mut observed = hand.buttons;
        press.sample(frame, XrButton::Squeeze, value, &mut hand, &mut observed);
        (hand.buttons, observed)
    };
    let grip = XrButton::Squeeze.bit();
    assert_eq!(sample(true, Some(0.20), false), (0, grip));
    assert_eq!(sample(true, Some(0.25), false), (grip, grip));
    assert_eq!(sample(true, Some(0.15), false), (grip, grip));
    assert_eq!(sample(true, Some(0.10), false), (0, grip));
    assert_eq!(sample(true, None, true), (grip, grip));
    assert_eq!(sample(false, Some(0.80), false), (0, 0));
}
