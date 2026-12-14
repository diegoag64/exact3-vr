//! Desktop XR input with an application-provided, top-down RGBA view.
//! Scripts and replay require neither a window nor a connected headset.
#[allow(unsafe_code)]
mod controls;
#[allow(unsafe_code)]
mod window;
use controls::Rig;
use exact_game_xr::{
    trace::{Frame, Recording, Replay, MAX_FRAMES},
    XrInput,
};
use std::{
    fs::File,
    io::{BufRead, BufReader},
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}
impl Image {
    fn check(&self) -> Result<()> {
        if self.width == 0
            || self.height == 0
            || self.width > 16384
            || self.height > 16384
            || self.rgba.len() != self.width as usize * self.height as usize * 4
        {
            return Err("invalid simulator image".into());
        }
        Ok(())
    }
    fn save(&self, path: &str) -> Result<()> {
        self.check()?;
        let mut encoder = png::Encoder::new(File::create(path)?, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&self.rgba)?;
        writer.finish()?;
        Ok(())
    }
}

pub trait Application {
    fn id(&self) -> &str;
    fn focus(&mut self, active: bool);
    fn update(&mut self, time: i64, input: XrInput, guides: bool) -> Result<()>;
    /// Scene, simulation tick and deterministic state digest after the update.
    fn state(&self) -> (&str, u64, u64);
    fn draw(&mut self, input: XrInput) -> Result<Image>;
}

struct Session<'a, A> {
    app: &'a mut A,
    focus: Focus,
    count: usize,
    tape: Option<Recording<File>>,
}

impl<A: Application> Session<'_, A> {
    fn step(
        &mut self,
        time: i64,
        mut input: XrInput,
        active: bool,
        epoch: u64,
        guides: bool,
        replay: bool,
    ) -> Result<()> {
        self.focus.sync(active, epoch, |on| self.app.focus(on))?;
        // Traces contain the filtered samples actually delivered to the game.
        if !replay {
            if !active {
                input.hands = Default::default();
            }
            for (i, hand) in input.hands.iter_mut().enumerate() {
                self.focus.buttons.filter(i, hand, u32::MAX);
            }
        }
        self.app.update(time, input, guides)?;
        self.count += 1;
        if let Some(tape) = &mut self.tape {
            let (scene, tick, digest) = self.app.state();
            tape.append(&Frame {
                time,
                input,
                focused: active,
                epoch,
                tick,
                digest: Some(digest),
                scene: scene.to_owned(),
            })?;
        }
        Ok(())
    }

    fn script(&mut self, rig: &mut Rig, source: impl BufRead) -> Result<()> {
        for (i, line) in source.lines().enumerate() {
            let line = line?;
            let words: Vec<_> = line.split('#').next().unwrap().split_whitespace().collect();
            match words.as_slice() {
                [] => {}
                ["expect", scene] => {
                    let got = self.app.state().0;
                    if got != *scene {
                        return Err(format!("line {} expected {scene}, got {got}", i + 1).into());
                    }
                }
                ["step", number] => {
                    let n = number.parse::<usize>()?;
                    if n > MAX_FRAMES - self.count {
                        return Err("script too long".into());
                    }
                    for _ in 0..n {
                        self.step(
                            1 + self.count as i64 * 1_000_000_000 / 90,
                            rig.input,
                            rig.focused,
                            rig.epoch,
                            rig.guides,
                            false,
                        )?;
                    }
                }
                _ => rig
                    .command(&words)
                    .map_err(|e| format!("line {}: {e}", i + 1))?,
            }
        }
        Ok(())
    }

    fn interactive(&mut self, rig: &mut Rig) -> Result<()> {
        let window = window::Window::new()?;
        let mut last = Instant::now();
        let mut time = 1;
        while !window.closed() {
            let now = Instant::now();
            let dt = now.duration_since(last).min(Duration::from_millis(50));
            last = now;
            rig.set_focus(window.active());
            self.focus
                .sync(rig.focused, rig.epoch, |on| self.app.focus(on))?;
            if !rig.poll(window.0, dt.as_secs_f32())? {
                break;
            }
            if !rig.focused {
                std::thread::sleep(Duration::from_millis(30));
                continue;
            }
            if !rig.paused || rig.single || self.count == 0 {
                time += if rig.single {
                    8_333_334
                } else {
                    (dt.as_nanos() as i64 / if rig.slow { 4 } else { 1 }).max(1)
                };
                self.step(time, rig.input, true, rig.epoch, rig.guides, false)?;
            }
            let image = self.app.draw(rig.input)?;
            if rig.snapshot {
                image.save("simulator.png")?;
            }
            window.present(image)?;
            let (scene, tick, _) = self.app.state();
            rig.title(window.0, scene, tick, dt);
            std::thread::sleep(Duration::from_millis(11).saturating_sub(now.elapsed()));
        }
        Ok(())
    }
}

/// Run interactively or use --script FILE / --replay FILE [--until FRAME].
/// --save writes a PNG. --record creates a new trace without overwriting one.
pub fn run(app: &mut impl Application, args: &[String]) -> Result<()> {
    let (mut script, mut replay, mut until, mut save, mut record) = (None, None, None, None, None);
    for pair in args.chunks(2) {
        let [key, value] = pair else {
            return Err("expected a simulator option and value".into());
        };
        let slot = match key.as_str() {
            "--script" => &mut script,
            "--replay" => &mut replay,
            "--until" => &mut until,
            "--save" => &mut save,
            "--record" => &mut record,
            _ => return Err(format!("unknown simulator argument {key}").into()),
        };
        if slot.replace(value.as_str()).is_some() {
            return Err("duplicate simulator option".into());
        }
    }
    let until = until.map(str::parse::<usize>).transpose()?;
    if (replay.is_some() && (script.is_some() || record.is_some()))
        || (until.is_some() && replay.is_none())
        || until == Some(0)
    {
        return Err("invalid replay options".into());
    }
    let tape = if let Some(path) = record {
        let build = std::env::var("EXACT_XR_BUILD").unwrap_or_else(|_| "local".into());
        Some(Recording::new(File::create_new(path)?, app.id(), &build)?)
    } else {
        None
    };
    let mut s = Session {
        app,
        focus: Focus::default(),
        count: 0,
        tape,
    };
    let mut rig = Rig::new();
    let result = (|| -> Result<()> {
        if let Some(path) = replay {
            let mut reader = Replay::new(BufReader::new(File::open(path)?), s.app.id())?;
            println!("Recording build {}", reader.build);
            while let Some(f) = reader.next_frame()? {
                s.step(f.time, f.input, f.focused, f.epoch, false, true)?;
                let (scene, tick, digest) = s.app.state();
                if f.digest != Some(digest) || tick != f.tick || scene != f.scene {
                    return Err(format!("XR divergence at frame {}: expected {} tick {} digest {:?}, got {scene} tick {tick} digest {digest}",s.count,f.scene,f.tick,f.digest).into());
                }
                rig.input = f.input;
                if until == Some(s.count) {
                    break;
                }
            }
            if until.is_some_and(|n| n > s.count) {
                return Err("trace ended before requested frame".into());
            }
        } else if let Some(path) = script {
            s.script(&mut rig, BufReader::new(File::open(path)?))?;
        } else {
            s.interactive(&mut rig)?;
        }
        if s.count == 0 {
            return Err("no XR frames".into());
        }
        if let Some(path) = save {
            s.app.draw(rig.input)?.save(path)?;
        }
        let (scene, tick, digest) = s.app.state();
        println!(
            "{} frames, scene {scene}, tick {tick}, digest {digest:016x}",
            s.count
        );
        Ok(())
    })();
    if s.focus.active {
        s.app.focus(false);
    }
    result
}
#[derive(Default)]
struct Focus {
    buttons: crate::controls::Buttons,
    epoch: Option<u64>,
    active: bool,
}

impl Focus {
    fn sync(&mut self, active: bool, epoch: u64, mut notify: impl FnMut(bool)) -> Result<()> {
        let previous = self.epoch.unwrap_or(0);
        let mut changes = epoch
            .checked_sub(previous)
            .ok_or("XR focus epoch went backwards")?;
        // Early simulator recordings started focused at epoch zero.
        if self.epoch.is_none() && (epoch % 2 == 1) != active {
            changes = epoch.saturating_add(1);
        }
        // Bound callback work even for a corrupt recording.
        if changes > 1024 || (changes % 2 == 1) != (self.active != active) {
            return Err("invalid XR focus transitions".into());
        }
        for _ in 0..changes {
            self.active = !self.active;
            if !self.active {
                self.buttons.interrupt();
            }
            notify(self.active);
        }
        self.epoch = Some(epoch);
        Ok(())
    }
}

#[test]
fn replay_focus_edges_including_cycles_between_frames() {
    for first in [0, 1] {
        let mut focus = Focus::default();
        let mut seen = vec![];
        for (active, epoch) in [
            (true, first),
            (true, first),
            (true, first + 4),
            (false, first + 5),
        ] {
            focus.sync(active, epoch, |value| seen.push(value)).unwrap();
        }
        assert_eq!(seen, [true, false, true, false, true, false]);
        for bad in [first, first + 6, u64::MAX] {
            assert!(focus
                .sync(false, bad, |_| panic!("invalid transition delivered"))
                .is_err());
        }
    }
}

#[test]
fn script_and_replay_verify_progress_and_never_overwrite() {
    #[derive(Default)]
    struct App(u64);
    impl Application for App {
        fn id(&self) -> &str {
            "example"
        }
        fn focus(&mut self, _: bool) {}
        fn update(&mut self, _: i64, _: XrInput, _: bool) -> Result<()> {
            self.0 += 1;
            Ok(())
        }
        fn state(&self) -> (&str, u64, u64) {
            ("room", self.0, self.0 * 7)
        }
        fn draw(&mut self, _: XrInput) -> Result<Image> {
            unreachable!()
        }
    }
    let dir = std::env::temp_dir().join(format!("exact3-sim-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let script = dir.join("script");
    let record = dir.join("tape");
    std::fs::write(
        &script,
        "step 2\nfocus off\nstep 1\nfocus on\nstep 2\nexpect room",
    )
    .unwrap();
    let args = [
        "--script".into(),
        script.display().to_string(),
        "--record".into(),
        record.display().to_string(),
    ];
    run(&mut App(0), &args).unwrap();
    assert!(run(&mut App(0), &args).is_err());
    let mut replay = vec!["--replay".into(), record.display().to_string()];
    assert!(run(&mut App(1), &replay).is_err());
    let mut app = App(0);
    run(&mut app, &replay).unwrap();
    assert_eq!(app.0, 5);
    replay.extend(["--until".into(), "3".into()]);
    let mut app = App(0);
    run(&mut app, &replay).unwrap();
    assert_eq!(app.0, 3);
    std::fs::remove_file(record).unwrap();
    std::fs::remove_file(script).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
