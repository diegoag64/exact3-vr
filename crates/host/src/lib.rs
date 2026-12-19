//! Opt-in OpenXR graphics binding for Exact's Vulkan executor.
//! macOS has no OpenXR runtime. There the crate provides only the desktop
//! simulator and the eye camera math it shares with the headset path.
#![deny(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]
#![cfg(any(
    target_os = "android",
    target_os = "linux",
    target_os = "macos",
    windows
))]

#[cfg(not(target_os = "macos"))]
use ash::vk::{self, Handle};
#[cfg(not(target_os = "macos"))]
use exact_gpu_device::Capabilities;
#[cfg(not(target_os = "macos"))]
use exact_gpu_vulkan::{VulkanDevice, VulkanProvider};
#[cfg(not(target_os = "macos"))]
use openxr as xr;

pub use exact_game_xr as input;
/// Reuse the exact command types selected by this host.
#[cfg(not(target_os = "macos"))]
pub use exact_gpu_device as gpu;

#[cfg(windows)]
#[allow(unsafe_code)]
pub mod windows;

#[cfg(all(any(windows, target_os = "macos"), feature = "simulator"))]
pub mod simulator;

#[cfg(any(not(target_os = "macos"), feature = "simulator"))]
mod buttons;
#[cfg(not(target_os = "macos"))]
mod controls;
#[cfg(not(target_os = "macos"))]
mod pulse;

#[cfg(target_os = "android")]
#[allow(unsafe_code)]
pub mod android;
#[cfg(target_os = "android")]
pub use android::log;

#[cfg(not(target_os = "android"))]
pub fn log(error: bool, message: &str) {
    let level = if error { "error" } else { "info" };
    eprintln!("[exact-xr] {level} {message}");
}

mod capture;
pub use capture::Capture;

mod camera;
#[cfg(not(target_os = "macos"))]
mod refresh;
#[cfg(not(target_os = "macos"))]
pub use refresh::TestRefresh;
#[cfg(not(target_os = "macos"))]
mod stereo;
pub use camera::EyeCamera;
#[cfg(not(target_os = "macos"))]
pub use stereo::{Layers, StereoFrame};

#[cfg(not(target_os = "macos"))]
struct Runtime<'a> {
    #[cfg(windows)]
    requires_fences: bool,
    instance: &'a xr::Instance,
    system: xr::SystemId,
    requirements: xr::vulkan::Requirements,
}

#[cfg(not(target_os = "macos"))]
fn negotiate(ceiling: u32, requirements: xr::vulkan::Requirements) -> Result<u32, String> {
    let min = requirements.min_api_version_supported;
    let max = requirements.max_api_version_supported;
    let available = xr::Version::new(
        vk::api_version_major(ceiling) as _,
        vk::api_version_minor(ceiling) as _,
        vk::api_version_patch(ceiling),
    );
    let selected = available.min(max);
    if selected < min || selected < xr::Version::new(1, 1, 0) {
        return Err(format!(
            "no common Vulkan version: OpenXR {min} to {max}, backend 1.1 to {available}"
        ));
    }
    Ok(vk::make_api_version(
        0,
        selected.major().into(),
        selected.minor().into(),
        selected.patch().min(4095),
    ))
}

#[cfg(not(target_os = "macos"))]
fn created<T>(kind: &str, result: xr::Result<Result<T, i32>>) -> Result<T, String> {
    result
        .map_err(|e| format!("OpenXR create Vulkan {kind}: {e}"))?
        .map_err(|e| format!("Vulkan create {kind}: {:?}", vk::Result::from_raw(e)))
}

#[cfg(not(target_os = "macos"))]
// SAFETY: enable2 forwards the backend's original chains, loader and null
// allocators. The application owns the Vulkan objects returned by the runtime.
#[allow(unsafe_code)]
unsafe impl VulkanProvider for Runtime<'_> {
    // VirtualDesktopXR inserts VkPhysicalDeviceTimelineSemaphoreFeatures
    // into the chain passed through XR_KHR_vulkan_enable2.
    #[cfg(windows)]
    fn requires_fences(&self) -> bool {
        self.requires_fences
    }

    #[cfg(target_os = "android")]
    fn instance_extensions(&self) -> &[&std::ffi::CStr] {
        // Quest adds KHR_surface_protected_capabilities during instance creation
        // but omits its dependencies from the application extension list.
        &[
            ash::khr::surface::NAME,
            ash::khr::get_surface_capabilities2::NAME,
        ]
    }

    fn api_version(&self, ceiling: u32) -> Result<u32, String> {
        negotiate(ceiling, self.requirements)
    }
    unsafe fn create_instance(
        &self,
        entry: &ash::Entry,
        info: &vk::InstanceCreateInfo<'_>,
    ) -> Result<vk::Instance, String> {
        // SAFETY: Both bindings use the Vulkan system ABI. The creation chain
        // and loader remain live per VulkanProvider's contract.
        let result = unsafe {
            self.instance.create_vulkan_instance(
                self.system,
                std::mem::transmute::<
                    vk::PFN_vkGetInstanceProcAddr,
                    xr::sys::platform::VkGetInstanceProcAddr,
                >(entry.static_fn().get_instance_proc_addr),
                std::ptr::from_ref(info).cast(),
            )
        };
        Ok(vk::Instance::from_raw(created("instance", result)? as _))
    }
    unsafe fn physical_device(
        &self,
        instance: &ash::Instance,
    ) -> Result<vk::PhysicalDevice, String> {
        // SAFETY: Called with the instance created for this system above.
        let selected = unsafe {
            self.instance
                .vulkan_graphics_device(self.system, instance.handle().as_raw() as _)
        }
        .map_err(|e| format!("OpenXR select Vulkan adapter: {e}"))?;
        Ok(vk::PhysicalDevice::from_raw(selected as _))
    }
    unsafe fn create_device(
        &self,
        entry: &ash::Entry,
        physical: vk::PhysicalDevice,
        info: &vk::DeviceCreateInfo<'_>,
    ) -> Result<vk::Device, String> {
        // SAFETY: Same loader ABI and live chain as above, using the physical
        // device returned by this runtime, after Exact's feature checks.
        let result = unsafe {
            self.instance.create_vulkan_device(
                self.system,
                std::mem::transmute::<
                    vk::PFN_vkGetInstanceProcAddr,
                    xr::sys::platform::VkGetInstanceProcAddr,
                >(entry.static_fn().get_instance_proc_addr),
                physical.as_raw() as _,
                std::ptr::from_ref(info).cast(),
            )
        };
        Ok(vk::Device::from_raw(created("device", result)? as _))
    }
}

#[cfg(not(target_os = "macos"))]
/// Keeps every session reference private and drops them before the device.
/// The queue and all OpenXR calls stay on the owning thread.
pub struct Headset {
    #[cfg(windows)]
    frame_controllers: Option<windows::FrameControllers>,
    validation: bool,
    floor: bool,
    system: xr::SystemId,
    session: xr::Session<xr::Vulkan>,
    waiter: xr::FrameWaiter,
    stream: xr::FrameStream<xr::Vulkan>,
    preferred_hz: Option<f32>,
    gpu: stereo::Gpu,
}

#[cfg(not(target_os = "macos"))]
impl Headset {
    /// The host initializes its platform loader and enables KHR_vulkan_enable2.
    pub fn open(
        instance: &xr::Instance,
        system: xr::SystemId,
        requested: Capabilities,
        validation: bool,
    ) -> Result<Self, String> {
        Self::configured(
            instance,
            system,
            requested,
            validation,
            #[cfg(target_os = "android")]
            None,
        )
    }

    /// Track hands, cameras and recenter events in the same floor space.
    /// Prefer LOCAL_FLOOR, then STAGE, then LOCAL with a 1.6 metre offset.
    pub fn use_floor(&mut self) {
        self.floor = true;
    }

    #[allow(unsafe_code)]
    fn configured(
        instance: &xr::Instance,
        system: xr::SystemId,
        requested: Capabilities,
        validation: bool,
        #[cfg(target_os = "android")] activity: Option<android::Activity>,
    ) -> Result<Self, String> {
        if instance.exts().khr_vulkan_enable2.is_none() {
            return Err("enable XR_KHR_vulkan_enable2 before opening the headset".into());
        }
        let requirements = instance
            .graphics_requirements::<xr::Vulkan>(system)
            .map_err(|e| format!("OpenXR Vulkan requirements: {e}"))?;
        let runtime = Runtime {
            #[cfg(windows)]
            requires_fences: instance
                .properties()
                .map_err(|e| e.to_string())?
                .runtime_name
                == "VirtualDesktopXR",
            instance,
            system,
            requirements,
        };
        let (device, b) = VulkanDevice::with_provider(requested, validation, &runtime)?;
        let gpu = stereo::Gpu {
            device: Some(device),
            lifecycle: stereo::Lifecycle {
                #[cfg(target_os = "android")]
                activity,
                failed: false,
            },
        };
        let binding = xr::vulkan::SessionCreateInfo {
            instance: b.instance.as_raw() as _,
            physical_device: b.physical_device.as_raw() as _,
            device: b.device.as_raw() as _,
            queue_family_index: b.queue_family_index,
            queue_index: b.queue_index,
        };
        // SAFETY: The provider just created this complete binding for this
        // system. No session handle escapes or outlives the owning device.
        let (session, waiter, stream) =
            unsafe { instance.create_session::<xr::Vulkan>(system, &binding) }
                .map_err(|e| format!("OpenXR create Vulkan session: {e}"))?;
        Ok(Self {
            validation,
            #[cfg(windows)]
            frame_controllers: None,
            floor: false,
            session,
            system,
            waiter,
            stream,
            preferred_hz: None,
            gpu,
        })
    }

    /// Register Exact's validated baked shader bundle before the frame loop.
    pub fn register_manifest(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.gpu.device().register_manifest(bytes)
    }

    /// Runtime order, before intersecting with the renderer's format support.
    pub fn formats(&self) -> xr::Result<Vec<vk::Format>> {
        Ok(self
            .session
            .enumerate_swapchain_formats()?
            .into_iter()
            .map(|f| vk::Format::from_raw(f as _))
            .collect())
    }
}

#[cfg(all(test, not(target_os = "macos")))]
mod tests;
