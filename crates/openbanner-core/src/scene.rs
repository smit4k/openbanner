use serde::{Deserialize, Serialize};

/// Surface material preset for the single-color 3D extruded logo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MaterialPreset {
    /// Glossy colored plastic with soft, restrained specular highlights.
    #[default]
    GlossyPlastic,
    /// Single-color liquid chrome tinted by `custom_color` (auto-matched to logo by default).
    CustomChrome,
    /// Mirror-finish silver liquid chrome.
    LiquidChrome,
    /// Reflective 24K metallic gold.
    Gold,
    /// Warm rose-gold metallic finish.
    RoseGold,
    /// Dark glossy obsidian chrome with crisp highlights.
    Obsidian,
}

/// Controls 3D contour extraction and beveled extrusion geometry.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ExtrusionConfig {
    /// Total Z thickness of the extruded mesh in normalized units.
    pub depth: f32,
    /// Bevel chamfer width along the front and back perimeter edges.
    pub bevel_size: f32,
    /// Alpha cutoff (0..=255) for determining logo silhouette.
    pub alpha_threshold: u8,
    /// Contour simplification tolerance in normalized mask pixels.
    pub simplify_epsilon: f32,
    /// Automatically key out solid corner backgrounds (useful for JPEGs).
    pub auto_remove_bg: bool,
}

impl Default for ExtrusionConfig {
    fn default() -> Self {
        Self {
            depth: 0.24,
            bevel_size: 0.024,
            alpha_threshold: 120,
            simplify_epsilon: 0.85,
            auto_remove_bg: false,
        }
    }
}

/// Studio lighting and reflection environment settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LightingConfig {
    /// Key light azimuth angle in degrees.
    pub azimuth_deg: f32,
    /// Key light elevation angle in degrees.
    pub elevation_deg: f32,
    /// Primary key light intensity.
    pub key_intensity: f32,
    /// Primary key light linear RGB color.
    pub key_color: [f32; 3],
    /// Secondary back-rim light intensity.
    pub rim_intensity: f32,
    /// Rim light linear RGB color.
    pub rim_color: [f32; 3],
    /// Procedural studio HDRI reflection intensity.
    pub env_intensity: f32,
    /// Studio reflection environment rotation in degrees.
    pub env_rotation_deg: f32,
    /// Enable specular bloom glow around bright reflections.
    pub bloom_enabled: bool,
    /// Strength of the specular bloom glow.
    pub bloom_intensity: f32,
}

impl Default for LightingConfig {
    fn default() -> Self {
        Self {
            azimuth_deg: -28.0,
            elevation_deg: 32.0,
            key_intensity: 1.0,
            key_color: [1.0, 0.96, 0.91],
            rim_intensity: 0.4,
            rim_color: [1.0, 0.84, 0.72],
            env_intensity: 0.30,
            env_rotation_deg: 18.0,
            bloom_enabled: false,
            bloom_intensity: 0.42,
        }
    }
}

/// Animation parameters for a seamless loop `t` in `[0.0, 1.0)`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimationConfig {
    /// Static X-axis pitch angle in degrees.
    pub tilt_x_deg: f32,
    /// Static Z-axis roll angle in degrees.
    pub tilt_z_deg: f32,
    /// Subtle oscillating X-wobble amplitude in degrees.
    pub wobble_deg: f32,
    /// Subtle vertical floating amplitude in normalized screen units.
    pub float_amplitude: f32,
    /// Spin direction (`1.0` for clockwise, `-1.0` for counter-clockwise).
    pub spin_direction: f32,
}

impl Default for AnimationConfig {
    fn default() -> Self {
        Self {
            tilt_x_deg: 0.0,
            tilt_z_deg: 0.0,
            wobble_deg: 0.0,
            float_amplitude: 0.02,
            spin_direction: 1.0,
        }
    }
}

/// Built-in pointing hand overlay presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HandsPreset {
    /// Classic illustrated pointing hands framing left and right edges.
    #[default]
    ClassicPoint,
    /// Metallic chrome-shaded pointing hands.
    ChromeGlove,
    /// User-supplied custom PNG hand images.
    Custom,
    /// Hide hand overlays completely.
    None,
}

/// Framing and animation configuration for the left and right hand overlays.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HandsConfig {
    /// Which hand artwork preset to composite.
    pub preset: HandsPreset,
    /// Relative scale multiplier for both hands.
    pub scale: f32,
    /// Horizontal inward/outward offset (`0.0` = default framing).
    pub spread_x: f32,
    /// Vertical offset in normalized frame height (`-0.5..=0.5`).
    pub offset_y: f32,
    /// Subtle vertical breathing/bob amplitude synced with the loop.
    pub bob_amplitude: f32,
    /// Whether hands render in front of the 3D logo (`true`) or behind it (`false`).
    pub in_front: bool,
}

impl Default for HandsConfig {
    fn default() -> Self {
        Self {
            preset: HandsPreset::ClassicPoint,
            scale: 1.0,
            spread_x: 0.0,
            offset_y: 0.0,
            bob_amplitude: 0.012,
            in_front: true,
        }
    }
}

/// Background style behind the spinning 3D logo and hands.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BackgroundConfig {
    /// Deep studio dark backdrop with subtle radial spotlight.
    StudioDark,
    /// Solid RGBA color.
    Solid {
        /// `[r, g, b, a]` in `0..=255`.
        color: [u8; 4],
    },
    /// Vertical linear gradient with optional center spotlight.
    Gradient {
        /// Top RGB color.
        top: [u8; 3],
        /// Bottom RGB color.
        bottom: [u8; 3],
        /// Add subtle radial glow behind the center logo.
        spotlight: bool,
    },
    /// Fully transparent background (`alpha = 0`) for overlays/GIFs.
    Transparent,
    /// User-uploaded background image.
    CustomImage,
}

impl Default for BackgroundConfig {
    fn default() -> Self {
        Self::Solid {
            color: [0, 0, 0, 255],
        }
    }
}

/// Complete scene configuration shared across CLI, WASM, and web UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RenderConfig {
    /// Material preset for the 3D logo.
    pub material: MaterialPreset,
    /// Custom sRGB color `[r, g, b]` used by glossy plastic and custom chrome.
    pub custom_color: [u8; 3],
    /// Surface roughness in `[0.02, 0.8]` (lower = sharper mirror chrome).
    pub roughness: f32,
    /// Relative screen-height scale of the spinning 3D logo.
    pub logo_scale: f32,
    /// Supersampling factor (`1` for fast preview, `2` for anti-aliased export).
    pub supersample: u8,
    /// Extrusion geometry parameters (requires mesh rebuild when changed).
    pub extrusion: ExtrusionConfig,
    /// Studio lighting parameters.
    pub lighting: LightingConfig,
    /// Spin and float animation parameters.
    pub animation: AnimationConfig,
    /// Left & right hand overlay parameters.
    pub hands: HandsConfig,
    /// Background configuration.
    pub background: BackgroundConfig,
}

impl Default for RenderConfig {
    fn default() -> Self {
        Self {
            material: MaterialPreset::GlossyPlastic,
            custom_color: [220, 232, 248],
            roughness: 0.10,
            logo_scale: 0.68,
            supersample: 1,
            extrusion: ExtrusionConfig::default(),
            lighting: LightingConfig::default(),
            animation: AnimationConfig::default(),
            hands: HandsConfig::default(),
            background: BackgroundConfig::default(),
        }
    }
}
