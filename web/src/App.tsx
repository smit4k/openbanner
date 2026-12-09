import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import initWasm, { OpenBannerEngine } from "@wasm";
import { exportGif, exportMp4, triggerDownload } from "./exporter";
import { SAMPLE_LOGOS } from "./samples";
import {
  ChoiceGroup,
  MaterialPicker,
  SettingsSection,
  SliderControl,
  SliderInput,
} from "./components/Controls";
import type {
  AspectPreset,
  BackgroundConfig,
  HandsPreset,
  RenderConfig,
} from "./types";

const ASPECT_PREVIEW_DIMS: Record<AspectPreset, { w: number; h: number }> = {
  "16:9": { w: 640, h: 360 },
  "9:16": { w: 360, h: 640 },
  "1:1": { w: 480, h: 480 },
};

const ASPECT_EXPORT_DIMS: Record<
  AspectPreset,
  Record<"720p" | "1080p", { w: number; h: number }>
> = {
  "16:9": {
    "720p": { w: 1280, h: 720 },
    "1080p": { w: 1920, h: 1080 },
  },
  "9:16": {
    "720p": { w: 720, h: 1280 },
    "1080p": { w: 1080, h: 1920 },
  },
  "1:1": {
    "720p": { w: 720, h: 720 },
    "1080p": { w: 1080, h: 1080 },
  },
};

function rgbToHex([r, g, b]: [number, number, number]): string {
  const hex = (n: number) => n.toString(16).padStart(2, "0");
  return `#${hex(r)}${hex(g)}${hex(b)}`;
}

function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.replace("#", "");
  if (clean.length !== 6) return [220, 232, 248];
  return [
    parseInt(clean.slice(0, 2), 16),
    parseInt(clean.slice(2, 4), 16),
    parseInt(clean.slice(4, 6), 16),
  ];
}

export default function App() {
  const [ready, setReady] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [config, setConfig] = useState<RenderConfig | null>(null);
  const [aspect, setAspect] = useState<AspectPreset>("16:9");
  const [playing, setPlaying] = useState(true);
  const [durationSecs, setDurationSecs] = useState(3.0);
  const [phase, setPhase] = useState(0.08);
  const [activeSample, setActiveSample] = useState<string>("star");
  const [logoName, setLogoName] = useState<string>("Y2K Star");
  const [dominantColor, setDominantColor] = useState<string | null>(null);
  const [draggingFile, setDraggingFile] = useState(false);

  const [exportRes, setExportRes] = useState<"720p" | "1080p">("1080p");
  const [exportFps, setExportFps] = useState<number>(60);
  const [exportState, setExportState] = useState<{
    kind: "mp4" | "gif";
    progress: number;
  } | null>(null);

  const engineRef = useRef<OpenBannerEngine | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const imageDataRef = useRef<ImageData | null>(null);
  const phaseRef = useRef(phase);
  const playingRef = useRef(playing);
  const dragSpinRef = useRef<{ active: boolean; startX: number; startPhase: number }>({
    active: false,
    startX: 0,
    startPhase: 0,
  });

  phaseRef.current = phase;
  playingRef.current = playing;

  const previewDims = ASPECT_PREVIEW_DIMS[aspect];

  // Initialize WASM engine and load default sample logo once.
  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        await initWasm();
        if (cancelled) return;
        const engine = new OpenBannerEngine();
        const defaults = JSON.parse(OpenBannerEngine.default_config_json()) as RenderConfig;
        const sampleBytes = new TextEncoder().encode(SAMPLE_LOGOS[0].svg);
        engine.set_logo(sampleBytes);
        const matched = engine.dominant_color_hex() ?? null;
        if (
          matched &&
          (defaults.material === "custom_chrome" || defaults.material === "glossy_plastic")
        ) {
          defaults.custom_color = hexToRgb(matched);
        }
        engineRef.current = engine;
        setDominantColor(matched);
        setConfig(defaults);
        setReady(true);
      } catch (err) {
        if (!cancelled) {
          setError(err instanceof Error ? err.message : String(err));
        }
      }
    })();
    return () => {
      cancelled = true;
      engineRef.current?.free();
      engineRef.current = null;
    };
  }, []);

  // Sync config updates to WASM engine.
  useEffect(() => {
    const engine = engineRef.current;
    if (!ready || !engine || !config) return;
    try {
      engine.update_config(JSON.stringify(config));
      setError(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }, [ready, config]);

  // Animation loop rendering frames onto the preview canvas.
  useEffect(() => {
    if (!ready || !config) return;
    let rafId = 0;
    let lastTime = performance.now();

    const draw = (now: number) => {
      const dt = (now - lastTime) / 1000;
      lastTime = now;

      if (playingRef.current && !dragSpinRef.current.active) {
        const nextPhase = (phaseRef.current + dt / durationSecs) % 1;
        phaseRef.current = nextPhase;
        setPhase(nextPhase);
      }

      const engine = engineRef.current;
      const canvas = canvasRef.current;
      if (engine && canvas) {
        const ctx = canvas.getContext("2d");
        if (ctx) {
          try {
            const rgba = engine.render_frame_rgba(previewDims.w, previewDims.h, phaseRef.current);
            let imgData = imageDataRef.current;
            if (!imgData || imgData.width !== previewDims.w || imgData.height !== previewDims.h) {
              imgData = ctx.createImageData(previewDims.w, previewDims.h);
              imageDataRef.current = imgData;
            }
            imgData.data.set(rgba);
            ctx.putImageData(imgData, 0, 0);
          } catch (err) {
            setError(err instanceof Error ? err.message : String(err));
          }
        }
      }

      rafId = requestAnimationFrame(draw);
    };

    rafId = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(rafId);
  }, [ready, config, durationSecs, previewDims.w, previewDims.h]);

  const loadLogoBytes = useCallback((bytes: Uint8Array, label: string) => {
    const engine = engineRef.current;
    if (!engine) return;
    try {
      engine.set_logo(bytes);
      const matched = engine.dominant_color_hex() ?? null;
      setDominantColor(matched);
      if (matched) {
        setConfig((prev) =>
          prev && (prev.material === "custom_chrome" || prev.material === "glossy_plastic")
            ? { ...prev, custom_color: hexToRgb(matched) }
            : prev
        );
      }
      setLogoName(label);
      setError(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }, []);

  const handleLogoFile = useCallback(
    async (file: File) => {
      const buf = new Uint8Array(await file.arrayBuffer());
      setActiveSample("");
      loadLogoBytes(buf, file.name);
    },
    [loadLogoBytes]
  );

  const handleSampleClick = (id: string) => {
    const sample = SAMPLE_LOGOS.find((s) => s.id === id);
    if (!sample) return;
    setActiveSample(id);
    loadLogoBytes(new TextEncoder().encode(sample.svg), sample.label);
  };

  const handleCustomHandUpload = async (side: "left" | "right", file: File | undefined) => {
    const engine = engineRef.current;
    if (!engine || !file) return;
    const bytes = new Uint8Array(await file.arrayBuffer());
    try {
      if (side === "left") {
        engine.set_custom_hands(bytes, undefined);
      } else {
        engine.set_custom_hands(undefined, bytes);
      }
      setConfig((prev) =>
        prev ? { ...prev, hands: { ...prev.hands, preset: "custom" } } : prev
      );
      setError(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleCustomBgUpload = async (file: File | undefined) => {
    const engine = engineRef.current;
    if (!engine || !file) return;
    const bytes = new Uint8Array(await file.arrayBuffer());
    try {
      engine.set_custom_background(bytes);
      setConfig((prev) =>
        prev ? { ...prev, background: { type: "custom_image" } } : prev
      );
      setError(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleExport = async (kind: "mp4" | "gif") => {
    const engine = engineRef.current;
    if (!engine || !config || exportState) return;

    const dims = ASPECT_EXPORT_DIMS[aspect][exportRes];
    // For GIF, cap to 720p max so browser GIF quantization stays snappy.
    const targetW =
      kind === "gif" && dims.w > 960 ? Math.round((dims.w * 720) / Math.max(dims.w, dims.h)) : dims.w;
    const targetH =
      kind === "gif" && dims.h > 960 ? Math.round((dims.h * 720) / Math.max(dims.w, dims.h)) : dims.h;
    const targetFps = kind === "gif" ? Math.min(exportFps, 30) : exportFps;

    const wasPlaying = playing;
    setPlaying(false);
    setError(null);
    setExportState({ kind, progress: 0 });

    try {
      // Enable 2x supersampling during export for crisp anti-aliased edges.
      engine.update_config(JSON.stringify({ ...config, supersample: 2 }));
      const opts = {
        width: targetW,
        height: targetH,
        fps: targetFps,
        durationSecs,
        onProgress: (p: number) => setExportState({ kind, progress: p }),
      };

      const blob =
        kind === "mp4" ? await exportMp4(engine, opts) : await exportGif(engine, opts);
      const base = logoName.replace(/\.[^.]+$/, "").replace(/\s+/g, "-").toLowerCase();
      triggerDownload(blob, `${base || "openbanner"}-3d.${kind}`);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      engine.update_config(JSON.stringify(config));
      setExportState(null);
      setPlaying(wasPlaying);
    }
  };

  const lightDotPos = useMemo(() => {
    if (!config) return { x: 50, y: 50 };
    const azNorm = Math.max(-1, Math.min(1, config.lighting.azimuth_deg / 90));
    const elNorm = Math.max(0, Math.min(1, config.lighting.elevation_deg / 85));
    return {
      x: 50 + azNorm * 38,
      y: 50 - elNorm * 38,
    };
  }, [config]);

  const updateLightFromPad = (clientX: number, clientY: number, rect: DOMRect) => {
    const nx = ((clientX - rect.left) / rect.width - 0.5) * 2;
    const ny = (0.5 - (clientY - rect.top) / rect.height) * 2;
    const azimuth_deg = Math.round(Math.max(-90, Math.min(90, nx * 90)));
    const elevation_deg = Math.round(Math.max(0, Math.min(85, ny * 85)));
    setConfig((prev) =>
      prev
        ? {
            ...prev,
            lighting: { ...prev.lighting, azimuth_deg, elevation_deg },
          }
        : prev
    );
  };

  const isTransparentBg = config?.background.type === "transparent";

  return (
    <div className="studio-shell">
      <header className="topbar">
        <div className="brand">
          <span className="brand-name">OpenBanner</span>
          <span className={`engine-status ${ready ? "ready" : ""}`}>
            {ready ? "Live preview" : error ? "Unavailable" : "Starting"}
          </span>
        </div>

        <div className="toolbar-group">
          <ChoiceGroup
            label="Aspect ratio"
            value={aspect}
            options={(["16:9", "9:16", "1:1"] as AspectPreset[]).map((value) => ({
              value,
              label: value,
            }))}
            onChange={setAspect}
            variant="segmented"
          />
          <ChoiceGroup
            label="Spin duration"
            value={`${durationSecs}s`}
            options={[2, 3, 4].map((seconds) => ({
              value: `${seconds}s`,
              label: `${seconds}s`,
            }))}
            onChange={(value) => setDurationSecs(parseInt(value, 10))}
            variant="segmented"
          />
        </div>
      </header>

      <main className="workspace">
        <section className="stage">
          <div className="stage-heading">
            <h1>Preview</h1>
          </div>
          <div
            className={`canvas-frame ${isTransparentBg ? "checkerboard" : ""}`}
            style={{ aspectRatio: `${previewDims.w} / ${previewDims.h}` }}
            onPointerDown={(e) => {
              dragSpinRef.current = {
                active: true,
                startX: e.clientX,
                startPhase: phaseRef.current,
              };
              e.currentTarget.setPointerCapture(e.pointerId);
            }}
            onPointerMove={(e) => {
              if (!dragSpinRef.current.active) return;
              const delta = (e.clientX - dragSpinRef.current.startX) / 360;
              const next = (((dragSpinRef.current.startPhase + delta) % 1) + 1) % 1;
              phaseRef.current = next;
              setPhase(next);
            }}
            onPointerUp={() => {
              dragSpinRef.current.active = false;
            }}
          >
            <canvas
              ref={canvasRef}
              width={previewDims.w}
              height={previewDims.h}
              className="preview-canvas"
            />
          </div>

          <div className="stage-transport">
            <button
              type="button"
              className="icon-btn"
              onClick={() => setPlaying((p) => !p)}
            >
              {playing ? "Pause" : "Play"}
            </button>
            <SliderInput
              label="Spin phase"
              min={0}
              max={0.999}
              step={0.002}
              value={phase}
              className="scrubber"
              formatValue={(value) => `${Math.round(value * 360)} degrees`}
              onChange={(val) => {
                setPlaying(false);
                phaseRef.current = val;
                setPhase(val);
              }}
            />
            <span className="mono-badge">{Math.round(phase * 360)}°</span>
          </div>
        </section>

        <aside className="rail">
          {config && (
            <div className="rail-scroll">
              <SettingsSection title="Logo">
                <label
                  className={`dropzone ${draggingFile ? "dragging" : ""}`}
                  onDragOver={(e) => {
                    e.preventDefault();
                    setDraggingFile(true);
                  }}
                  onDragLeave={() => setDraggingFile(false)}
                  onDrop={(e) => {
                    e.preventDefault();
                    setDraggingFile(false);
                    const file = e.dataTransfer.files[0];
                    if (file) void handleLogoFile(file);
                  }}
                >
                  <input
                    type="file"
                    accept="image/png,image/svg+xml,image/webp,image/jpeg"
                    hidden
                    onChange={(e) => {
                      const file = e.target.files?.[0];
                      if (file) void handleLogoFile(file);
                    }}
                  />
                  <div className="dropzone-main">{logoName}</div>
                  <div className="dropzone-sub">PNG, SVG, WebP, JPEG</div>
                </label>

                <ChoiceGroup
                  label="Sample logos"
                  value={activeSample}
                  options={SAMPLE_LOGOS.map(({ id, label }) => ({ value: id, label }))}
                  onChange={handleSampleClick}
                />

                <label className="checkbox-row">
                  <input
                    type="checkbox"
                    checked={config.extrusion.auto_remove_bg}
                    onChange={(e) =>
                      setConfig({
                        ...config,
                        extrusion: {
                          ...config.extrusion,
                          auto_remove_bg: e.target.checked,
                        },
                      })
                    }
                  />
                  Remove solid corner background (for JPEGs)
                </label>
              </SettingsSection>

              <SettingsSection title="Material and depth">
                <MaterialPicker
                  value={config.material}
                  matchColor={dominantColor ?? rgbToHex(config.custom_color)}
                  onChange={(material) => {
                    if (
                      (material === "custom_chrome" || material === "glossy_plastic") &&
                      dominantColor
                    ) {
                      setConfig({
                        ...config,
                        material,
                        custom_color: hexToRgb(dominantColor),
                      });
                    } else {
                      setConfig({ ...config, material });
                    }
                  }}
                />

                {(config.material === "custom_chrome" || config.material === "glossy_plastic") && (
                  <label className="inline-pair custom-color-control">
                    <span>{config.material === "glossy_plastic" ? "Plastic color" : "Custom color"}</span>
                    <input
                      type="color"
                      className="color-input"
                      value={rgbToHex(config.custom_color)}
                      onChange={(e) =>
                        setConfig({
                          ...config,
                          custom_color: hexToRgb(e.target.value),
                        })
                      }
                    />
                  </label>
                )}

                <SliderControl
                  label="Logo size"
                  value={config.logo_scale}
                  min={0.3}
                  max={1.1}
                  step={0.02}
                  formatValue={(value) => `${value.toFixed(2)}×`}
                  onChange={(logo_scale) => setConfig({ ...config, logo_scale })}
                />
                <SliderControl
                  label="Glossiness"
                  value={1 - config.roughness}
                  min={0.55}
                  max={0.96}
                  step={0.01}
                  formatValue={(value) => `${Math.round(value * 100)}%`}
                  onChange={(glossiness) =>
                    setConfig({ ...config, roughness: 1 - glossiness })
                  }
                />
                <SliderControl
                  label="Extrusion depth"
                  value={config.extrusion.depth}
                  min={0.06}
                  max={0.55}
                  step={0.02}
                  formatValue={(value) => value.toFixed(2)}
                  onChange={(depth) =>
                    setConfig({
                      ...config,
                      extrusion: { ...config.extrusion, depth },
                    })
                  }
                />
                <SliderControl
                  label="Edge bevel"
                  value={config.extrusion.bevel_size}
                  min={0}
                  max={0.06}
                  step={0.002}
                  formatValue={(value) => value.toFixed(3)}
                  onChange={(bevel_size) =>
                    setConfig({
                      ...config,
                      extrusion: { ...config.extrusion, bevel_size },
                    })
                  }
                />
              </SettingsSection>

              <SettingsSection title="Lighting">
                <div className="light-pad-wrap">
                  <div
                    className="light-pad"
                    title="Drag to position key light"
                    onPointerDown={(e) => {
                      e.currentTarget.setPointerCapture(e.pointerId);
                      updateLightFromPad(
                        e.clientX,
                        e.clientY,
                        e.currentTarget.getBoundingClientRect()
                      );
                    }}
                    onPointerMove={(e) => {
                      if (e.buttons !== 1) return;
                      updateLightFromPad(
                        e.clientX,
                        e.clientY,
                        e.currentTarget.getBoundingClientRect()
                      );
                    }}
                  >
                    <div
                      className="light-dot"
                      style={{ left: `${lightDotPos.x}%`, top: `${lightDotPos.y}%` }}
                    />
                  </div>
                  <div className="light-sliders">
                    <SliderControl
                      label="Key light"
                      value={config.lighting.key_intensity}
                      min={0.2}
                      max={2.6}
                      step={0.05}
                      formatValue={(value) => value.toFixed(2)}
                      onChange={(key_intensity) =>
                        setConfig({
                          ...config,
                          lighting: { ...config.lighting, key_intensity },
                        })
                      }
                    />
                    <SliderControl
                      label="Studio reflections"
                      value={config.lighting.env_intensity}
                      min={0.3}
                      max={2.5}
                      step={0.05}
                      formatValue={(value) => value.toFixed(2)}
                      onChange={(env_intensity) =>
                        setConfig({
                          ...config,
                          lighting: { ...config.lighting, env_intensity },
                        })
                      }
                    />
                  </div>
                </div>

                <label className="checkbox-row">
                  <input
                    type="checkbox"
                    checked={config.lighting.bloom_enabled}
                    onChange={(e) =>
                      setConfig({
                        ...config,
                        lighting: {
                          ...config.lighting,
                          bloom_enabled: e.target.checked,
                        },
                      })
                    }
                  />
                  Specular bloom glow
                </label>
              </SettingsSection>

              <SettingsSection title="Hands">
                <ChoiceGroup
                  label="Hands preset"
                  value={config.hands.preset}
                  options={(
                    [
                      ["classic_point", "Classic"],
                      ["chrome_glove", "Chrome"],
                      ["custom", "Custom PNG"],
                      ["none", "Off"],
                    ] as [HandsPreset, string][]
                  ).map(([value, label]) => ({ value, label }))}
                  onChange={(preset) =>
                    setConfig({
                      ...config,
                      hands: { ...config.hands, preset },
                    })
                  }
                />

                {config.hands.preset === "custom" && (
                  <div className="inline-pair">
                    <label className="file-btn">
                      Left PNG
                      <input
                        type="file"
                        accept="image/png,image/webp"
                        hidden
                        onChange={(e) =>
                          void handleCustomHandUpload("left", e.target.files?.[0])
                        }
                      />
                    </label>
                    <label className="file-btn">
                      Right PNG
                      <input
                        type="file"
                        accept="image/png,image/webp"
                        hidden
                        onChange={(e) =>
                          void handleCustomHandUpload("right", e.target.files?.[0])
                        }
                      />
                    </label>
                  </div>
                )}

                {config.hands.preset !== "none" && (
                  <>
                    <SliderControl
                      label="Hand scale"
                      value={config.hands.scale}
                      min={0.5}
                      max={1.6}
                      step={0.05}
                      formatValue={(value) => `${value.toFixed(2)}×`}
                      onChange={(scale) =>
                        setConfig({
                          ...config,
                          hands: { ...config.hands, scale },
                        })
                      }
                    />
                    <SliderControl
                      label="Inward / outward spread"
                      value={config.hands.spread_x}
                      min={-0.35}
                      max={0.35}
                      step={0.02}
                      formatValue={(value) => value.toFixed(2)}
                      onChange={(spread_x) =>
                        setConfig({
                          ...config,
                          hands: { ...config.hands, spread_x },
                        })
                      }
                    />
                  </>
                )}
              </SettingsSection>

              <SettingsSection title="Background">
                <ChoiceGroup
                  label="Background style"
                  value={config.background.type}
                  options={(
                    [
                      ["solid", "Solid"],
                      ["studio_dark", "Studio"],
                      ["gradient", "Gradient"],
                      ["transparent", "Transparent"],
                      ["custom_image", "Image"],
                    ] as [BackgroundConfig["type"], string][]
                  ).map(([value, label]) => ({ value, label }))}
                  onChange={(type) => {
                    if (type === "studio_dark") {
                      setConfig({ ...config, background: { type: "studio_dark" } });
                    } else if (type === "solid") {
                      setConfig({
                        ...config,
                        background: { type: "solid", color: [0, 0, 0, 255] },
                      });
                    } else if (type === "gradient") {
                      setConfig({
                        ...config,
                        background: {
                          type: "gradient",
                          top: [24, 34, 64],
                          bottom: [7, 9, 14],
                          spotlight: true,
                        },
                      });
                    } else if (type === "transparent") {
                      setConfig({ ...config, background: { type: "transparent" } });
                    } else {
                      setConfig({ ...config, background: { type: "custom_image" } });
                    }
                  }}
                />

                {config.background.type === "solid" && (
                  <div className="inline-pair">
                    <input
                      type="color"
                      className="color-input"
                      value={rgbToHex([
                        config.background.color[0],
                        config.background.color[1],
                        config.background.color[2],
                      ])}
                      onChange={(e) => {
                        const [r, g, b] = hexToRgb(e.target.value);
                        setConfig({
                          ...config,
                          background: { type: "solid", color: [r, g, b, 255] },
                        });
                      }}
                    />
                    <span className="control-val">Background color</span>
                  </div>
                )}

                {config.background.type === "gradient" && (
                  <div className="inline-pair">
                    <input
                      type="color"
                      className="color-input"
                      value={rgbToHex(config.background.top)}
                      onChange={(e) => {
                        if (config.background.type !== "gradient") return;
                        setConfig({
                          ...config,
                          background: {
                            ...config.background,
                            top: hexToRgb(e.target.value),
                          },
                        });
                      }}
                    />
                    <input
                      type="color"
                      className="color-input"
                      value={rgbToHex(config.background.bottom)}
                      onChange={(e) => {
                        if (config.background.type !== "gradient") return;
                        setConfig({
                          ...config,
                          background: {
                            ...config.background,
                            bottom: hexToRgb(e.target.value),
                          },
                        });
                      }}
                    />
                    <span className="control-val">Top / Bottom</span>
                  </div>
                )}

                {config.background.type === "custom_image" && (
                  <label className="file-btn">
                    Upload Background Image
                    <input
                      type="file"
                      accept="image/png,image/jpeg,image/webp"
                      hidden
                      onChange={(e) => void handleCustomBgUpload(e.target.files?.[0])}
                    />
                  </label>
                )}
              </SettingsSection>
            </div>
          )}

          <div className="export-dock">
            {error && <div className="status-error">{error}</div>}
            {exportState && (
              <div className="progress-track">
                <div
                  className="progress-fill"
                  style={{ width: `${Math.round(exportState.progress * 100)}%` }}
                />
              </div>
            )}
            <div className="export-options">
              <select
                className="select-input"
                value={exportRes}
                aria-label="Export resolution"
                onChange={(e) => setExportRes(e.target.value as "720p" | "1080p")}
              >
                <option value="720p">720p HD</option>
                <option value="1080p">1080p Full HD</option>
              </select>
              <select
                className="select-input"
                value={exportFps}
                aria-label="Export frame rate"
                onChange={(e) => setExportFps(parseInt(e.target.value, 10))}
              >
                <option value={30}>30 fps</option>
                <option value={60}>60 fps</option>
              </select>
              <span className="mono-badge" style={{ alignSelf: "center" }}>
                {ASPECT_EXPORT_DIMS[aspect][exportRes].w}×
                {ASPECT_EXPORT_DIMS[aspect][exportRes].h}
              </span>
            </div>
            <div className="export-buttons">
              <button
                type="button"
                className="btn-primary"
                disabled={!ready || !!exportState}
                onClick={() => void handleExport("mp4")}
              >
                {exportState?.kind === "mp4"
                  ? `Exporting ${Math.round(exportState.progress * 100)}%`
                  : "Export MP4"}
              </button>
              <button
                type="button"
                className="btn-secondary"
                disabled={!ready || !!exportState}
                onClick={() => void handleExport("gif")}
              >
                {exportState?.kind === "gif" ? "Encoding GIF..." : "Export GIF"}
              </button>
            </div>
          </div>
        </aside>
      </main>
    </div>
  );
}
