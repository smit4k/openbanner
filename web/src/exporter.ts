import { ArrayBufferTarget, Muxer } from "mp4-muxer";
import type { OpenBannerEngine } from "@wasm";

export interface ExportOptions {
  width: number;
  height: number;
  fps: number;
  durationSecs: number;
  onProgress?: (fraction: number) => void;
}

const AVC_CODECS = ["avc1.64002a", "avc1.4d002a", "avc1.420028", "avc1.42001f"];

async function pickSupportedAvcCodec(
  width: number,
  height: number,
  fps: number
): Promise<string | null> {
  if (typeof VideoEncoder === "undefined") {
    return null;
  }
  for (const codec of AVC_CODECS) {
    try {
      const support = await VideoEncoder.isConfigSupported({
        codec,
        width,
        height,
        bitrate: 10_000_000,
        framerate: fps,
      });
      if (support.supported) {
        return codec;
      }
    } catch {
      // Try next profile.
    }
  }
  return null;
}

export async function exportMp4(
  engine: OpenBannerEngine,
  opts: ExportOptions
): Promise<Blob> {
  const width = opts.width % 2 === 0 ? opts.width : opts.width - 1;
  const height = opts.height % 2 === 0 ? opts.height : opts.height - 1;
  const fps = Math.max(1, Math.round(opts.fps));
  const totalFrames = Math.max(1, Math.round(fps * Math.max(0.2, opts.durationSecs)));

  const codec = await pickSupportedAvcCodec(width, height, fps);
  if (!codec) {
    throw new Error(
      "WebCodecs H.264 encoding is not supported in this browser. Try Chrome, Edge, or Safari 16.4+, or export as GIF."
    );
  }

  const target = new ArrayBufferTarget();
  const muxer = new Muxer({
    target,
    video: {
      codec: "avc",
      width,
      height,
    },
    fastStart: "in-memory",
  });

  let encoderError: Error | null = null;
  const encoder = new VideoEncoder({
    output: (chunk, meta) => {
      muxer.addVideoChunk(chunk, meta);
    },
    error: (err) => {
      encoderError = err instanceof Error ? err : new Error(String(err));
    },
  });

  const bitrate = width >= 1920 || height >= 1920 ? 12_000_000 : 7_000_000;
  encoder.configure({
    codec,
    width,
    height,
    bitrate,
    framerate: fps,
  });

  const frameDurationUs = Math.round(1_000_000 / fps);

  for (let i = 0; i < totalFrames; i++) {
    if (encoderError) {
      throw encoderError;
    }
    const t = i / totalFrames;
    const rgba = engine.render_frame_rgba(width, height, t);
    const frame = new VideoFrame(rgba.buffer, {
      format: "RGBA",
      codedWidth: width,
      codedHeight: height,
      timestamp: i * frameDurationUs,
      duration: frameDurationUs,
    });

    const keyFrame = i % fps === 0;
    encoder.encode(frame, { keyFrame });
    frame.close();

    opts.onProgress?.((i + 1) / totalFrames);
    // Keep browser UI responsive during frame rendering.
    if (i % 2 === 0) {
      await new Promise((resolve) => setTimeout(resolve, 0));
    }
  }

  await encoder.flush();
  encoder.close();
  if (encoderError) {
    throw encoderError;
  }

  muxer.finalize();
  return new Blob([target.buffer], { type: "video/mp4" });
}

export async function exportGif(
  engine: OpenBannerEngine,
  opts: ExportOptions
): Promise<Blob> {
  opts.onProgress?.(0.15);
  await new Promise((resolve) => setTimeout(resolve, 20));
  const bytes = engine.export_gif(
    opts.width,
    opts.height,
    Math.max(1, Math.round(opts.fps)),
    opts.durationSecs
  );
  opts.onProgress?.(1);
  return new Blob([bytes.buffer as ArrayBuffer], { type: "image/gif" });
}

export function triggerDownload(blob: Blob, filename: string): void {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
