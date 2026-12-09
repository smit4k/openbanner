use thiserror::Error;

/// Errors produced by `openbanner-core` during logo ingestion, meshing, rendering, or export.
#[derive(Debug, Error)]
pub enum OpenBannerError {
    /// Failed to decode a raster image (PNG, JPEG, WebP).
    #[error("failed to decode image: {0}")]
    ImageDecode(#[from] image::ImageError),

    /// Failed to parse or rasterize an SVG document.
    #[error("failed to parse SVG: {0}")]
    SvgParse(String),

    /// The uploaded logo has no visible pixels above the alpha threshold.
    #[error("logo contains no visible opaque pixels")]
    EmptyLogo,

    /// Polygon triangulation failed for the extracted logo contours.
    #[error("failed to triangulate logo contour: {0}")]
    Triangulation(String),

    /// Failed to encode an animated GIF.
    #[error("failed to encode GIF: {0}")]
    GifEncode(#[from] gif::EncodingError),

    /// Requested output dimensions are invalid (zero or mismatched).
    #[error("invalid output dimensions {width}x{height}")]
    InvalidDimensions {
        /// Frame width in pixels.
        width: u32,
        /// Frame height in pixels.
        height: u32,
    },
}

/// Convenience result alias for `openbanner-core`.
pub type Result<T> = std::result::Result<T, OpenBannerError>;
