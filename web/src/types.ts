export type MaterialPreset =
  | "glossy_plastic"
  | "liquid_chrome"
  | "gold"
  | "rose_gold"
  | "obsidian"
  | "custom_chrome";

export type HandsPreset = "classic_point" | "chrome_glove" | "custom" | "none";

export type BackgroundConfig =
  | { type: "studio_dark" }
  | { type: "solid"; color: [number, number, number, number] }
  | {
      type: "gradient";
      top: [number, number, number];
      bottom: [number, number, number];
      spotlight: boolean;
    }
  | { type: "transparent" }
  | { type: "custom_image" };

export interface RenderConfig {
  material: MaterialPreset;
  custom_color: [number, number, number];
  roughness: number;
  logo_scale: number;
  supersample: number;
  extrusion: {
    depth: number;
    bevel_size: number;
    alpha_threshold: number;
    simplify_epsilon: number;
    auto_remove_bg: boolean;
  };
  lighting: {
    azimuth_deg: number;
    elevation_deg: number;
    key_intensity: number;
    key_color: [number, number, number];
    rim_intensity: number;
    rim_color: [number, number, number];
    env_intensity: number;
    env_rotation_deg: number;
    bloom_enabled: boolean;
    bloom_intensity: number;
  };
  animation: {
    tilt_x_deg: number;
    tilt_z_deg: number;
    wobble_deg: number;
    float_amplitude: number;
    spin_direction: number;
  };
  hands: {
    preset: HandsPreset;
    scale: number;
    spread_x: number;
    offset_y: number;
    bob_amplitude: number;
    in_front: boolean;
  };
  background: BackgroundConfig;
}

export type AspectPreset = "16:9" | "9:16" | "1:1";

export interface ExportResolution {
  label: string;
  height: number;
}
