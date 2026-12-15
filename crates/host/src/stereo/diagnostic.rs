//! Keep the caller on Windows validation errors. Exact3's ordinary messenger
//! remains responsible for reporting and rejecting the submission.
use ash::{ext::debug_utils, vk};

pub(super) struct Trace {
    api: debug_utils::Instance,
    messenger: vk::DebugUtilsMessengerEXT,
    _loader: ash::Entry,
}

impl Trace {
    /// SAFETY: attach only to our validated device, which enables debug utils.
    /// The caller keeps its instance live until the frame loop returns.
    pub(super) unsafe fn attach(raw: vk::Instance) -> Result<Self, String> {
        // SAFETY: use the same Vulkan loader and live instance as the executor.
        let loader = unsafe { ash::Entry::load() }.map_err(|e| e.to_string())?;
        let instance = unsafe { ash::Instance::load(loader.static_fn(), raw) };
        let api = debug_utils::Instance::new(&loader, &instance);
        let info = vk::DebugUtilsMessengerCreateInfoEXT::default()
            .message_severity(vk::DebugUtilsMessageSeverityFlagsEXT::ERROR)
            .message_type(vk::DebugUtilsMessageTypeFlagsEXT::VALIDATION)
            .pfn_user_callback(Some(trace));
        // SAFETY: static callback without user data. No callback takes ownership.
        let messenger = unsafe { api.create_debug_utils_messenger(&info, None) }
            .map_err(|e| format!("install validation trace: {e:?}"))?;
        Ok(Self {
            api,
            messenger,
            _loader: loader,
        })
    }
}
impl Drop for Trace {
    fn drop(&mut self) {
        // SAFETY: the frame loop holds the live device and owns this messenger.
        unsafe { self.api.destroy_debug_utils_messenger(self.messenger, None) };
    }
}

unsafe extern "system" fn trace(
    _: vk::DebugUtilsMessageSeverityFlagsEXT,
    _: vk::DebugUtilsMessageTypeFlagsEXT,
    info: *const vk::DebugUtilsMessengerCallbackDataEXT<'_>,
    _: *mut std::ffi::c_void,
) -> vk::Bool32 {
    let _ = std::panic::catch_unwind(|| {
        // SAFETY: Vulkan supplies live callback data for the duration of this call.
        let id = unsafe { (*info).message_id_number };
        eprintln!("Vulkan diagnostic {id:#x} {}", modules());
    });
    vk::FALSE
}

// A symbol-free trace still distinguishes the executable, loader and runtime.
// Log only module-relative offsets. Never log full paths or absolute addresses.
fn modules() -> String {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn RtlCaptureStackBackTrace(
            skip: u32,
            count: u32,
            out: *mut *mut c_void,
            hash: *mut u32,
        ) -> u16;
        fn GetModuleHandleExW(flags: u32, name: *const u16, module: *mut *mut c_void) -> i32;
        fn GetModuleFileNameW(module: *mut c_void, name: *mut u16, len: u32) -> u32;
    }
    let mut frames = [std::ptr::null_mut(); 62];
    let mut trace = Vec::new();
    // SAFETY: the output counts are bounded by the arrays. FROM_ADDRESS and
    // UNCHANGED_REFCOUNT look up code on the active stack without owning it.
    unsafe {
        let n = RtlCaptureStackBackTrace(
            0,
            frames.len() as u32,
            frames.as_mut_ptr(),
            std::ptr::null_mut(),
        );
        for frame in &frames[..n as usize] {
            let mut module = std::ptr::null_mut();
            if GetModuleHandleExW(4 | 2, frame.cast(), &mut module) == 0 {
                continue;
            }
            let mut name = [0u16; 1024];
            let len = GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) as usize;
            if len == 0 || len >= name.len() {
                continue;
            }
            let full = String::from_utf16_lossy(&name[..len]);
            let short = full.rsplit(['\\', '/']).next().unwrap_or("?");
            trace.push(format!(
                "{}+{:x}",
                short,
                (*frame as usize).wrapping_sub(module as usize)
            ));
        }
    }
    trace.join(" ")
}
#[test]
fn stack_labels_callers_without_local_paths() {
    let trace = modules();
    assert!(trace.contains(".exe+"));
    assert!(!trace.contains(['\\', '/']));
}
