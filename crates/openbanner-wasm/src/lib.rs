use openbanner_core::BannerScene;
use openbanner_core::scene::RenderConfig;
use wasm_bindgen::prelude::*;

/// WebAssembly bindings around `openbanner_core::BannerScene` for live preview and export.
#[wasm_bindgen]
pub struct OpenBannerEngine {
    scene: BannerScene,
}

impl Default for OpenBannerEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl OpenBannerEngine {
    /// Creates a new engine with default settings and bundled pointing-hand overlays.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self {
            scene: BannerScene::default(),
        }
    }

    /// Returns the default `RenderConfig` serialized as JSON.
    #[wasm_bindgen]
    pub fn default_config_json() -> String {
        serde_json::to_string(&RenderConfig::default()).unwrap_or_else(|_| "{}".to_owned())
    }

    /// Loads a logo (PNG, WebP, JPEG, or SVG) and builds its 3D beveled mesh.
    #[wasm_bindgen]
    pub fn set_logo(&mut self, bytes: &[u8]) -> Result<(), JsValue> {
        self.scene
            .set_logo_bytes(bytes)
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Updates scene configuration from a JSON string, rebuilding the mesh if extrusion changed.
    #[wasm_bindgen]
    pub fn update_config(&mut self, config_json: &str) -> Result<(), JsValue> {
        let cfg: RenderConfig = serde_json::from_str(config_json)
            .map_err(|e| JsValue::from_str(&format!("invalid config JSON: {e}")))?;
        self.scene
            .update_config(cfg)
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Sets optional custom left/right hand PNG bytes.
    #[wasm_bindgen]
    pub fn set_custom_hands(
        &mut self,
        left_bytes: Option<Vec<u8>>,
        right_bytes: Option<Vec<u8>>,
    ) -> Result<(), JsValue> {
        self.scene
            .set_custom_hands(left_bytes.as_deref(), right_bytes.as_deref())
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Sets or clears a custom background image.
    #[wasm_bindgen]
    pub fn set_custom_background(&mut self, bytes: Option<Vec<u8>>) -> Result<(), JsValue> {
        self.scene
            .set_custom_background(bytes.as_deref())
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Returns the dominant hex color (e.g. `"#ff3366"`) sampled from the loaded logo.
    #[wasm_bindgen]
    pub fn dominant_color_hex(&self) -> Option<String> {
        self.scene
            .dominant_logo_color()
            .map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"))
    }

    /// Renders a single RGBA frame (`width * height * 4` bytes) at normalized phase `t`.
    #[wasm_bindgen]
    pub fn render_frame_rgba(&self, width: u32, height: u32, t: f32) -> Result<Vec<u8>, JsValue> {
        let img = self
            .scene
            .render_frame(width, height, t)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        Ok(img.into_raw())
    }

    /// Renders and encodes a seamless infinitely looping GIF.
    #[wasm_bindgen]
    pub fn export_gif(
        &self,
        width: u32,
        height: u32,
        fps: u32,
        duration_secs: f32,
    ) -> Result<Vec<u8>, JsValue> {
        self.scene
            .export_gif(width, height, fps, duration_secs)
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }
}
