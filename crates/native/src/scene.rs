//! A presentation-only Exact world. The application owns simulation time,
//! input and rollback. Eye poses never enter its deterministic state.
use super::Projection;
use exact_game_3d::{ModelAssets, ModelLook, Shadows};
use exact_game_asset::{Model as AssetId, Shelf};
use std::borrow::Cow;

use exact_game_3d::{MaterialId, ShapeId, Solid, Solids, Sun};
use exact_game_core::{
    components,
    math::{Pose, Vec2, Vec3},
    Camera, Data, Entity, Game, Identity, Input, Lens, Present, Read, Registration, Settings, Sim,
    View, ViewId, ViewTick, World,
};
use exact_game_quest_vulkan::{gpu::*, EyeCamera};
use exact_game_render_core::{PassTarget, Place, Renderer, ScheduledPass, TARGET_FORMAT};

#[derive(Clone, Copy, Data)]
pub struct Model {
    pub pose: Pose,
    pub shape: u32,
    pub material: u32,
}
impl Model {
    pub fn new(pose: Pose, shape: ShapeId, material: MaterialId) -> Self {
        Self {
            pose,
            shape: shape.0,
            material: material.0,
        }
    }
}

/// Baked rigid glTF models and their colour/data textures. The asset baker runs
/// on the build host. Only the catalogue and content-addressed records ship.
#[derive(Clone, Copy)]
pub struct Assets<'a> {
    pub catalogue: &'a [u8],
    pub records: &'a [(u64, &'a [u8])],
    pub groups: &'a [&'a str],
}

#[derive(Clone, Copy, PartialEq, Data)]
pub struct Rigid {
    pub pose: Pose,
    id: u64,
}
impl Rigid {
    pub fn named(path: &str, pose: Pose) -> Self {
        Self {
            pose,
            id: AssetId::named(path).0,
        }
    }
}

#[derive(Clone, Copy, Data)]
struct LensData {
    pose: Pose,
    shift: Vec2,
    near: f32,
    fov: f32,
}
impl From<Projection> for LensData {
    fn from(p: Projection) -> Self {
        let Lens::Perspective {
            fov_y, near, shift, ..
        } = p.camera.lens
        else {
            unreachable!()
        };
        Self {
            pose: p.camera.pose,
            shift,
            near,
            fov: fov_y,
        }
    }
}
#[derive(Clone, Data)]
struct Display {
    shadows: bool,
    eyes: [LensData; 2],
    #[data(owned)]
    models: Vec<Model>,
}
// Each placed asset is its own entity, so that present redeclares only the
// ones that moved or changed model since the last pair.
components! {saved:[Rigid], resources:[Display],}
struct Stage;
impl Game for Stage {
    type Args = bool;
    fn registration() -> Registration {
        Registration::new()
            .list(list())
            .list(exact_game_3d::list())
            .list(exact_game_render_core::list())
    }
    fn setup(w: &mut World, shadows: &bool) {
        w.insert_resource(Display {
            shadows: *shadows,
            eyes: [LensData {
                pose: Pose::IDENTITY,
                shift: Vec2::ZERO,
                near: 0.04,
                fov: 1.,
            }; 2],
            models: Vec::new(),
        });
    }
    fn tick(_: &mut World, _: &Input, _: &bool) {}
    fn present(w: &Read, p: &mut Present, _: &Settings) {
        p.global(|out| {
            // Keep this lighting rig in sync with sun_only below.
            out.instance("sun").look(
                Sun::new(Vec3::new(-0.3, -0.7, -1.).normalize_or_zero(), 4.)
                    .shadows(w.resource::<Display>().shadows),
            );
            for (i, m) in w.resource::<Display>().models.iter().enumerate() {
                out.instance(&(i as u32))
                    .look(Place(m.pose))
                    .look(Solid::new(ShapeId(m.shape), MaterialId(m.material)));
            }
        });
        p.each::<Rigid>(w, |_, m, out| {
            // An instance, since an entity's own look takes no Place.
            out.instance("model")
                .look(Place(m.pose))
                .look(ModelLook::of(AssetId(m.id)));
        });
    }
    fn view(w: &Read, v: &mut ViewTick) {
        let eye = w.resource::<Display>().eyes[usize::from(v.anchor("right").is_some())];
        v.camera(Camera::new(
            eye.pose,
            Lens::perspective(eye.fov, eye.near).with_shift(eye.shift),
        ));
    }
}
/// The most models to make ready in one call of place. As many spares may go
/// with each pair, or more if there are very many.
const BATCH: usize = 48;

/// The entities of one model. Those past `used` are spare and have no size.
#[derive(Default)]
struct Pool {
    entities: Vec<Entity>,
    used: usize,
    wanted: usize,
}

/// Which entity shows each placed model. Moving an entity is cheap, but giving
/// it another model is not. So an entity keeps its model for life, and objects
/// that come and go never pass theirs on to the rest of the list.
#[derive(Default)]
struct Placed {
    /// The model and entity of every object, in the caller's order.
    order: Vec<(u64, Entity)>,
    // Ordered, so that the same calls always lead to the same entities.
    pools: std::collections::BTreeMap<u64, Pool>,
    /// Entities in all pools.
    total: usize,
}

/// How many entities one call touched.
#[derive(Debug, Default, PartialEq)]
struct Touched {
    moved: usize,
    spawned: usize,
    ahead: usize,
}

fn unseen(object: Rigid) -> Rigid {
    let pose = Pose {
        scale: Vec3::ZERO,
        ..object.pose
    };
    Rigid { pose, ..object }
}

fn sizeless(object: &Rigid) -> bool {
    object.pose.scale == Vec3::ZERO
}

impl Placed {
    /// Show `objects` and nothing else. Then make spares for `coming`, a few at
    /// a time.
    fn settle(&mut self, w: &mut World, objects: &[Rigid], coming: &[Rigid]) -> Touched {
        let mut touched = Touched::default();
        let ids = self.order.iter().map(|(id, _)| *id);
        let same = ids.eq(objects.iter().map(|o| o.id));
        if !same {
            self.assign(w, objects, &mut touched);
        }
        for ((_, entity), object) in self.order.iter().zip(objects) {
            // Only a write marks an entity changed. Without a size, it does not
            // matter where it is.
            let held = *w.require::<Rigid>(*entity);
            if held != *object && !(sizeless(&held) && sizeless(object)) {
                w.insert(*entity, *object);
                touched.moved += 1;
            }
        }
        self.pools.values_mut().for_each(|pool| pool.wanted = 0);
        for object in coming {
            let pool = self.pools.entry(object.id).or_default();
            pool.wanted += 1;
            if pool.wanted > pool.entities.len() && touched.ahead < BATCH {
                pool.entities.push(w.spawn((unseen(*object),)));
                self.total += 1;
                touched.ahead += 1;
            }
        }
        touched
    }

    /// Remove some of the spares that nobody waits for, and return how many.
    /// Every pair does this, so they go even if place is not called again. A
    /// share of them keeps a scene that always changes from piling them up.
    fn trim(&mut self, w: &mut World) -> usize {
        let spare = self.total - self.order.len();
        let mut left = BATCH.max(spare / 16).min(spare);
        for pool in self.pools.values_mut() {
            while left > 0 && pool.entities.len() > pool.used.max(pool.wanted) {
                w.despawn(pool.entities.pop().expect("a spare entity"));
                self.total -= 1;
                left -= 1;
            }
        }
        spare - (self.total - self.order.len())
    }

    fn assign(&mut self, w: &mut World, objects: &[Rigid], touched: &mut Touched) {
        self.pools.values_mut().for_each(|pool| pool.used = 0);
        for object in objects {
            let pool = self.pools.entry(object.id).or_default();
            pool.used += 1;
            if pool.used > pool.entities.len() {
                pool.entities.push(w.spawn((*object,)));
                self.total += 1;
                touched.spawned += 1;
            }
        }
        for pool in self.pools.values_mut() {
            // Exact draws the copies of a model by the number of their entity.
            // Follow the caller's order, which settles where two surfaces meet.
            pool.entities.sort_unstable_by_key(|e| e.index);
            for entity in &pool.entities[pool.used..] {
                let last = *w.require::<Rigid>(*entity);
                if !sizeless(&last) {
                    w.insert(*entity, unseen(last));
                    touched.moved += 1;
                }
            }
            pool.used = 0;
        }
        self.order.clear();
        for object in objects {
            let pool = self.pools.get_mut(&object.id).expect("counted above");
            self.order.push((object.id, pool.entities[pool.used]));
            pool.used += 1;
        }
    }
}

pub struct Scene {
    sim: Sim,
    renderer: Renderer,
    pass_names: Option<[Vec<Cow<'static, str>>; 2]>,
    samples: SampleCount,
    assets: Option<ModelAssets>,
    placed: Placed,
    views: [View; 2],
    targets: Option<([[u32; 2]; 2], u32, Output)>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Output {
    Shared,
    Readback,
    Desktop,
}

impl Scene {
    pub fn new(solids: Solids) -> Result<Self, String> {
        Self::build(solids, SampleCount::One, None)
    }

    /// Enable textured models, cutouts, blended panes and a single near shadow
    /// cascade. Request SAMPLE_COUNT_TWO from the device before selecting 2x.
    pub fn with_assets(
        solids: Solids,
        samples: SampleCount,
        assets: Assets<'_>,
    ) -> Result<Self, String> {
        Self::build(solids, samples, Some(assets))
    }

    fn build(
        mut solids: Solids,
        samples: SampleCount,
        pack: Option<Assets<'_>>,
    ) -> Result<Self, String> {
        let mut caps = Capabilities::BASE_INSTANCE;
        if samples == SampleCount::Two {
            caps = caps | Capabilities::SAMPLE_COUNT_TWO;
        }
        let mut renderer = Renderer::new(caps, 1, 1);
        renderer.msaa(samples);
        let mut assets = None;
        if let Some(p) = pack {
            let m = ModelAssets::new(Shelf::default(), p.catalogue)
                .map_err(|e| format!("model catalogue: {e:?}"))?;
            solids.models(m.clone());
            solids.panes();
            solids.shadows(Shadows::new().cascades(1).size(512).distance(6.));
            assets = Some(m);
        }
        renderer.add(solids);
        renderer.add(exact_game_post::Post::builtins().lit());
        if let (Some(m), Some(p)) = (&assets, pack) {
            for name in p.groups {
                let mut group = m
                    .group(name, 4 << 20)
                    .map_err(|e| format!("group {name}: {e:?}"))?;
                // Recording a model adds the digests of its referenced pictures.
                loop {
                    let Some(digest) = group.wanted().next() else {
                        break;
                    };
                    let (_, data) = p
                        .records
                        .iter()
                        .find(|(h, _)| *h == digest)
                        .ok_or_else(|| format!("missing model record {digest}"))?;
                    group
                        .record(digest, data.to_vec())
                        .map_err(|e| format!("model record: {e:?}"))?;
                }
                while !group
                    .step(&mut renderer)
                    .map_err(|e| format!("model upload: {e:?}"))?
                {
                    if group.written() == 0 {
                        return Err(format!("incomplete model group {name}"));
                    }
                }
            }
        }
        let view = |id| {
            View::new(
                ViewId(id),
                exact_game_core::Size {
                    width: 1.,
                    height: 1.,
                },
                1.,
            )
            .lit()
        };
        Ok(Self {
            sim: Sim::new::<Stage>(assets.is_some(), 1, Identity::default())
                .map_err(|e| format!("{e:?}"))?,
            renderer,
            pass_names: None,
            samples,
            assets,
            placed: Placed::default(),
            views: [
                view(0),
                view(1).with_anchor("right", exact_game_core::Rect::default()),
            ],
            targets: None,
        })
    }
    /// Replace the snapshot for both eyes. A missing asset leaves the old snapshot intact.
    pub fn place(&mut self, objects: &[Rigid]) -> Result<(), String> {
        self.place_ahead(objects, &[])
    }

    /// Like place, and also get ready for the models that a later call will
    /// show. Name all of those in `coming`, in every call until then. Each call
    /// prepares a few of them unseen, so that a change of the whole scene does
    /// not cost one long frame. Their poses are only a guess of where they go.
    pub fn place_ahead(&mut self, objects: &[Rigid], coming: &[Rigid]) -> Result<(), String> {
        for object in objects.iter().chain(coming) {
            if !self
                .assets
                .as_ref()
                .is_some_and(|a| a.ready(AssetId(object.id)))
            {
                return Err(format!("unavailable rigid model {}", object.id));
            }
        }
        let placed = &mut self.placed;
        self.sim.edit(|w| placed.settle(w, objects, coming));
        Ok(())
    }

    /// Enable diagnostic names for subsequent frames. The renderer only
    /// builds the name lists when requested.
    pub fn record_pass_names(&mut self) {
        self.renderer.take_pass_names();
        self.pass_names = Some(Default::default());
    }

    /// Names for the last stereo pair, indexed by eye and device pass id.
    pub fn pass_names(&self) -> Option<&[Vec<Cow<'static, str>>; 2]> {
        self.pass_names.as_ref()
    }

    /// Submit both frames in order on the same device. Each view owns its colour
    /// texture. A size change retires the old allocation on that device's queue.
    pub fn frames(
        &mut self,
        eyes: [EyeCamera; 2],
        models: &[Model],
        output: Output,
    ) -> Result<[Frame; 2], String> {
        let mut pair = Vec::with_capacity(2);
        self.each_frame(eyes, models, output, |frame| {
            pair.push(frame);
            Ok(())
        })?;
        pair.try_into().map_err(|_| "missing eye frame".into())
    }

    /// Like frames, but hand over each eye as soon as it is built, left first.
    /// Submitting the left eye at once lets the GPU start on it while the CPU
    /// builds the right. After an error in `draw`, discard the scene: its next
    /// frames would build on commands that the device never saw.
    pub fn each_frame(
        &mut self,
        eyes: [EyeCamera; 2],
        models: &[Model],
        output: Output,
        mut draw: impl FnMut(Frame) -> Result<(), String>,
    ) -> Result<(), String> {
        self.source(eyes, models, output, |mut frame| {
            for cmd in &mut frame.commands {
                if let Command::CreateShaderModule(h, span, caps) = cmd {
                    let i = span.offset as usize;
                    let text = std::str::from_utf8(&frame.bytes[i..i + span.length as usize])
                        .map_err(|e| e.to_string())?;
                    let source = shader_source(text, output)?;
                    *cmd = Command::CreateBakedShaderModule(
                        *h,
                        exact_gpu_manifest::shader_text_key(&source),
                        *caps,
                    );
                }
            }
            draw(frame)
        })
    }
    fn source(
        &mut self,
        eyes: [EyeCamera; 2],
        models: &[Model],
        output: Output,
        mut draw: impl FnMut(Frame) -> Result<(), String>,
    ) -> Result<(), String> {
        let fits = [Projection::fit(eyes[0])?, Projection::fit(eyes[1])?];
        let sizes = fits.map(|p| p.pixels);
        let old = self.targets;
        let base = match old {
            Some((_, _, previous))
                if (previous == Output::Shared) != (output == Output::Shared) =>
            {
                return Err("use a separate scene for the OpenXR colour space".into())
            }
            Some((dims, id, _)) if dims != sizes => id + 2,
            Some((_, id, _)) => id,
            None => 0,
        };
        if base + 1 >= exact_game_render_core::HANDLE_BASE {
            return Err("host texture ids exhausted".into());
        }
        let placed = &mut self.placed;
        self.sim.edit(|w| {
            let mut display = w.resource_mut::<Display>();
            display.eyes = fits.map(Into::into);
            display.models.clear();
            display.models.extend_from_slice(models);
            drop(display);
            placed.trim(w);
        });
        for (view, [w, h]) in self.views.iter_mut().zip(sizes) {
            if view.size_pixels() != [w, h] {
                view.resize(
                    exact_game_core::Size {
                        width: w as f32,
                        height: h as f32,
                    },
                    1.,
                );
            }
        }
        let [left, right] = &mut self.views;
        self.renderer
            .advance(&mut self.sim, &mut [left, right], 1, &Settings::default());
        let mut check = (old.is_none() && self.assets.is_some()).then(Samples::default);
        for i in 0..2 {
            let target = Handle::new(base + i as u32, 1);
            let present = PresentTarget::SharedTexture(target);
            // Both scene types only register linear solids and the lit post
            // effect. Skip the empty encoded overlay and its scene depth load.
            // Exact merges any sun passes before the linear scene.
            let passes = [
                ScheduledPass::color()
                    .named("post.scene")
                    .target(PassTarget::Linear("post.scene", sizes[i])),
                ScheduledPass::color()
                    .named("post")
                    .clear(None, true)
                    .reads(&["post.scene"])
                    .effect(0),
            ];
            let mut f =
                self.renderer
                    .frame_lit_scheduled(&self.sim, &self.views[i], 1., present, &passes);
            if let Some(names) = &mut self.pass_names {
                names[i] = self.renderer.take_pass_names();
            }
            // Render-core's encoded targets are UNORM. For the final XR
            // pass, hardware encodes on store and decodes on sampling. That
            // preserves dark tones without double encoding on presentation.
            let format = if output == Output::Shared {
                Format::Rgba8UnormSrgb
            } else {
                TARGET_FORMAT
            };
            // The fullscreen triangle uses vertex_index only.
            for cmd in &mut f.commands {
                if let Command::CreateRenderPipeline(_, d) = cmd {
                    let start = d.vertex_entry.offset as usize;
                    if &f.bytes[start..start + d.vertex_entry.length as usize] == b"post_vertex" {
                        d.vertices[0].attributes.clear();
                        for target in &mut d.targets {
                            if target.format == TARGET_FORMAT {
                                target.format = format;
                            }
                        }
                    }
                }
            }
            let [width, height] = sizes[i];
            if old.is_none_or(|(_, id, _)| id != base) {
                f.commands.insert(
                    0,
                    Command::CreateTexture(
                        target,
                        TextureDesc {
                            size: Size { width, height },
                            format,
                            usage: TextureUsage::RENDER_ATTACHMENT
                                | TextureUsage::COPY_SRC
                                | TextureUsage::TEXTURE_BINDING,
                            samples: SampleCount::One,
                            layers: 0,
                        },
                    ),
                );
                if let Some((_, id, _)) = old {
                    f.commands.insert(
                        0,
                        Command::Destroy(Kind::Texture, Handle::new(id + i as u32, 1)),
                    );
                }
            }
            if output == Output::Readback {
                f.commands.push(Command::ReadTexture {
                    texture: target,
                    into: 1,
                });
            }
            if let Some(check) = &mut check {
                check.verify(i, &f, self.samples)?;
            }
            draw(f)?;
        }
        self.targets = Some((sizes, base, output));
        Ok(())
    }

    /// Sample count confirmed against both asset scene passes on the first
    /// pair. Plain scenes and scenes without a verified pair return None.
    pub fn verified_samples(&self) -> Option<SampleCount> {
        (self.assets.is_some() && self.targets.is_some()).then_some(self.samples)
    }
}

// Both eyes can share the same allocation. Inspect the first pair in
// submission order so a view declared by the left eye is visible to the right.
#[derive(Default)]
struct Samples {
    textures: Vec<(Handle<Texture>, SampleCount)>,
    views: Vec<(Handle<TextureView>, Handle<Texture>)>,
}
impl Samples {
    fn verify(&mut self, eye: usize, frame: &Frame, expected: SampleCount) -> Result<(), String> {
        let Self { textures, views } = self;
        let mut scene = None;
        for cmd in &frame.commands {
            match cmd {
                Command::CreateTexture(texture, desc) => textures.push((*texture, desc.samples)),
                Command::CreateTextureView(view, texture) => views.push((*view, *texture)),
                Command::BeginRenderPass(pass) if !pass.colors.is_empty() => {
                    scene = Some(pass);
                    break;
                }
                _ => {}
            }
        }
        let pass = scene.ok_or("missing native scene pass")?;
        let samples = |id| {
            let (_, texture) = views.iter().rev().find(|(view, _)| *view == id)?;
            textures
                .iter()
                .rev()
                .find(|(t, _)| t == texture)
                .map(|(_, s)| *s)
        };
        let color = &pass.colors[0];
        let depth = pass.depth.as_ref().and_then(|d| samples(d.view));
        let resolve = if expected == SampleCount::One {
            color.resolve.is_none()
        } else {
            color.resolve.and_then(samples) == Some(SampleCount::One)
        };
        if samples(color.view) != Some(expected) || depth != Some(expected) || !resolve {
            return Err(format!(
                "eye {eye} expected {expected:?} scene attachments, got colour {:?}, depth {depth:?}, resolve {:?}",
                samples(color.view), color.resolve.and_then(samples)
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod placing {
    use super::*;

    struct Room(Sim, Placed);
    impl Room {
        fn new() -> Self {
            let sim = Sim::new::<Stage>(false, 1, Identity::default()).unwrap();
            Self(sim, Placed::default())
        }
        /// What a call moved, spawned and made ahead, and what the next pair
        /// removed. Exactly `objects` must show.
        fn place(&mut self, objects: &[Rigid], coming: &[Rigid]) -> [usize; 4] {
            let Self(sim, placed) = self;
            let touched = sim.edit(|w| placed.settle(w, objects, coming));
            let removed = sim.edit(|w| placed.trim(w));
            let world = sim.world();
            let held: Vec<Rigid> = (placed.order.iter())
                .map(|(_, e)| *world.require::<Rigid>(*e))
                .collect();
            assert!(held == objects);
            let all: Vec<Rigid> = world.query::<&Rigid>().iter().map(|(_, r)| *r).collect();
            assert_eq!(all.iter().filter(|r| !sizeless(r)).count(), objects.len());
            assert_eq!(all.len(), placed.total);
            [touched.moved, touched.spawned, touched.ahead, removed]
        }
    }

    fn at(name: &str, x: f32) -> Rigid {
        Rigid::named(
            name,
            Pose {
                translation: Vec3::new(x, 0., 0.),
                ..Pose::IDENTITY
            },
        )
    }

    #[test]
    fn only_what_changed_is_written() {
        let mut room = Room::new();
        let [a, b, c] = [at("a", 0.), at("b", 1.), at("c", 2.)];
        assert_eq!(room.place(&[a, b, c], &[]), [0, 3, 0, 0]);
        assert_eq!(room.place(&[a, b, c], &[]), [0, 0, 0, 0]);
        assert_eq!(room.place(&[a, at("b", 1.5), c], &[]), [1, 0, 0, 0]);
        // The rest of the list moves up, but keeps its entities. Only the one
        // that left is hidden, and the next pair removes it.
        assert_eq!(room.place(&[a, c], &[]), [1, 0, 0, 1]);
        assert_eq!(room.place(&[a, b, c], &[]), [0, 1, 0, 0]);
        // The same models in another order.
        assert_eq!(room.place(&[c, a, b], &[]), [0, 0, 0, 0]);
        assert_eq!(room.place(&[], &[]), [3, 0, 0, 3]);
    }

    fn world(name: &str, count: usize) -> Vec<Rigid> {
        (0..count)
            .map(|i| at(&format!("{name}{}", i % 7), i as f32))
            .collect()
    }

    #[test]
    fn a_scene_that_was_announced_only_has_to_move() {
        let mut room = Room::new();
        let (old, new) = (world("old", 100), world("new", 100));
        assert_eq!(room.place(&old, &[]), [0, 100, 0, 0]);
        assert_eq!(room.place(&old, &new), [0, 0, BATCH, 0]);
        assert_eq!(room.place(&old, &new), [0, 0, BATCH, 0]);
        assert_eq!(room.place(&old, &new), [0, 0, 100 - 2 * BATCH, 0]);
        assert_eq!(room.place(&old, &new), [0, 0, 0, 0]);
        // Everything old goes and everything new comes, with nothing to make.
        assert_eq!(room.place(&new, &[]), [200, 0, 0, BATCH]);
        assert_eq!(room.place(&new, &[]), [0, 0, 0, BATCH]);
        assert_eq!(room.place(&new, &[]), [0, 0, 0, 100 - 2 * BATCH]);
        // Another choice before the change removes what is not needed.
        room.place(&new, &old);
        let other = [at("other", 0.)];
        assert_eq!(room.place(&new, &other), [0, 0, 1, BATCH]);
        assert_eq!(room.place(&new, &other), [0, 0, 0, 0]);
    }

    #[test]
    fn old_models_go_even_if_place_is_called_only_for_changes() {
        let mut room = Room::new();
        for i in 0..5 {
            room.place(&world(&format!("scene{i}-"), 200), &[]);
            // Then only pairs, as many as it takes.
            let Room(sim, placed) = &mut room;
            while sim.edit(|w| placed.trim(w)) > 0 {}
            assert_eq!(placed.total, 200);
        }
        // Another scene with every pair must not pile up without end.
        for i in 0..200 {
            room.place(&world(&format!("all{i}-"), 200), &[]);
        }
        assert!(room.1.total < 18 * 200, "{}", room.1.total);
    }

    #[test]
    fn what_has_no_size_need_not_move() {
        let mut room = Sim::new::<Stage>(false, 1, Identity::default()).unwrap();
        let mut placed = Placed::default();
        let mut place = |objects: &[Rigid]| room.edit(|w| placed.settle(w, objects, &[])).moved;
        place(&[unseen(at("a", 0.))]);
        assert_eq!(place(&[unseen(at("a", 5.))]), 0);
        assert_eq!(place(&[at("a", 5.)]), 1);
        assert_eq!(place(&[unseen(at("a", 5.))]), 1);
        assert_eq!(place(&[]), 0);
    }
}

#[test]
fn streaming_keeps_eye_order_and_pass_names() {
    let mut solids = Solids::new();
    let shape = solids.shape(exact_game_3d::Shape::cuboid(Vec3::ONE));
    let material = solids.material(exact_game_3d::Material::new([1.; 3]));
    let model = Model::new(Pose::IDENTITY, shape, material);
    let mut scene = Scene::new(solids).unwrap();
    let eyes = [128, 192].map(|width| {
        EyeCamera::frustum(Pose::IDENTITY, [-1., 1., -1., 1.], 0.04, [width; 2]).unwrap()
    });
    scene.record_pass_names();
    let mut widths = Vec::new();
    scene
        .each_frame(eyes, &[model], Output::Readback, |frame| {
            let Some(Command::CreateTexture(_, desc)) = frame.commands.first() else {
                return Err("missing eye texture".into());
            };
            widths.push(desc.size.width);
            Ok(())
        })
        .unwrap();
    assert_eq!(widths, [128, 192]);
    for names in scene.pass_names().unwrap() {
        assert!(names.iter().any(|name| name == "post.scene"));
        assert!(names.iter().any(|name| name == "post_fragment_6"));
        assert!(!names.iter().any(|name| name == "post.encoded"));
    }
}

#[test]
fn single_sample_commands_cannot_qualify_as_multisampled() {
    let frames = bake_frames(Output::Shared).unwrap();
    let verify = |count| {
        let mut check = Samples::default();
        (frames.iter().enumerate()).try_for_each(|(eye, frame)| check.verify(eye, frame, count))
    };
    verify(SampleCount::One).unwrap();
    for count in [SampleCount::Two, SampleCount::Four] {
        assert!(verify(count).is_err());
    }
}

// Stage presents only a sun. Remove the zero contributions so the driver can
// eliminate the second BRDF, environment lookup and distance fog. Match just
// those statements, including the model variant's occlusion multiplier.
fn sun_only(src: &str) -> Result<String, String> {
    const MODEL_AMBIENT: &str = "c += ambient * l[4].w * m[5].w;";
    let ambient = if src.contains(MODEL_AMBIENT) {
        MODEL_AMBIENT
    } else {
        "c += ambient * l[4].w;"
    };
    let mut text = src.to_owned();
    for term in [
        "c += lit_direct(n, v, l[2].xyz, l[3].rgb * l[2].w, base, metallic, alpha);",
        ambient,
        "c = mix(c, l[5].rgb, 1.0 - exp(-optical));",
    ] {
        let start = text
            .find(term)
            .ok_or_else(|| format!("missing Exact3 lighting term: {term}"))?;
        text.replace_range(start..start + term.len(), "");
    }
    Ok(text)
}

#[test]
fn native_lighting_keeps_emission_and_shadowed_sun() {
    let frames = bake_frames(Output::Shared).unwrap();
    let src = frames
        .iter()
        .flat_map(|frame| {
            frame.commands.iter().filter_map(|cmd| {
                let Command::CreateShaderModule(_, span, _) = cmd else {
                    return None;
                };
                let i = span.offset as usize;
                std::str::from_utf8(&frame.bytes[i..i + span.length as usize]).ok()
            })
        })
        .find(|text| text.contains("fn lit_shade("))
        .unwrap();
    let lit = shader_source(src, Output::Shared).unwrap();
    assert!(lit.contains("var c = m[1].rgb;"));
    assert!(lit.contains("l[0].xyz, l[1].rgb * l[0].w, base, metallic, alpha) * sun;"));
    assert!(!lit.contains("c += lit_direct(n, v, l[2]"));
    assert!(!lit.contains("c += ambient"));
    assert!(!lit.contains("c = mix(c, l[5]"));
    assert!(shader_source(&src.replace("ambient *", "ambient +"), Output::Shared).is_err());
}

#[test]
fn optional_lighting_preserves_the_custom_baker_key() {
    use exact_game_3d::{Material, Shape, SurfacePattern};

    let eye = EyeCamera::frustum(Pose::IDENTITY, [-1., 1., -1., 1.], 0.04, [256, 256]).unwrap();
    let check = |configure: fn(&mut Solids), material| {
        let mut solids = Solids::new();
        configure(&mut solids);
        let model = Model::new(
            Pose {
                translation: Vec3::new(0., 0., -3.),
                ..Pose::IDENTITY
            },
            solids.shape(Shape::cuboid(Vec3::ONE)),
            solids.material(material),
        );
        let mut scene = Scene::new(solids).unwrap();
        let src = scene
            .renderer
            .shaders()
            .into_iter()
            .find(|shader| shader.text.contains("fn lit_shade("))
            .unwrap()
            .text;
        let expected = exact_gpu_manifest::shader_text_key(&src);
        assert_eq!(shader_source(&src, Output::Shared).unwrap(), src);
        let frames = scene.frames([eye; 2], &[model], Output::Shared).unwrap();
        assert!(frames.iter().flat_map(|f| &f.commands).any(|cmd| {
            matches!(cmd, Command::CreateBakedShaderModule(_, key, _) if *key == expected)
        }));
    };
    let plain = Material::new([1.; 3]);
    check(
        Solids::<()>::effects,
        plain.pattern(SurfacePattern::Stone, 1., 0.),
    );
    check(Solids::<()>::effects_without_patterns, plain);
    check(Solids::<()>::diffuse_bounce, plain);
}

// Exact3 normally encodes sRGB into its UNORM target. The final OpenXR
// presentation draw already encodes on write to the borrowed sRGB image.
// Output linear values to the sRGB attachment. Refuse unexpected shader changes.
pub fn shader_source(src: &str, output: Output) -> Result<std::borrow::Cow<'_, str>, String> {
    const ENCODE:&str="return select(effected, vec4f(post_linear_to_srgb(effected.rgb), effected.a), stepped.z != 0u);";
    if src.contains("fn lit_shade(") {
        // Exact's effects and diffuse bounce replace the stock fog or ambient
        // expression. Keep their full shader and custom manifest key intact.
        if src.contains("fx_fog_factor(optical, far)") || src.contains("lit_bounce(in.world, n,") {
            return Ok(Cow::Borrowed(src));
        }
        return sun_only(src).map(Cow::Owned);
    }
    if output == Output::Shared && src.contains("fn post_vertex") {
        if !src.contains(ENCODE) {
            return Err("unknown Exact3 post colour conversion".into());
        }
        Ok(src.replace(ENCODE, "return effected;").into())
    } else {
        Ok(src.into())
    }
}
/// Obtain the pinned Solids and post pipelines for the offline baker.
pub fn bake_frames(output: Output) -> Result<[Frame; 2], String> {
    bake_variant(output, None, SampleCount::One, &[])
}
pub fn bake_variant(
    output: Output,
    pack: Option<Assets<'_>>,
    samples: SampleCount,
    objects: &[Rigid],
) -> Result<[Frame; 2], String> {
    let mut solids = Solids::new();
    let shape = solids.shape(exact_game_3d::Shape::cuboid(Vec3::ONE));
    let material = solids.material(exact_game_3d::Material::new([1.; 3]));
    let model = Model::new(
        Pose {
            translation: Vec3::new(0., 0., -3.),
            ..Pose::IDENTITY
        },
        shape,
        material,
    );
    let eye = EyeCamera::frustum(Pose::IDENTITY, [-1., 1., -1., 1.], 0.04, [256, 256]).unwrap();
    let mut scene = Scene::build(solids, samples, pack)?;
    scene.place(objects)?;
    let mut pair = Vec::with_capacity(2);
    scene.source([eye; 2], &[model], output, |frame| {
        pair.push(frame);
        Ok(())
    })?;
    pair.try_into().map_err(|_| "missing eye frame".into())
}
