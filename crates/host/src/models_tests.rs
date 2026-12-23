//! A made-up runtime that hands out one controller, to run the calls against.
use super::*;
use std::ffi::{c_char, CStr};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use sys::Result as Code;

const GLB: &[u8] = b"glTF bytes";
const RIGHT: u64 = 2;
/// Handles made and not yet destroyed, and assets read.
static LIVE: AtomicU32 = AtomicU32::new(0);
static READS: AtomicU32 = AtomicU32::new(0);
/// The runtime has the asset, and still lists the controller.
static READY: AtomicU32 = AtomicU32::new(0);
static LISTED: AtomicU32 = AtomicU32::new(1);
/// The path of the hand that holds the controller, and untracked models
/// among the next ones located.
static HELD: AtomicU32 = AtomicU32::new(0);
static LOST: AtomicU32 = AtomicU32::new(0);

extern "system" fn succeed() -> Code {
    Code::SUCCESS
}

extern "system" fn close(_: u64) -> Code {
    LIVE.fetch_sub(1, Relaxed);
    Code::SUCCESS
}

/// Hands out handle 7, for the calls that take a session and a structure.
unsafe extern "system" fn make(
    _: sys::Session,
    info: *const sys::BaseInStructure,
    out: *mut u64,
) -> Code {
    if unsafe { (*info).ty } == sys::RenderModelAssetCreateInfoEXT::TYPE && READY.load(Relaxed) == 0
    {
        return Code::ERROR_RENDER_MODEL_ASSET_UNAVAILABLE_EXT;
    }
    LIVE.fetch_add(1, Relaxed);
    unsafe { *out = 7 };
    Code::SUCCESS
}

unsafe extern "system" fn list(
    _: sys::Session,
    _: *const sys::InteractionRenderModelIdsEnumerateInfoEXT,
    room: u32,
    count: *mut u32,
    ids: *mut sys::RenderModelIdEXT,
) -> Code {
    let listed = LISTED.load(Relaxed);
    unsafe { *count = listed };
    if room > 0 && listed > 0 {
        for i in 0..listed as usize {
            unsafe { *ids.add(i) = sys::RenderModelIdEXT::from_raw(3 + i as u64) };
        }
    }
    Code::SUCCESS
}

unsafe extern "system" fn properties(
    _: sys::RenderModelEXT,
    _: *const sys::RenderModelPropertiesGetInfoEXT,
    out: *mut sys::RenderModelPropertiesEXT,
) -> Code {
    unsafe {
        assert_eq!((*out).ty, sys::RenderModelPropertiesEXT::TYPE);
        (*out).cache_id.data = [9; 16];
        (*out).animatable_node_count = 2;
    }
    Code::SUCCESS
}

unsafe extern "system" fn data(
    _: sys::RenderModelAssetEXT,
    _: *const sys::RenderModelAssetDataGetInfoEXT,
    out: *mut sys::RenderModelAssetDataEXT,
) -> Code {
    let out = unsafe { &mut *out };
    out.buffer_count_output = GLB.len() as u32;
    if out.buffer_capacity_input > 0 {
        READS.fetch_add(1, Relaxed);
        unsafe { out.buffer.copy_from(GLB.as_ptr(), GLB.len()) };
    }
    Code::SUCCESS
}

unsafe extern "system" fn names(
    _: sys::RenderModelAssetEXT,
    _: *const sys::RenderModelAssetPropertiesGetInfoEXT,
    out: *mut sys::RenderModelAssetPropertiesEXT,
) -> Code {
    let out = unsafe { &mut *out };
    assert_eq!(out.node_property_count, 2);
    let nodes = unsafe { std::slice::from_raw_parts_mut(out.node_properties, 2) };
    for (node, name) in nodes.iter_mut().zip([c"trigger", c"button_a"]) {
        for (to, from) in node.unique_name.iter_mut().zip(name.to_bytes()) {
            *to = *from as c_char;
        }
    }
    Code::SUCCESS
}

unsafe extern "system" fn hand(
    _: sys::RenderModelEXT,
    info: *const sys::InteractionRenderModelTopLevelUserPathGetInfoEXT,
    path: *mut sys::Path,
) -> Code {
    unsafe {
        assert_eq!((*info).top_level_user_path_count, 2);
        *path = sys::Path::from_raw(HELD.load(Relaxed).into());
    }
    Code::SUCCESS
}

unsafe extern "system" fn state(
    _: sys::RenderModelEXT,
    info: *const sys::RenderModelStateGetInfoEXT,
    out: *mut sys::RenderModelStateEXT,
) -> Code {
    assert_eq!(unsafe { (*info).display_time }.as_nanos(), 5);
    let out = unsafe { &mut *out };
    assert_eq!(out.node_state_count, 2);
    let states = unsafe { std::slice::from_raw_parts_mut(out.node_states, 2) };
    for (state, visible) in states.iter_mut().zip([true, false]) {
        state.node_pose = xr::Posef::IDENTITY;
        state.node_pose.position.z = 0.25;
        state.is_visible = visible.into();
    }
    Code::SUCCESS
}

unsafe extern "system" fn locate(
    _: sys::Space,
    _: sys::Space,
    _: sys::Time,
    out: *mut sys::SpaceLocation,
) -> Code {
    let mut flags =
        sys::SpaceLocationFlags::POSITION_VALID | sys::SpaceLocationFlags::ORIENTATION_VALID;
    if LOST.load(Relaxed) > 0 {
        LOST.fetch_sub(1, Relaxed);
    } else {
        flags |= sys::SpaceLocationFlags::POSITION_TRACKED
            | sys::SpaceLocationFlags::ORIENTATION_TRACKED;
    }
    unsafe {
        (*out).location_flags = flags;
        (*out).pose = xr::Posef::IDENTITY;
        (*out).pose.position.x = 0.5;
    }
    Code::SUCCESS
}

unsafe extern "system" fn find(
    _: sys::Instance,
    name: *const c_char,
    out: *mut Option<sys::pfn::VoidFunction>,
) -> Code {
    let name = unsafe { CStr::from_ptr(name) }.to_str().unwrap();
    let call = match name {
        "xrCreateRenderModelEXT"
        | "xrCreateRenderModelAssetEXT"
        | "xrCreateRenderModelSpaceEXT" => make as *const (),
        "xrDestroyRenderModelEXT" | "xrDestroyRenderModelAssetEXT" | "xrDestroySpace" => {
            close as *const ()
        }
        "xrEnumerateInteractionRenderModelIdsEXT" => list as *const (),
        "xrGetRenderModelPropertiesEXT" => properties as *const (),
        "xrGetRenderModelAssetDataEXT" => data as *const (),
        "xrGetRenderModelAssetPropertiesEXT" => names as *const (),
        "xrGetRenderModelPoseTopLevelUserPathEXT" => hand as *const (),
        "xrGetRenderModelStateEXT" => state as *const (),
        "xrLocateSpace" => locate as *const (),
        _ => succeed as *const (),
    };
    // SAFETY: The caller casts it back to the type of the call it named.
    unsafe {
        *out = Some(std::mem::transmute::<*const (), sys::pfn::VoidFunction>(
            call,
        ))
    };
    Code::SUCCESS
}

#[test]
fn reads_poses_and_releases_the_controllers_in_use() {
    let mut available = xr::ExtensionSet::default();
    available.ext_render_model = true;
    available.ext_interaction_render_model = true;
    let mut enabled = xr::ExtensionSet::default();
    enable(&available, &mut enabled);
    assert!(!enabled.ext_render_model, "the UUID extension is required");
    available.ext_uuid = true;
    enable(&available, &mut enabled);

    // SAFETY: `find` answers for every function the test reaches.
    let entry = unsafe { xr::Entry::from_get_instance_proc_addr(find, &()) }.unwrap();
    let open = |extensions: &xr::ExtensionSet| {
        let info = xr::ApplicationInfo {
            application_name: "test",
            application_version: 1,
            engine_name: "test",
            engine_version: 1,
            api_version: xr::Version::new(1, 0, 34),
        };
        entry.create_instance(&info, extensions, &[], &()).unwrap()
    };
    let hands = [sys::Path::from_raw(1), sys::Path::from_raw(RIGHT)];
    let shared = ControllerModels::default();
    let plain = open(&Default::default());
    assert!(Source::new(&plain, hands, shared.clone()).is_none());

    let instance = open(&enabled);
    let info = xr::headless::SessionCreateInfo {};
    // SAFETY: A session without graphics borrows nothing.
    let (session, _waiter, _stream) =
        unsafe { instance.create_session::<xr::Headless>(xr::SystemId::from_raw(1), &info) }
            .unwrap();
    let grips = [0; 2].map(|_| {
        LIVE.fetch_add(1, Relaxed);
        // SAFETY: The made-up runtime takes any handle.
        unsafe { xr::Space::reference_from_raw(session.clone(), sys::Space::from_raw(8)) }
    });
    let mut source = Source::new(&instance, hands, shared.clone()).unwrap();
    let time = xr::Time::from_nanos(5);

    // The asset is not ready at first. The failed attempt leaves nothing behind.
    source.update(&session, &grips, time);
    assert!(shared.hands().iter().all(Option::is_none));
    assert_eq!(LIVE.load(Relaxed), 2);
    READY.store(1, Relaxed);
    for _ in 0..RETRY {
        source.update(&session, &grips, time);
    }
    // The runtime says later which hand holds it, without an event.
    assert!(shared.hands().iter().all(Option::is_none));
    HELD.store(RIGHT as u32, Relaxed);
    source.update(&session, &grips, time);
    let [None, Some(right)] = shared.hands() else {
        panic!("expected the right controller alone")
    };
    assert_eq!(right.asset.glb, GLB);
    assert_eq!(right.asset.names, ["trigger", "button_a"]);
    assert_eq!(right.at.unwrap().position.x, 0.5);
    assert_eq!(right.nodes[0].unwrap().position.z, 0.25);
    assert!(right.nodes[1].is_none(), "hidden");
    // The asset handle goes once read. The model and its space stay.
    assert_eq!(LIVE.load(Relaxed), 4);

    source.changed();
    source.update(&session, &grips, time);
    assert_eq!(READS.load(Relaxed), 1, "a known model is not read again");

    LOST.store(1, Relaxed);
    source.update(&session, &grips, time);
    assert!(shared.hands()[1].as_ref().unwrap().at.is_none());

    // Its replacement is there before the first one goes.
    LISTED.store(2, Relaxed);
    LOST.store(1, Relaxed);
    source.changed();
    source.update(&session, &grips, time);
    assert!(shared.hands()[1].as_ref().unwrap().at.is_some());

    LISTED.store(0, Relaxed);
    source.changed();
    source.update(&session, &grips, time);
    assert!(shared.hands().iter().all(Option::is_none));
    assert_eq!(LIVE.load(Relaxed), 2);
}
