//! One fixed-size sRGB atlas per session. OpenXR crops the shared image
//! independently for each panel. Retain the chain until the eye queue drains.
use super::{vk, xr, Eye, Result, VulkanDevice};
use crate::log;
use exact_game_xr::PageLayer;
use exact_gpu_device::{Command, Frame, Handle, PresentTarget, Size, SubmissionId, Texture};

type Page = PageLayer<Handle<Texture>>;
#[derive(Clone, Copy, PartialEq, Eq)]
struct Content(Handle<Texture>, u64, [i32; 4]);

fn valid(page: &Page, size: Size) -> bool {
    let [x, y, w, h] = page.rect;
    let p = page.panel;
    let t = p.pose.position;
    let q = p.pose.rotation;
    x >= 0
        && y >= 0
        && w > 0
        && h > 0
        && x.checked_add(w).is_some_and(|v| v as u32 <= size.width)
        && y.checked_add(h).is_some_and(|v| v as u32 <= size.height)
        && [p.size.x, p.size.y]
            .into_iter()
            .all(|v| v.is_finite() && v > 0.)
        && [t.x, t.y, t.z].into_iter().all(f32::is_finite)
        && (q.length() - 1.).abs() < 0.01
}

fn content(p: &Page) -> Content {
    Content(p.texture, p.revision, p.rect)
}

fn fits(pages: &[Page], size: Size, limit: u32) -> bool {
    !pages.is_empty()
        && pages.len() < limit as usize
        && pages
            .iter()
            .all(|p| p.texture == pages[0].texture && valid(p, size))
}

#[derive(Default)]
pub(super) struct Pool {
    image: Option<Eye>,
    active: Vec<Page>,
    previous: usize,
    reported: u64,
    uploads: u64,
    last: Vec<Content>,
    disabled: bool,
    limit: Option<u32>,
}

/// One frame's optional panels. Call prepare before drawing the scene.
pub struct Layers<'a> {
    pool: &'a mut Pool,
    session: &'a xr::Session<xr::Vulkan>,
    system: xr::SystemId,
    format: vk::Format,
}
impl Layers<'_> {
    /// Reserve all pages together, once per frame. A false result leaves the
    /// scene responsible for drawing every panel. All pages must reference
    /// one filterable sRGB TEXTURE_BINDING available after the eye submissions.
    /// Use the same atlas size throughout the session. Change each crop's
    /// revision on pixel changes, including when reusing a texture handle.
    pub fn prepare(&mut self, pages: &[PageLayer<Handle<Texture>>], size: Size) -> bool {
        let pool = &mut *self.pool;
        if pool.disabled || !pool.active.is_empty() || pages.is_empty() {
            return false;
        }
        let limit = *pool.limit.get_or_insert_with(|| {
            self.session
                .instance()
                .system_properties(self.system)
                .map(|p| p.graphics_properties.max_layer_count)
                .unwrap_or(0)
        });
        if !fits(pages, size, limit) {
            return false;
        }
        if let Some(image) = &pool.image {
            if image.size != size {
                return false;
            }
        } else {
            match Eye::allocate(self.session, size, self.format) {
                Ok(image) => pool.image = Some(image),
                Err(e) => {
                    pool.disable(e);
                    return false;
                }
            }
        }
        pool.active.extend_from_slice(pages);
        true
    }
}

impl Pool {
    pub(super) fn begin<'a>(
        &'a mut self,
        session: &'a xr::Session<xr::Vulkan>,
        system: xr::SystemId,
        format: vk::Format,
    ) -> Layers<'a> {
        self.active.clear();
        Layers {
            pool: self,
            session,
            system,
            format,
        }
    }
    pub(super) fn disable(&mut self, error: impl std::fmt::Display) {
        log(true, &format!("Vulkan quads disabled: {error}"));
        self.disabled = true;
        self.active.clear();
    }
    fn unchanged(&self) -> bool {
        self.active
            .iter()
            .map(content)
            .eq(self.last.iter().copied())
    }
    pub(super) fn upload(&mut self, device: &mut VulkanDevice, serial: &mut u64) -> Result<()> {
        let Some(first) = self.active.first() else {
            return Ok(());
        };
        if self.unchanged() {
            return Ok(());
        }
        let frame = Frame {
            commands: vec![Command::Present {
                target: PresentTarget::SharedTexture(first.texture),
            }],
            bytes: vec![],
        };
        *serial += 1;
        self.image.as_mut().ok_or("missing quad swapchain")?.draw(
            device,
            SubmissionId(*serial),
            &frame,
        )?;
        self.last.clear();
        self.last.extend(self.active.iter().map(content));
        self.uploads += 1;
        Ok(())
    }
    pub(super) fn submitted(&mut self) {
        let count = self.active.len();
        if count != self.previous || (self.uploads != self.reported && self.uploads <= 8) {
            self.reported = self.uploads;
            log(
                false,
                &format!(
                    "Vulkan quads submitted count={count} uploads={}",
                    self.uploads
                ),
            );
            self.previous = count;
        }
    }
    pub(super) fn quads<'a>(
        &'a self,
        space: &'a xr::Space,
    ) -> Vec<(bool, xr::CompositionLayerQuad<'a, xr::Vulkan>)> {
        self.active
            .iter()
            .map(|page| {
                let image = self.image.as_ref().expect("prepared quad atlas");
                let [x, y, width, height] = page.rect;
                let panel = page.panel;
                let t = panel.pose.position;
                let q = panel.pose.rotation.normalize();
                let quad = xr::CompositionLayerQuad::new()
                    .space(space)
                    .eye_visibility(xr::EyeVisibility::BOTH)
                    .layer_flags(if page.opaque {
                        xr::CompositionLayerFlags::EMPTY
                    } else {
                        xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA
                            | xr::CompositionLayerFlags::UNPREMULTIPLIED_ALPHA
                    })
                    .pose(xr::Posef {
                        position: xr::Vector3f {
                            x: t.x,
                            y: t.y,
                            z: t.z,
                        },
                        orientation: xr::Quaternionf {
                            x: q.x,
                            y: q.y,
                            z: q.z,
                            w: q.w,
                        },
                    })
                    .size(xr::Extent2Df {
                        width: panel.size.x,
                        height: panel.size.y,
                    })
                    .sub_image(
                        xr::SwapchainSubImage::new()
                            .swapchain(&image.chain)
                            .image_rect(xr::Rect2Di {
                                offset: xr::Offset2Di { x, y },
                                extent: xr::Extent2Di { width, height },
                            }),
                    );
                (page.under, quad)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exact_game_xr::Panel;
    fn page() -> Page {
        Page {
            panel: Panel {
                pose: Default::default(),
                size: exact_game_core::math::Vec2::new(0.6, 0.2),
            },
            texture: Handle::new(2, 1),
            revision: 7,
            rect: [12, 34, 60, 20],
            under: true,
            opaque: true,
        }
    }

    #[test]
    fn reserve_projection_and_reject_bad_atlases() {
        let size = Size {
            width: 72,
            height: 54,
        };
        let a = page();
        assert!(fits(&[a, a], size, 3));
        assert!(!fits(&[a, a], size, 2));
        assert!(!fits(&[], size, 3));
        let mut b = a;
        b.texture = Handle::new(3, 1);
        assert!(!fits(&[a, b], size, 3));
        for rect in [
            [13, 34, 60, 20],
            [12, 35, 60, 20],
            [0, 0, -1, 1],
            [i32::MAX, 1, 1, 1],
        ] {
            assert!(!fits(&[Page { rect, ..a }], size, 3));
        }
        b = a;
        b.panel.size.x = f32::NAN;
        assert!(!fits(&[b], size, 3));
    }
    #[test]
    fn pose_reuses_pixels_but_changed_crops_or_revisions_upload() {
        let a = page();
        let mut pool = Pool {
            active: vec![a],
            last: vec![content(&a)],
            ..Default::default()
        };
        pool.active[0].panel.pose.position.x += 1.;
        assert!(pool.unchanged());
        pool.active[0].revision += 1;
        assert!(!pool.unchanged());
        pool.active[0] = a;
        pool.active[0].rect[0] += 1;
        assert!(!pool.unchanged());
        pool.disable("test rejection");
        assert!(pool.disabled && pool.active.is_empty());
    }
}
