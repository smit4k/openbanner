use gif::{Encoder, Frame, Repeat};
use image::RgbaImage;

use crate::error::{OpenBannerError, Result};

/// Encodes a sequence of RGBA frames into an infinitely looping animated GIF.
pub fn encode_gif(frames: &[RgbaImage], width: u32, height: u32, fps: u32) -> Result<Vec<u8>> {
    if width == 0 || height == 0 || width > u16::MAX as u32 || height > u16::MAX as u32 {
        return Err(OpenBannerError::InvalidDimensions { width, height });
    }

    let mut out = Vec::new();
    {
        let mut encoder = Encoder::new(&mut out, width as u16, height as u16, &[])?;
        encoder.set_repeat(Repeat::Infinite)?;

        // GIF frame delay is in units of 10ms (centiseconds).
        let delay_cs = ((100.0 / fps.max(1) as f32).round() as u16).max(2);

        for img in frames {
            if img.width() != width || img.height() != height {
                return Err(OpenBannerError::InvalidDimensions {
                    width: img.width(),
                    height: img.height(),
                });
            }
            let mut raw = img.as_raw().clone();
            let mut frame = Frame::from_rgba_speed(width as u16, height as u16, &mut raw, 10);
            frame.delay = delay_cs;
            encoder.write_frame(&frame)?;
        }
    }

    Ok(out)
}
