//! The runtime's own models of the controllers in use, through
//! XR_EXT_render_model and XR_EXT_interaction_render_model.
use super::{controls, xr, Headset};
use exact_game_xr::XrPose;
use std::sync::{Arc, Mutex};
use xr::sys::{self, Handle as _};

/// A controller's glTF binary. The runtime's license covers drawing it, not
/// shipping it, so keep it in memory.
pub struct ControllerAsset {
    /// Identifies the bytes: two controllers may share an asset.
    pub id: [u8; 16],
    pub glb: Vec<u8>,
    /// Names of the glTF nodes that move, in the order of [`ControllerModel::nodes`].
    pub names: Vec<String>,
}

#[derive(Clone)]
pub struct ControllerModel {
    pub asset: Arc<ControllerAsset>,
    /// The model's origin in the hand's grip space. None while it is not
    /// tracked, which is how the runtime says not to draw it.
    pub at: Option<XrPose>,
    /// Each moving node's place in its parent, or None while it is hidden. It
    /// replaces the glTF node's translation and rotation. Empty when the
    /// runtime has no state to report.
    pub nodes: Vec<Option<XrPose>>,
}

/// The models by hand, left then right, renewed before each render callback.
#[derive(Clone, Default)]
pub struct ControllerModels(Arc<Mutex<[Option<ControllerModel>; 2]>>);

impl ControllerModels {
    pub fn hands(&self) -> [Option<ControllerModel>; 2] {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set(&self, hands: [Option<ControllerModel>; 2]) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = hands;
    }
}

impl Headset {
    /// The runtime's controller models, where it offers them. Obtain before
    /// starting the stereo loop and read inside the render callback.
    pub fn controller_models(&self) -> Option<ControllerModels> {
        self.controller_models.clone()
    }
}

/// Ask for the extensions, all three of which the runtime must have.
#[cfg(any(target_os = "android", test))]
pub(crate) fn enable(available: &xr::ExtensionSet, enabled: &mut xr::ExtensionSet) {
    if available.ext_uuid && available.ext_render_model && available.ext_interaction_render_model {
        enabled.ext_uuid = true;
        enabled.ext_render_model = true;
        enabled.ext_interaction_render_model = true;
    }
}

type Result<T> = std::result::Result<T, String>;

fn check(call: &str, result: sys::Result) -> Result<()> {
    if result.into_raw() < 0 {
        return Err(format!("{call}: {result}"));
    }
    Ok(())
}

struct Api {
    model: xr::raw::RenderModelEXT,
    interaction: xr::raw::InteractionRenderModelEXT,
}

struct Model {
    raw: sys::RenderModelEXT,
    destroy: sys::pfn::DestroyRenderModelEXT,
}
impl Drop for Model {
    fn drop(&mut self) {
        // SAFETY: Created by `Source::load` and destroyed once, before its session.
        unsafe { (self.destroy)(self.raw) };
    }
}

struct AssetHandle {
    raw: sys::RenderModelAssetEXT,
    destroy: sys::pfn::DestroyRenderModelAssetEXT,
}
impl Drop for AssetHandle {
    fn drop(&mut self) {
        // SAFETY: As above.
        unsafe { (self.destroy)(self.raw) };
    }
}

struct Loaded {
    id: sys::RenderModelIdEXT,
    // Dropped before the model it belongs to.
    space: xr::Space,
    handle: Model,
    asset: Arc<ControllerAsset>,
    hand: Option<usize>,
    states: Vec<sys::RenderModelNodeStateEXT>,
}

/// Attempts at a model whose asset the runtime does not have ready yet, and
/// how many frames apart.
const TRIES: u32 = 20;
const RETRY: u32 = 45;

/// Reads the models inside the frame loop.
pub(crate) struct Source {
    api: Api,
    hands: [sys::Path; 2],
    shared: ControllerModels,
    loaded: Vec<Loaded>,
    stale: bool,
    tries: u32,
    wait: u32,
}

impl Source {
    pub(crate) fn new(
        instance: &xr::Instance,
        hands: [xr::Path; 2],
        shared: ControllerModels,
    ) -> Option<Self> {
        let exts = instance.exts();
        Some(Self {
            api: Api {
                model: exts.ext_render_model?,
                interaction: exts.ext_interaction_render_model?,
            },
            hands,
            shared,
            loaded: vec![],
            stale: true,
            tries: 0,
            wait: 0,
        })
    }

    /// The runtime changed which controllers or models are in use.
    pub(crate) fn changed(&mut self) {
        self.stale = true;
        self.tries = 0;
        self.wait = 0;
    }

    /// Call after the frame's `xrSyncActions`, which the runtime needs before
    /// it lists any model.
    pub(crate) fn update<G>(
        &mut self,
        session: &xr::Session<G>,
        grips: &[xr::Space; 2],
        time: xr::Time,
    ) {
        self.wait = self.wait.saturating_sub(1);
        if self.stale && self.wait == 0 {
            self.stale = false;
            if let Err(e) = self.refresh(session) {
                self.tries += 1;
                self.stale = self.tries < TRIES;
                self.wait = RETRY;
                super::log(!self.stale, &format!("controller models: {e}"));
            }
        }
        let mut hands: [Option<ControllerModel>; 2] = [None, None];
        for model in &mut self.loaded {
            // A controller can change hands, or find its hand late, without an event.
            let hand = self.api.hand(&model.handle, &self.hands).unwrap_or(None);
            if hand != model.hand {
                model.hand = hand;
                super::log(
                    false,
                    &format!(
                        "controller models: {} hand, {} bytes, moving {:?}",
                        hand.map_or("no", |i| ["left", "right"][i]),
                        model.asset.glb.len(),
                        model.asset.names
                    ),
                );
            }
            let Some(hand) = hand else { continue };
            let at = model
                .space
                .locate(&grips[hand], time)
                .ok()
                .filter(|at| {
                    at.location_flags.contains(
                        xr::SpaceLocationFlags::POSITION_VALID
                            | xr::SpaceLocationFlags::ORIENTATION_VALID
                            | xr::SpaceLocationFlags::POSITION_TRACKED
                            | xr::SpaceLocationFlags::ORIENTATION_TRACKED,
                    ) && controls::valid_pose(at.pose)
                })
                .map(|at| controls::pose(at.pose));
            // While one controller replaces another, show the one with a place.
            if hands[hand]
                .as_ref()
                .is_some_and(|m| m.at.is_some() || at.is_none())
            {
                continue;
            }
            hands[hand] = Some(ControllerModel {
                asset: model.asset.clone(),
                at,
                nodes: self.api.nodes(model, time),
            });
        }
        self.shared.set(hands);
    }

    fn refresh<G>(&mut self, session: &xr::Session<G>) -> Result<()> {
        let ids = self.api.list(session)?;
        self.loaded.retain(|m| ids.contains(&m.id));
        let mut failed = None;
        for id in ids {
            if self.loaded.iter().any(|m| m.id == id) {
                continue;
            }
            match self.load(session, id) {
                Ok(model) => self.loaded.push(model),
                Err(e) => failed = Some(e),
            }
        }
        failed.map_or(Ok(()), Err)
    }

    fn load<G>(&self, session: &xr::Session<G>, id: sys::RenderModelIdEXT) -> Result<Loaded> {
        let api = &self.api.model;
        let info = sys::RenderModelCreateInfoEXT {
            ty: sys::RenderModelCreateInfoEXT::TYPE,
            next: std::ptr::null(),
            render_model_id: id,
            gltf_extension_count: 0,
            gltf_extensions: std::ptr::null(),
        };
        let mut raw = sys::RenderModelEXT::NULL;
        // SAFETY: The session is live and the extension enabled for all calls
        // here. Every structure is complete and outlives its call.
        let created = unsafe { (api.create_render_model)(session.as_raw(), &info, &mut raw) };
        check("create", created)?;
        let handle = Model {
            raw,
            destroy: api.destroy_render_model,
        };
        let info = sys::RenderModelPropertiesGetInfoEXT {
            ty: sys::RenderModelPropertiesGetInfoEXT::TYPE,
            next: std::ptr::null(),
        };
        let mut properties = sys::RenderModelPropertiesEXT {
            ty: sys::RenderModelPropertiesEXT::TYPE,
            next: std::ptr::null_mut(),
            cache_id: sys::UuidEXT { data: [0; 16] },
            animatable_node_count: 0,
        };
        // SAFETY: As above.
        let read = unsafe { (api.get_render_model_properties)(raw, &info, &mut properties) };
        check("properties", read)?;
        let known = self
            .loaded
            .iter()
            .find(|m| m.asset.id == properties.cache_id.data)
            .map(|m| m.asset.clone());
        let asset = match known {
            Some(asset) => asset,
            None => Arc::new(self.api.asset(session, &properties)?),
        };
        let info = sys::RenderModelSpaceCreateInfoEXT {
            ty: sys::RenderModelSpaceCreateInfoEXT::TYPE,
            next: std::ptr::null(),
            render_model: raw,
        };
        let mut space = sys::Space::NULL;
        // SAFETY: As above.
        let created =
            unsafe { (api.create_render_model_space)(session.as_raw(), &info, &mut space) };
        check("space", created)?;
        Ok(Loaded {
            id,
            // SAFETY: The handle was just created for this session and is owned here.
            space: unsafe { xr::Space::reference_from_raw(session.clone(), space) },
            handle,
            states: vec![Default::default(); asset.names.len()],
            asset,
            hand: None,
        })
    }
}

impl Api {
    fn list<G>(&self, session: &xr::Session<G>) -> Result<Vec<sys::RenderModelIdEXT>> {
        let info = sys::InteractionRenderModelIdsEnumerateInfoEXT {
            ty: sys::InteractionRenderModelIdsEnumerateInfoEXT::TYPE,
            next: std::ptr::null(),
        };
        let list = self.interaction.enumerate_interaction_render_model_ids;
        let mut count = 0;
        // SAFETY: The two-call idiom, with a buffer of the stated size.
        unsafe {
            check(
                "list",
                list(session.as_raw(), &info, 0, &mut count, std::ptr::null_mut()),
            )?;
            let mut ids = vec![sys::RenderModelIdEXT::default(); count as usize];
            if count > 0 {
                check(
                    "list",
                    list(session.as_raw(), &info, count, &mut count, ids.as_mut_ptr()),
                )?;
                ids.truncate(count as usize);
            }
            Ok(ids)
        }
    }

    fn asset<G>(
        &self,
        session: &xr::Session<G>,
        properties: &sys::RenderModelPropertiesEXT,
    ) -> Result<ControllerAsset> {
        let api = &self.model;
        let info = sys::RenderModelAssetCreateInfoEXT {
            ty: sys::RenderModelAssetCreateInfoEXT::TYPE,
            next: std::ptr::null(),
            cache_id: properties.cache_id,
        };
        let mut raw = sys::RenderModelAssetEXT::NULL;
        // SAFETY: The session is live. Every structure is complete, each buffer
        // has the stated size and all outlive their calls.
        let created = unsafe { (api.create_render_model_asset)(session.as_raw(), &info, &mut raw) };
        check("asset", created)?;
        let _asset = AssetHandle {
            raw,
            destroy: api.destroy_render_model_asset,
        };
        let info = sys::RenderModelAssetDataGetInfoEXT {
            ty: sys::RenderModelAssetDataGetInfoEXT::TYPE,
            next: std::ptr::null(),
        };
        let mut data = sys::RenderModelAssetDataEXT {
            ty: sys::RenderModelAssetDataEXT::TYPE,
            next: std::ptr::null_mut(),
            buffer_capacity_input: 0,
            buffer_count_output: 0,
            buffer: std::ptr::null_mut(),
        };
        // SAFETY: As above.
        check("asset size", unsafe {
            (api.get_render_model_asset_data)(raw, &info, &mut data)
        })?;
        let mut glb = vec![0; data.buffer_count_output as usize];
        data.buffer_capacity_input = data.buffer_count_output;
        data.buffer = glb.as_mut_ptr();
        // SAFETY: As above.
        check("asset data", unsafe {
            (api.get_render_model_asset_data)(raw, &info, &mut data)
        })?;
        glb.truncate(data.buffer_count_output as usize);

        let mut nodes = vec![
            sys::RenderModelAssetNodePropertiesEXT {
                unique_name: [0; sys::MAX_RENDER_MODEL_ASSET_NODE_NAME_SIZE_EXT],
            };
            properties.animatable_node_count as usize
        ];
        if !nodes.is_empty() {
            let info = sys::RenderModelAssetPropertiesGetInfoEXT {
                ty: sys::RenderModelAssetPropertiesGetInfoEXT::TYPE,
                next: std::ptr::null(),
            };
            let mut out = sys::RenderModelAssetPropertiesEXT {
                ty: sys::RenderModelAssetPropertiesEXT::TYPE,
                next: std::ptr::null_mut(),
                node_property_count: properties.animatable_node_count,
                node_properties: nodes.as_mut_ptr(),
            };
            // SAFETY: As above.
            check("node names", unsafe {
                (api.get_render_model_asset_properties)(raw, &info, &mut out)
            })?;
        }
        let names = nodes
            .iter()
            .map(|node| {
                let bytes: Vec<u8> = node
                    .unique_name
                    .iter()
                    .map(|c| c.to_ne_bytes()[0])
                    .take_while(|&c| c != 0)
                    .collect();
                String::from_utf8_lossy(&bytes).into_owned()
            })
            .collect();
        Ok(ControllerAsset {
            id: properties.cache_id.data,
            glb,
            names,
        })
    }

    fn hand(&self, model: &Model, hands: &[sys::Path; 2]) -> Result<Option<usize>> {
        let info = sys::InteractionRenderModelTopLevelUserPathGetInfoEXT {
            ty: sys::InteractionRenderModelTopLevelUserPathGetInfoEXT::TYPE,
            next: std::ptr::null(),
            top_level_user_path_count: 2,
            top_level_user_paths: hands.as_ptr(),
        };
        let mut path = sys::Path::NULL;
        // SAFETY: The model is live and `hands` holds the two stated paths.
        check("hand", unsafe {
            (self.interaction.get_render_model_pose_top_level_user_path)(
                model.raw, &info, &mut path,
            )
        })?;
        Ok(hands.iter().position(|&hand| hand == path))
    }

    fn nodes(&self, model: &mut Loaded, time: xr::Time) -> Vec<Option<XrPose>> {
        if model.states.is_empty() {
            return vec![];
        }
        let info = sys::RenderModelStateGetInfoEXT {
            ty: sys::RenderModelStateGetInfoEXT::TYPE,
            next: std::ptr::null(),
            display_time: time,
        };
        let mut state = sys::RenderModelStateEXT {
            ty: sys::RenderModelStateEXT::TYPE,
            next: std::ptr::null_mut(),
            node_state_count: model.states.len() as u32,
            node_states: model.states.as_mut_ptr(),
        };
        // SAFETY: The model is live and `states` has the stated length.
        let read =
            unsafe { (self.model.get_render_model_state)(model.handle.raw, &info, &mut state) };
        if read.into_raw() < 0
            || model
                .states
                .iter()
                .any(|s| !controls::valid_pose(s.node_pose))
        {
            return vec![];
        }
        model
            .states
            .iter()
            .map(|s| bool::from(s.is_visible).then(|| controls::pose(s.node_pose)))
            .collect()
    }
}

#[cfg(test)]
#[path = "models_tests.rs"]
mod tests;
