//! A presentation-only Exact world. The application owns simulation time,
//! input and rollback. Eye poses never enter its deterministic state.
use super::Projection;
use exact_game_3d::{MaterialId, ShapeId, Solid, Solids, Sun};
use exact_game_core::{
    components,
    math::{Pose, Vec2, Vec3},
    Camera, Data, Game, Identity, Input, Lens, Present, Read, Registration, Settings, Sim, View,
    ViewId, ViewTick, World,
};
use exact_game_quest_vulkan::{gpu::*, EyeCamera};
use exact_game_render_core::{Place, Renderer, TARGET_FORMAT};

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
    eyes: [LensData; 2],
    #[data(owned)]
    models: Vec<Model>,
}
components! {resources:[Display],}
struct Stage;
impl Game for Stage {
    type Args = ();
    fn registration() -> Registration {
        Registration::new()
            .list(list())
            .list(exact_game_3d::list())
            .list(exact_game_render_core::list())
    }
    fn setup(w: &mut World, _: &()) {
        w.insert_resource(Display {
            eyes: [LensData {
                pose: Pose::IDENTITY,
                shift: Vec2::ZERO,
                near: 0.04,
                fov: 1.,
            }; 2],
            models: Vec::new(),
        });
    }
    fn tick(_: &mut World, _: &Input, _: &()) {}
    fn present(w: &Read, p: &mut Present, _: &Settings) {
        p.global(|out| {
            out.instance("sun")
                .look(Sun::new(Vec3::new(-0.3, -0.7, -1.).normalize_or_zero(), 4.));
            for (i, m) in w.resource::<Display>().models.iter().enumerate() {
                out.instance(&(i as u32))
                    .look(Place(m.pose))
                    .look(Solid::new(ShapeId(m.shape), MaterialId(m.material)));
            }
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
pub struct Scene {
    sim: Sim,
    renderer: Renderer,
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
        let mut renderer = Renderer::new(Capabilities::BASE_INSTANCE, 1, 1);
        renderer.add(solids);
        renderer.add(exact_game_post::Post::builtins().lit());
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
            sim: Sim::new::<Stage>((), 1, Identity::default()).map_err(|e| format!("{e:?}"))?,
            renderer,
            views: [
                view(0),
                view(1).with_anchor("right", exact_game_core::Rect::default()),
            ],
            targets: None,
        })
    }
    /// Submit both frames in order on the same device. Each view owns its colour
    /// texture. A size change retires the old allocation on that device's queue.
    pub fn frames(
        &mut self,
        eyes: [EyeCamera; 2],
        models: &[Model],
        output: Output,
    ) -> Result<[Frame; 2], String> {
        let mut frames = self.source(eyes, models, output)?;
        for frame in &mut frames {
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
        }
        Ok(frames)
    }
    fn source(
        &mut self,
        eyes: [EyeCamera; 2],
        models: &[Model],
        output: Output,
    ) -> Result<[Frame; 2], String> {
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
        self.targets = Some((sizes, base, output));
        self.sim.edit(|w| {
            let mut display = w.resource_mut::<Display>();
            display.eyes = fits.map(Into::into);
            display.models.clear();
            display.models.extend_from_slice(models);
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
        Ok(std::array::from_fn(|i| {
            let target = Handle::new(base + i as u32, 1);
            let mut f = self.renderer.frame(
                &self.sim,
                &self.views[i],
                1.,
                PresentTarget::SharedTexture(target),
            );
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
            f
        }))
    }
}

// Exact3 normally encodes sRGB into its UNORM target. The final OpenXR
// presentation draw already encodes on write to the borrowed sRGB image.
// Output linear values to the sRGB attachment. Refuse unexpected shader changes.
pub fn shader_source(src: &str, output: Output) -> Result<std::borrow::Cow<'_, str>, String> {
    const ENCODE:&str="return select(effected, vec4f(post_linear_to_srgb(effected.rgb), effected.a), stepped.z != 0u);";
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
    Scene::new(solids)?.source([eye; 2], &[model], output)
}
