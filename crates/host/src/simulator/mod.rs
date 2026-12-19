//! Desktop XR input with an application-provided, top-down RGBA view.
//! Scripts and replay require neither a window nor a connected headset.
mod controls;
#[cfg(windows)]
#[allow(unsafe_code)]
mod window;
#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod window;
use controls::Rig;
use exact_game_xr::{
    trace::{Frame, Replay, SimulatorRecording, MAX_FRAMES},
    XrInput,
};
use std::{
    fs::File,
    io::{BufRead, BufReader, Read, Seek},
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// One foreground input sample. Keys are indexed by Windows virtual-key
/// code on every platform, so bindings stay identical across hosts.
#[derive(Clone, Copy)]
struct Keyboard {
    keys: [bool; 128],
    /// Pointer position in pixels. Only differences between samples matter.
    cursor: [f64; 2],
}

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
        // Check the same handle we write. This protects even case aliases,
        // hard links and F12 pointing at a live recording.
        let mut file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        if file.metadata()?.len() != 0 {
            let mut header = [0; 8];
            file.read_exact(&mut header)?;
            if &header != b"\x89PNG\r\n\x1a\n" {
                return Err("refusing to replace a non-PNG file".into());
            }
            file.rewind()?;
            file.set_len(0)?;
        }
        let mut encoder = png::Encoder::new(file, self.width, self.height);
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
    last_input: XrInput,
    tape: Option<SimulatorRecording<File>>,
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
        self.last_input = input;
        self.count += 1;
        if let Some(tape) = &mut self.tape {
            let (scene, tick, digest) = self.app.state();
            tape.append(
                Frame {
                    time,
                    input,
                    focused: active,
                    epoch,
                    tick,
                    digest: Some(digest),
                    scene: scene.to_owned(),
                },
                guides,
            )?;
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
        let mut window = window::Window::new()?;
        let mut last = Instant::now();
        let mut time = 1;
        while !window.closed() {
            let now = Instant::now();
            let dt = now.duration_since(last).min(Duration::from_millis(50));
            last = now;
            rig.set_focus(window.active());
            self.focus
                .sync(rig.focused, rig.epoch, |on| self.app.focus(on))?;
            if !rig.poll(window.sample(), dt.as_secs_f32())? {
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
            let image = self.app.draw(self.last_input)?;
            if rig.snapshot {
                image.save("simulator.png")?;
            }
            window.present(image)?;
            let (scene, tick, _) = self.app.state();
            window.set_title(&rig.title(scene, tick, dt));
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
    if let Some(path) = save {
        if !path.to_ascii_lowercase().ends_with(".png")
            || [script, record, replay]
                .into_iter()
                .flatten()
                .any(|p| p.eq_ignore_ascii_case(path))
        {
            return Err("choose a separate .png output".into());
        }
    }
    let tape = if let Some(path) = record {
        let build = std::env::var("EXACT_XR_BUILD").unwrap_or_else(|_| "local".into());
        Some(SimulatorRecording::new(
            File::create_new(path)?,
            app.id(),
            &build,
        )?)
    } else {
        None
    };
    // Match the live host even when the first sample precedes FOCUSED.
    app.focus(false);
    let mut s = Session {
        last_input: XrInput::default(),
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
            while let Some((f, guides)) = reader.next_with_guides()? {
                s.step(f.time, f.input, f.focused, f.epoch, guides, true)?;
                let (scene, tick, digest) = s.app.state();
                if f.digest != Some(digest) || tick != f.tick || scene != f.scene {
                    return Err(format!("XR divergence at frame {}: expected {} tick {} digest {:?}, got {scene} tick {tick} digest {digest}",s.count,f.scene,f.tick,f.digest).into());
                }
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
            s.app.draw(s.last_input)?.save(path)?;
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
    buttons: crate::buttons::Buttons,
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

#[cfg(test)]
mod regression {
    use super::*;
    use exact_game_xr::trace::Recording;
    use std::fs;

    struct App {
        active: bool,
        tick: u64,
        guides: bool,
        pose: XrInput,
    }
    impl App {
        fn new() -> Self {
            Self {
                active: true,
                tick: 0,
                guides: false,
                pose: Default::default(),
            }
        }
    }
    impl Application for App {
        fn id(&self) -> &str {
            "test"
        }
        fn focus(&mut self, on: bool) {
            self.active = on;
        }
        fn update(&mut self, _: i64, input: XrInput, guides: bool) -> Result<()> {
            self.tick += u64::from(self.active);
            self.pose = input;
            self.guides = guides;
            Ok(())
        }
        fn state(&self) -> (&str, u64, u64) {
            ("test", self.tick, self.tick)
        }
        fn draw(&mut self, input: XrInput) -> Result<Image> {
            assert_eq!(input, self.pose, "capture used an unstepped pose");
            Ok(Image {
                width: 1,
                height: 1,
                rgba: vec![u8::from(self.guides), 0, 0, 255],
            })
        }
    }

    #[test]
    fn replay_headset_before_focus() -> Result<()> {
        let path = std::env::temp_dir().join(format!("exact-start-{}.xrt", std::process::id()));
        {
            let mut tape = Recording::new(File::create_new(&path)?, "test", "device")?;
            for i in 0..=1 {
                tape.append(&Frame {
                    input: Default::default(),
                    time: i as i64 + 1,
                    focused: i == 1,
                    epoch: i,
                    tick: i,
                    digest: Some(i),
                    scene: "test".into(),
                })?;
            }
        }
        let mut app = App::new();
        run(&mut app, &["--replay".into(), path.display().to_string()])?;
        assert_eq!(app.tick, 1);
        assert!(!app.active && !app.guides);
        fs::remove_file(path)?;
        Ok(())
    }

    #[test]
    fn capture_and_replay_use_stepped_guides_and_protect_sources() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("exact-images-{}", std::process::id()));
        fs::create_dir(&dir)?;
        let path = |s: &str| dir.join(s).display().to_string();
        let script = path("input.xr");
        let tape = path("trace.xrt");
        let output = path("shot.png");
        fs::write(
            &script,
            "step 1\nguides on\nstep 1\nhead rotate 90 0 0\nguides off\n",
        )?;
        run(
            &mut App::new(),
            &[
                "--script".into(),
                script.clone(),
                "--record".into(),
                tape.clone(),
                "--save".into(),
                output.clone(),
            ],
        )?;
        let original = fs::read(&output)?;
        let mut replay = vec![
            "--replay".into(),
            tape.clone(),
            "--save".into(),
            output.clone(),
        ];
        run(&mut App::new(), &replay)?;
        assert_eq!(original, fs::read(&output)?);
        replay.extend(["--until".into(), "1".into()]);
        run(&mut App::new(), &replay)?;
        assert_ne!(original, fs::read(&output)?);
        for (arg, source) in [("--script", &script), ("--replay", &tape)] {
            let before = fs::read(source)?;
            for alias in [source.clone(), path("alias.png")] {
                if &alias != source {
                    fs::hard_link(source, &alias)?;
                }
                let result = run(
                    &mut App::new(),
                    &[arg.into(), source.clone(), "--save".into(), alias.clone()],
                );
                assert!(result.is_err());
                assert_eq!(fs::read(source)?, before);
                if &alias != source {
                    fs::remove_file(alias)?;
                }
            }
        }
        let conflict = path("new.png");
        assert!(run(
            &mut App::new(),
            &[
                "--script".into(),
                script.clone(),
                "--record".into(),
                conflict.clone(),
                "--save".into(),
                conflict.clone()
            ]
        )
        .is_err());
        assert!(!std::path::Path::new(&conflict).exists());
        for file in [output, tape, script] {
            fs::remove_file(file)?;
        }
        fs::remove_dir(dir)?;
        Ok(())
    }
}
