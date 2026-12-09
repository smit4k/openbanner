//! Core 2D-to-3D logo extrusion, studio material software rasterizer,
//! hand overlay compositing, and animated GIF export for OpenBanner.

pub mod compositor;
pub mod contour;
pub mod error;
pub mod export;
pub mod extrude;
pub mod renderer;
pub mod scene;

use image::RgbaImage;

#[cfg(feature = "parallel")]
use rayon::prelude::*;

use crate::compositor::{HandLibrary, composite_frame};
use crate::contour::{ExtractedLogo, extract_logo_contours, load_logo_rgba};
use crate::error::{OpenBannerError, Result};
use crate::export::encode_gif;
use crate::extrude::{LogoMesh, extrude_logo_mesh};
use crate::renderer::render_logo_3d;
use crate::scene::RenderConfig;

/// Stateful banner scene holding the uploaded logo, extruded 3D mesh, and assets.
pub struct BannerScene {
    /// Current rendering configuration.
    pub config: RenderConfig,
    logo_rgba: Option<RgbaImage>,
    extracted: Option<ExtractedLogo>,
    mesh: Option<LogoMesh>,
    hands: HandLibrary,
    custom_bg: Option<RgbaImage>,
}

impl Default for BannerScene {
    fn default() -> Self {
        Self::new(RenderConfig::default())
    }
}

impl BannerScene {
    /// Creates a new scene with bundled pointing-hand PNG assets preloaded.
    pub fn new(config: RenderConfig) -> Self {
        Self {
            config,
            logo_rgba: None,
            extracted: None,
            mesh: None,
            hands: HandLibrary::load_bundled(),
            custom_bg: None,
        }
    }

    /// Loads a logo (PNG, JPEG, WebP, or SVG) and builds its 3D beveled mesh.
    pub fn set_logo_bytes(&mut self, bytes: &[u8]) -> Result<()> {
        let rgba = load_logo_rgba(bytes)?;
        self.logo_rgba = Some(rgba);
        self.rebuild_mesh()?;
        if matches!(
            self.config.material,
            crate::scene::MaterialPreset::GlossyPlastic | crate::scene::MaterialPreset::CustomChrome
        )
            && let Some(dom) = self.dominant_logo_color()
        {
            self.config.custom_color = dom;
        }
        Ok(())
    }

    /// Re-extracts contours and rebuilds the 3D mesh using the current extrusion config.
    pub fn rebuild_mesh(&mut self) -> Result<()> {
        let rgba = self
            .logo_rgba
            .as_ref()
            .ok_or(OpenBannerError::EmptyLogo)?;
        let extracted = extract_logo_contours(rgba, &self.config.extrusion)?;
        let mesh = extrude_logo_mesh(&extracted.polygons, &self.config.extrusion)?;
        self.extracted = Some(extracted);
        self.mesh = Some(mesh);
        Ok(())
    }

    /// Updates the render configuration, rebuilding the 3D mesh only if extrusion settings changed.
    pub fn update_config(&mut self, next: RenderConfig) -> Result<()> {
        let needs_remesh = self.logo_rgba.is_some()
            && ((next.extrusion.depth - self.config.extrusion.depth).abs() > 1e-5
                || (next.extrusion.bevel_size - self.config.extrusion.bevel_size).abs() > 1e-5
                || next.extrusion.alpha_threshold != self.config.extrusion.alpha_threshold
                || (next.extrusion.simplify_epsilon - self.config.extrusion.simplify_epsilon).abs()
                    > 1e-5
                || next.extrusion.auto_remove_bg != self.config.extrusion.auto_remove_bg);

        self.config = next;
        if needs_remesh {
            self.rebuild_mesh()?;
        }
        Ok(())
    }

    /// Returns the dominant sRGB color sampled from the currently loaded logo.
    pub fn dominant_logo_color(&self) -> Option<[u8; 3]> {
        self.extracted.as_ref().map(|e| e.dominant_color)
    }

    /// Sets optional custom left/right hand PNG overlays from raw encoded image bytes.
    pub fn set_custom_hands(
        &mut self,
        left_bytes: Option<&[u8]>,
        right_bytes: Option<&[u8]>,
    ) -> Result<()> {
        if let Some(bytes) = left_bytes {
            self.hands.custom_left = Some(image::load_from_memory(bytes)?.to_rgba8());
        }
        if let Some(bytes) = right_bytes {
            self.hands.custom_right = Some(image::load_from_memory(bytes)?.to_rgba8());
        }
        Ok(())
    }

    /// Sets an optional custom background image from raw encoded image bytes.
    pub fn set_custom_background(&mut self, bytes: Option<&[u8]>) -> Result<()> {
        self.custom_bg = match bytes {
            Some(b) => Some(image::load_from_memory(b)?.to_rgba8()),
            None => None,
        };
        Ok(())
    }

    /// Renders a single RGBA frame at normalized loop phase `t` in `[0.0, 1.0)`.
    pub fn render_frame(&self, width: u32, height: u32, t: f32) -> Result<RgbaImage> {
        if width == 0 || height == 0 {
            return Err(OpenBannerError::InvalidDimensions { width, height });
        }
        let mesh = self.mesh.as_ref().ok_or(OpenBannerError::EmptyLogo)?;
        let logo_layer = render_logo_3d(mesh, &self.config, width, height, t);
        Ok(composite_frame(
            &logo_layer,
            &self.config,
            &self.hands,
            self.custom_bg.as_ref(),
            t,
        ))
    }

    /// Renders all frames of the loop (using Rayon parallelism when the `parallel` feature is enabled).
    pub fn render_sequence(
        &self,
        width: u32,
        height: u32,
        fps: u32,
        duration_secs: f32,
    ) -> Result<Vec<RgbaImage>> {
        if width == 0 || height == 0 {
            return Err(OpenBannerError::InvalidDimensions { width, height });
        }
        let total_frames = ((fps.max(1) as f32) * duration_secs.max(0.2)).round().max(1.0) as usize;

        #[cfg(feature = "parallel")]
        {
            (0..total_frames)
                .into_par_iter()
                .map(|i| self.render_frame(width, height, i as f32 / total_frames as f32))
                .collect()
        }

        #[cfg(not(feature = "parallel"))]
        {
            (0..total_frames)
                .map(|i| self.render_frame(width, height, i as f32 / total_frames as f32))
                .collect()
        }
    }

    /// Renders and encodes a seamless infinitely looping GIF.
    pub fn export_gif(&self, width: u32, height: u32, fps: u32, duration_secs: f32) -> Result<Vec<u8>> {
        let frames = self.render_sequence(width, height, fps, duration_secs)?;
        encode_gif(&frames, width, height, fps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{BackgroundConfig, HandsPreset, MaterialPreset};

    const TEST_RING_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128">
        <path fill-rule="evenodd" fill="#ff3366"
              d="M64,12 A52,52 0 1,0 64,116 A52,52 0 1,0 64,12 Z M64,34 A30,30 0 1,1 64,94 A30,30 0 1,1 64,34 Z"/>
    </svg>"##;

    #[test]
    fn svg_ring_extrusion_produces_closed_beveled_mesh() {
        let mut scene = BannerScene::default();
        scene.set_logo_bytes(TEST_RING_SVG).expect("load svg");
        let extracted = scene.extracted.as_ref().expect("extracted");
        assert_eq!(extracted.polygons.len(), 1);
        assert_eq!(extracted.polygons[0].holes.len(), 1);
        let mesh = scene.mesh.as_ref().expect("mesh");
        assert!(mesh.indices.len() > 40);
    }

    #[test]
    fn transparent_render_preserves_alpha_and_renders_center() {
        let mut cfg = RenderConfig {
            material: MaterialPreset::Gold,
            background: BackgroundConfig::Transparent,
            ..Default::default()
        };
        cfg.hands.preset = HandsPreset::None;

        let mut scene = BannerScene::new(cfg);
        scene.set_logo_bytes(TEST_RING_SVG).expect("load svg");

        let frame = scene.render_frame(320, 180, 0.125).expect("render");
        assert_eq!(frame.get_pixel(0, 0)[3], 0);
        // Right side of ring at 45 degrees should have opaque pixels near center.
        let mut opaque_count = 0usize;
        for px in frame.pixels() {
            if px[3] > 200 {
                opaque_count += 1;
            }
        }
        assert!(opaque_count > 500);
    }

    #[test]
    fn gif_export_produces_valid_gif89a_header() {
        let mut scene = BannerScene::default();
        scene.set_logo_bytes(TEST_RING_SVG).expect("load svg");
        let bytes = scene.export_gif(160, 90, 10, 0.5).expect("gif");
        assert!(bytes.starts_with(b"GIF89a"));
    }

    #[test]
    fn default_material_matches_logo_color() {
        let mut scene = BannerScene::default();
        scene.set_logo_bytes(TEST_RING_SVG).expect("load svg");
        assert_eq!(scene.config.material, MaterialPreset::GlossyPlastic);
        assert_eq!(scene.config.custom_color, [255, 51, 102]);
    }

    #[test]
    fn empty_logo_returns_error() {
        let empty = RgbaImage::new(32, 32);
        let mut buf = Vec::new();
        empty
            .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
            .expect("encode empty");
        let mut scene = BannerScene::default();
        assert!(matches!(
            scene.set_logo_bytes(&buf),
            Err(OpenBannerError::EmptyLogo)
        ));
    }
}
