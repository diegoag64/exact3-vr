//! Keep all interactions in simulation state so replay checks the outcome.
use exact_game_core::{
    components,
    math::{atan2, Quat, Vec2, Vec3},
    Data, Game, Identity, Input, Registration, Sim, World,
};
use exact_game_xr::{Clock, Panel, XrButton, XrFrame, XrHand, XrInput, XrPose};

use exact_vr_interaction::{nearest_socket, ray_hit, Grab, Grip};

pub const HOME: Vec3 = Vec3::new(0.14, -0.24, -0.46);
pub const RESET: Vec3 = Vec3::new(0., 0.03, -0.93);

#[derive(Clone, Copy, Default, Data)]
pub struct Board {
    pub anchor: XrPose,
    pub ready: bool,
    recenters: u32,
    pub position: Vec3,
    pub owner: Option<XrHand>,
    pub count: u32,
    pub last: XrHand,
    pub scene: u32,
}
components! { resources:[Board], }

impl Board {
    pub fn panel(&self) -> Panel {
        Panel {
            pose: XrPose {
                position: self.anchor.point(RESET),
                rotation: self.anchor.rotation,
            },
            size: Vec2::new(0.44, 0.15),
        }
    }
    fn transition(&mut self, action: u32, hand: XrHand) {
        self.count += 1;
        self.last = hand;
        self.scene = action;
    }
    fn step(&mut self, frame: XrFrame, interrupted: bool) {
        let input = frame.xr();
        if !self.ready || input.recenters != self.recenters {
            if !input.head_tracked {
                return;
            }
            let f = input.head.forward();
            self.anchor = XrPose {
                position: input.head.position,
                rotation: Quat::from_axis_angle(Vec3::Y, atan2(-f.x, -f.z)),
            };
            self.ready = true;
            self.recenters = input.recenters;
            self.position = self.anchor.point(HOME);
            self.owner = None;
            self.scene = 0;
            return;
        }
        if let Some(hand) = self.owner {
            let c = input.hand(hand);
            let action = Grip {
                holding: true,
                interrupted: interrupted || !input.head_tracked,
                ..Grip::default()
            }
            .decide(c);
            if action == Grab::Cancel {
                self.owner = None;
                self.position = self.anchor.point(HOME);
                self.scene = 0;
                return;
            }
            self.position = c.grip.position;
            if action == Grab::Release {
                let pads = [-0.16, 0.16].map(|x| {
                    let center = self.anchor.point(Vec3::new(x, HOME.y, HOME.z));
                    (center, (center - self.position).length())
                });
                if let Some(center) = nearest_socket(pads, 0.18) {
                    self.position = center;
                }
                self.owner = None;
                self.transition(2, hand);
            }
            return;
        }
        for hand in XrHand::BOTH {
            let c = input.hand(hand);
            if !input.head_tracked || !c.active || !c.tracked {
                continue;
            }
            if frame.xr_pressed(hand, XrButton::Trigger)
                && ray_hit(c, [((), self.panel())], f32::MAX).is_some()
            {
                self.position = self.anchor.point(HOME);
                self.transition(0, hand);
                break;
            }
            let grip = Grip {
                pressed: frame.xr_pressed(hand, XrButton::Squeeze),
                interrupted,
                ..Grip::default()
            };
            if grip.decide(c) == Grab::Start
                && c.down(XrButton::Squeeze)
                && (c.grip.position - self.position).length() <= 0.13
            {
                self.owner = Some(hand);
                self.position = c.grip.position;
                self.transition(1, hand);
                break;
            }
        }
    }
}

const INTERRUPT: &str = "workshop.interrupt";

struct Workshop;
impl Game for Workshop {
    type Args = ();
    fn registration() -> Registration {
        Registration::new().list(exact_game_xr::list()).list(list())
    }
    fn setup(w: &mut World, _: &()) {
        w.insert_resource(XrInput::default());
        w.insert_resource(Board::default());
    }
    fn tick(w: &mut World, input: &Input, _: &()) {
        let frame = XrFrame::read(w, input);
        let interrupted = input.messages().iter().any(|m| m.topic == INTERRUPT);
        w.resource_mut::<Board>().step(frame, interrupted);
    }
}

pub struct Session {
    pub sim: Sim,
    clock: Clock,
    interrupted: bool,
}
impl Session {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            sim: Sim::new::<Workshop>((), 7, Identity::default()).map_err(|e| format!("{e:?}"))?,
            clock: Clock::default(),
            interrupted: false,
        })
    }
    // Focus can leave and return without an intervening input sample. The
    // host masks held buttons on return, so the next up is not a placement.
    pub fn focus_changed(&mut self) {
        self.clock = Clock::default();
        self.interrupted |= self.board().owner.is_some();
    }
    pub fn board(&self) -> Board {
        *self.sim.world().resource::<Board>()
    }
    #[cfg(any(windows, target_os = "macos", test))]
    pub fn scene(&self) -> &'static str {
        match self.board().scene {
            1 => "held",
            2 => "placed",
            _ => "ready",
        }
    }
    pub fn update(&mut self, input: XrInput, time: i64) -> Result<Option<XrHand>, String> {
        let count = self.board().count;
        if self.interrupted {
            self.sim
                .send(INTERRUPT, true)
                .map_err(|e| format!("{e:?}"))?;
            self.interrupted = false;
        }
        input.queue(&mut self.sim)?;
        self.sim.step(self.clock.steps(time, 120));
        let b = self.board();
        Ok((b.count != count).then_some(b.last))
    }
}

// Stationary head, grab, lift, release, then press the reset panel.
#[cfg(any(windows, target_os = "android", test))]
pub fn sample(n: usize) -> XrInput {
    let mut input = XrInput {
        head_tracked: true,
        ..Default::default()
    };
    input.head.position.y = 1.6;
    let c = &mut input.hands[1];
    c.active = true;
    c.tracked = true;
    c.grip.position = input.head.position + HOME;
    if n >= 60 {
        c.grip.position.x -= 0.28;
        c.grip.position.y += 0.16;
    }
    if (30..90).contains(&n) {
        c.buttons = XrButton::Squeeze.bit();
        c.squeeze = 1.;
    }
    if n >= 120 {
        c.grip.position = input.head.position + Vec3::new(0., 0.03, -0.35);
    }
    if (150..160).contains(&n) {
        c.buttons = XrButton::Trigger.bit();
        c.trigger = 1.;
    }
    c.aim = c.grip;
    input
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scripted_interactions() {
        let mut session = Session::new().unwrap();
        let mut events = vec![];
        for n in 0..180 {
            if session
                .update(sample(n), n as i64 * 1_000_000_000 / 90)
                .unwrap()
                .is_some()
            {
                events.push((session.scene(), session.board().position));
            }
        }
        assert_eq!(
            events.iter().map(|p| p.0).collect::<Vec<_>>(),
            ["held", "placed", "ready"]
        );
        assert_eq!(
            events[1].1,
            session
                .board()
                .anchor
                .point(Vec3::new(-0.16, HOME.y, HOME.z))
        );
        assert_eq!(events[0].1, events[2].1);
        assert_eq!(session.sim.hash(), 0x44cd6a89357f8c91);
    }
    #[test]
    fn release_outside_both_sockets_stays_free() {
        let mut s = Session::new().unwrap();
        for n in 0..91 {
            let mut input = sample(n);
            if n >= 60 {
                input.hands[1].grip.position.x = 0.65;
            }
            s.update(input, n as i64 * 11_111_111).unwrap();
        }
        assert_eq!(s.scene(), "placed");
        assert_eq!(s.board().position.x, 0.65);
    }
    #[test]
    fn focus_cycle_cancels_without_feedback() {
        let mut s = Session::new().unwrap();
        for n in 0..45 {
            s.update(sample(n), n as i64 * 11_111_111).unwrap();
        }
        assert_eq!(s.scene(), "held");
        let home = s.board().anchor.point(HOME);
        s.focus_changed();
        s.focus_changed();
        // A tracked grip in a new position with squeeze masked by the host.
        assert_eq!(s.update(sample(90), 1_000_000_000).unwrap(), None);
        assert_eq!(s.scene(), "ready");
        assert_eq!(s.board().position, home);
        assert_eq!(s.board().count, 1);
        assert_eq!(
            s.update(sample(30), 1_011_111_111).unwrap(),
            Some(XrHand::Right)
        );
        assert_eq!(s.scene(), "held");
    }

    #[test]
    fn loss_cancels_grab_until_a_new_press() {
        let mut session = Session::new().unwrap();
        for n in 0..75 {
            let mut input = sample(n);
            input.hands[1].tracked = n != 45;
            session.update(input, n as i64 * 11_111_111).unwrap();
        }
        assert_eq!(session.scene(), "ready");
        assert_eq!(session.board().count, 1);
    }
}
