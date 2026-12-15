//! Keep all interactions in simulation state so replay checks the outcome.
use exact_game_core::{
    components,
    math::{atan2, Quat, Vec2, Vec3},
    Data, Game, Identity, Input, Registration, Sim, World,
};
use exact_game_xr::{Clock, Panel, XrButton, XrFrame, XrHand, XrInput, XrPose};

use exact_vr_interaction::{ray_hit, Attachment, Grab, Grip, Throw};

pub const HOME: Vec3 = Vec3::new(0.14, -0.24, -0.46);
pub const RESET: Vec3 = Vec3::new(0., 0.08, -1.32);
pub const TARGET: Vec3 = Vec3::new(0.14, HOME.y, -1.02);

#[derive(Clone, Copy, Default, Data)]
pub struct Board {
    pub anchor: XrPose,
    pub ready: bool,
    recenters: u32,
    pub object: XrPose,
    attachment: Attachment,
    motion: Throw,
    velocity: Vec3,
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
    fn reset(&mut self) {
        self.object = XrPose {
            position: self.anchor.point(HOME),
            rotation: self.anchor.rotation,
        };
        self.motion = Throw::default();
        self.velocity = Vec3::ZERO;
        self.owner = None;
        self.scene = 0;
    }
    fn fly(&mut self) {
        self.velocity.y -= 9.81 / 120.;
        self.object.position += self.velocity * (1. / 120.);
        let floor = self.anchor.point(HOME).y;
        if self.object.position.y <= floor {
            self.object.position.y = floor;
            self.velocity = Vec3::ZERO;
            self.object.rotation = self.anchor.rotation;
            let target = self.anchor.point(TARGET);
            if (target - self.object.position).length() <= 0.17 {
                self.object.position = target;
                self.scene = 3;
            } else {
                self.scene = 4;
            }
        }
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
            self.reset();
            return;
        }
        if interrupted || !input.head_tracked {
            if self.owner.is_some() {
                self.reset()
            }
            return;
        }
        if let Some(hand) = self.owner {
            let c = input.hand(hand);
            let decision = Grip {
                holding: true,
                ..Default::default()
            }
            .decide(c);
            if decision == Grab::Cancel {
                self.reset();
                return;
            }
            self.object = self.attachment.resolve(c.grip);
            self.motion.sample(self.object.position);
            if decision == Grab::Release {
                self.velocity = self.motion.finish(decision, 120, 4.);
                self.owner = None;
                self.transition(2, hand);
            }
            return;
        }
        if self.scene == 2 {
            self.fly()
        }
        for hand in XrHand::BOTH {
            let c = input.hand(hand);
            if !input.head_tracked || !c.active || !c.tracked {
                continue;
            }
            if frame.xr_pressed(hand, XrButton::Trigger)
                && ray_hit(c, [((), self.panel())], 3.0).is_some()
            {
                self.reset();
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
                && (c.grip.position - self.object.position).length() <= 0.13
            {
                self.owner = Some(hand);
                self.motion = Throw::start(self.object.position);
                self.attachment = Attachment::capture(c.grip, self.object);
                self.velocity = Vec3::ZERO;
                self.transition(1, hand);
                break;
            }
        }
    }
}

const INTERRUPT: &str = "studio.interrupt";

struct Studio;
impl Game for Studio {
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
            sim: Sim::new::<Studio>((), 7, Identity::default()).map_err(|e| format!("{e:?}"))?,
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
    #[cfg(any(windows, test))]
    pub fn scene(&self) -> &'static str {
        match self.board().scene {
            1 => "held",
            2 => "thrown",
            3 => "goal",
            4 => "landed",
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
        c.grip.position.z -= (n.saturating_sub(80).min(10) as f32) * 0.022;
        c.grip.position.y += 0.17;
    }
    if (30..90).contains(&n) {
        c.buttons = XrButton::Squeeze.bit();
        c.squeeze = 1.;
    }
    if n >= 120 {
        c.grip.position = input.head.position + Vec3::new(0., RESET.y, -0.35);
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
    fn advance(s: &mut Session, n: usize) {
        s.update(sample(n), n as i64 * 1_000_000_000 / 90).unwrap();
    }
    #[test]
    fn reaches_goal_and_resets() {
        let mut s = Session::new().unwrap();
        for n in 0..180 {
            advance(&mut s, n);
            match n {
                35 => assert_eq!(s.scene(), "held"),
                92 => assert_eq!(s.scene(), "thrown"),
                140 => assert_eq!(s.scene(), "goal", "{:?}", s.board().object.position),
                170 => assert_eq!(s.scene(), "ready"),
                _ => {}
            }
        }
        assert_eq!(s.board().count, 3);
        assert_eq!(s.sim.hash(), 0x66ebc237294c3d23);
    }
    #[test]
    fn interrupted_throws_never_launch() {
        for mode in 0..4 {
            let mut s = Session::new().unwrap();
            for n in 0..89 {
                advance(&mut s, n)
            }
            let mut input = sample(90);
            match mode {
                0 => s.focus_changed(),
                1 => input.hands[1].tracked = false,
                2 => input.head_tracked = false,
                _ => input.recenters += 1,
            }
            assert!(s.update(input, 1_000_000_000).unwrap().is_none());
            assert_eq!(s.scene(), "ready");
            assert_eq!(s.board().velocity, Vec3::ZERO);
            assert_eq!(s.board().object.position, s.board().anchor.point(HOME));
        }
    }
}
