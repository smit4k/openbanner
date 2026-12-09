use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use clap::{Parser, ValueEnum};
use openbanner_core::BannerScene;
use openbanner_core::scene::{BackgroundConfig, HandsPreset, MaterialPreset, RenderConfig};
use rayon::prelude::*;

#[derive(Debug, Clone, Copy, ValueEnum)]
enum OutputFormat {
    Mp4,
    Gif,
    Png,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliMaterial {
    MatchLogo,
    LiquidChrome,
    Gold,
    RoseGold,
    Obsidian,
    Custom,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliHands {
    Classic,
    Chrome,
    Custom,
    None,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliBackground {
    Black,
    Studio,
    Transparent,
    Solid,
}

#[derive(Debug, Parser)]
#[command(
    name = "openbanner",
    version,
    about = "Free 3D spinning liquid-chrome TikTok banner generator"
)]
struct Args {
    /// Input logo file (PNG, SVG, WebP, or JPEG).
    #[arg(short, long)]
    logo: PathBuf,

    /// Output file path (.mp4, .gif, or .png).
    #[arg(short, long)]
    output: PathBuf,

    /// Output format (inferred from --output extension if omitted).
    #[arg(short, long, value_enum)]
    format: Option<OutputFormat>,

    /// Output width in pixels.
    #[arg(long, default_value_t = 1920)]
    width: u32,

    /// Output height in pixels.
    #[arg(long, default_value_t = 1080)]
    height: u32,

    /// Frames per second for MP4/GIF loops.
    #[arg(long, default_value_t = 60)]
    fps: u32,

    /// Duration of one full 360-degree spin loop in seconds.
    #[arg(long, default_value_t = 3.0)]
    duration: f32,

    /// Surface material preset.
    #[arg(long, value_enum, default_value_t = CliMaterial::MatchLogo)]
    material: CliMaterial,

    /// Optional custom hex color override (e.g. "#38bdf8").
    #[arg(long)]
    color: Option<String>,

    /// 3D extrusion depth.
    #[arg(long, default_value_t = 0.24)]
    depth: f32,

    /// Bevel chamfer size.
    #[arg(long, default_value_t = 0.024)]
    bevel: f32,

    /// Pointing hand overlay style.
    #[arg(long, value_enum, default_value_t = CliHands::Classic)]
    hands: CliHands,

    /// Optional custom left hand PNG path.
    #[arg(long)]
    left_hand: Option<PathBuf>,

    /// Optional custom right hand PNG path.
    #[arg(long)]
    right_hand: Option<PathBuf>,

    /// Background style.
    #[arg(long, value_enum, default_value_t = CliBackground::Black)]
    bg: CliBackground,

    /// Solid background hex color (e.g. "#000000") when --bg solid is used.
    #[arg(long, default_value = "#000000")]
    bg_color: String,

    /// Automatically key out solid corner backgrounds (useful for JPEGs).
    #[arg(long, default_value_t = false)]
    auto_remove_bg: bool,

    /// Supersampling factor (1 or 2).
    #[arg(long, default_value_t = 2)]
    supersample: u8,

    /// Normalized phase in [0.0, 1.0) when rendering a single PNG frame.
    #[arg(long, default_value_t = 0.12)]
    phase: f32,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let format = resolve_format(args.format, &args.output)?;

    let explicit_color = args
        .color
        .as_deref()
        .map(parse_hex_rgb)
        .transpose()
        .context("invalid --color hex")?;

    let mut cfg = RenderConfig {
        material: match args.material {
            CliMaterial::MatchLogo | CliMaterial::Custom => MaterialPreset::CustomChrome,
            CliMaterial::LiquidChrome => MaterialPreset::LiquidChrome,
            CliMaterial::Gold => MaterialPreset::Gold,
            CliMaterial::RoseGold => MaterialPreset::RoseGold,
            CliMaterial::Obsidian => MaterialPreset::Obsidian,
        },
        custom_color: explicit_color.unwrap_or([220, 232, 248]),
        supersample: args.supersample.clamp(1, 2),
        background: match args.bg {
            CliBackground::Black => BackgroundConfig::Solid {
                color: [0, 0, 0, 255],
            },
            CliBackground::Studio => BackgroundConfig::StudioDark,
            CliBackground::Transparent => BackgroundConfig::Transparent,
            CliBackground::Solid => {
                let [r, g, b] = parse_hex_rgb(&args.bg_color).context("invalid --bg-color hex")?;
                BackgroundConfig::Solid {
                    color: [r, g, b, 255],
                }
            }
        },
        ..Default::default()
    };
    cfg.extrusion.depth = args.depth;
    cfg.extrusion.bevel_size = args.bevel;
    cfg.extrusion.auto_remove_bg = args.auto_remove_bg;

    cfg.hands.preset = if args.left_hand.is_some() || args.right_hand.is_some() {
        HandsPreset::Custom
    } else {
        match args.hands {
            CliHands::Classic => HandsPreset::ClassicPoint,
            CliHands::Chrome => HandsPreset::ChromeGlove,
            CliHands::Custom => HandsPreset::Custom,
            CliHands::None => HandsPreset::None,
        }
    };

    let logo_bytes =
        fs::read(&args.logo).with_context(|| format!("failed to read {}", args.logo.display()))?;

    let mut scene = BannerScene::new(cfg);
    scene
        .set_logo_bytes(&logo_bytes)
        .context("failed to process logo into 3D mesh")?;
    if let Some(color) = explicit_color {
        scene.config.custom_color = color;
    }

    let left_bytes = args.left_hand.as_deref().map(fs::read).transpose()?;
    let right_bytes = args.right_hand.as_deref().map(fs::read).transpose()?;
    if left_bytes.is_some() || right_bytes.is_some() {
        scene.set_custom_hands(left_bytes.as_deref(), right_bytes.as_deref())?;
    }

    match format {
        OutputFormat::Png => {
            let frame = scene.render_frame(args.width, args.height, args.phase)?;
            frame
                .save(&args.output)
                .with_context(|| format!("failed to write {}", args.output.display()))?;
            println!("Saved PNG frame to {}", args.output.display());
        }
        OutputFormat::Gif => {
            let gif_bytes = scene.export_gif(args.width, args.height, args.fps, args.duration)?;
            fs::write(&args.output, gif_bytes)
                .with_context(|| format!("failed to write {}", args.output.display()))?;
            println!("Saved animated GIF to {}", args.output.display());
        }
        OutputFormat::Mp4 => {
            export_mp4_via_ffmpeg(
                &scene,
                &args.output,
                args.width,
                args.height,
                args.fps,
                args.duration,
            )?;
            println!("Saved MP4 video to {}", args.output.display());
        }
    }

    Ok(())
}

fn export_mp4_via_ffmpeg(
    scene: &BannerScene,
    output: &Path,
    width: u32,
    height: u32,
    fps: u32,
    duration_secs: f32,
) -> Result<()> {
    let total_frames = ((fps.max(1) as f32) * duration_secs.max(0.2)).round().max(1.0) as usize;
    let size_arg = format!("{width}x{height}");
    let fps_arg = fps.max(1).to_string();

    let mut child = Command::new("ffmpeg")
        .args([
            "-y",
            "-loglevel",
            "error",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            &size_arg,
            "-r",
            &fps_arg,
            "-i",
            "-",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-crf",
            "16",
            "-preset",
            "medium",
            "-movflags",
            "+faststart",
        ])
        .arg(output)
        .stdin(Stdio::piped())
        .spawn()
        .context("failed to spawn ffmpeg (ensure ffmpeg is installed on PATH)")?;

    let mut stdin = child
        .stdin
        .take()
        .context("failed to open ffmpeg stdin pipe")?;

    // Render in parallel batches of 16 frames to bound peak memory usage at 1080p.
    let indices: Vec<usize> = (0..total_frames).collect();
    for chunk in indices.chunks(16) {
        let frames: Vec<Vec<u8>> = chunk
            .par_iter()
            .map(|&i| {
                let t = i as f32 / total_frames as f32;
                scene
                    .render_frame(width, height, t)
                    .map(|img| img.into_raw())
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;

        for raw in frames {
            stdin.write_all(&raw)?;
        }
    }

    drop(stdin);
    let status = child.wait()?;
    if !status.success() {
        bail!("ffmpeg exited with status {status}");
    }
    Ok(())
}

fn resolve_format(explicit: Option<OutputFormat>, output: &Path) -> Result<OutputFormat> {
    if let Some(fmt) = explicit {
        return Ok(fmt);
    }
    let ext = output
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    match ext.as_deref() {
        Some("mp4") => Ok(OutputFormat::Mp4),
        Some("gif") => Ok(OutputFormat::Gif),
        Some("png") => Ok(OutputFormat::Png),
        _ => bail!(
            "could not infer format from '{}'; specify --format mp4|gif|png",
            output.display()
        ),
    }
}

fn parse_hex_rgb(hex: &str) -> Result<[u8; 3]> {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() != 6 {
        bail!("expected 6 hex digits, got '{hex}'");
    }
    let r = u8::from_str_radix(&clean[0..2], 16)?;
    let g = u8::from_str_radix(&clean[2..4], 16)?;
    let b = u8::from_str_radix(&clean[4..6], 16)?;
    Ok([r, g, b])
}
