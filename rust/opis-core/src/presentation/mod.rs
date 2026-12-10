mod common;
mod odp;
mod pptx;
mod pptx_layout;
mod pptx_render;
mod shapes;
mod theme;

use crate::detect::base_metadata;
use crate::model::{DocumentFormat, OpisError, PresentationDocument};

pub fn parse_presentation_impl(
    path: &str,
    image_cache_dir: &str,
) -> Result<PresentationDocument, OpisError> {
    let mut meta = base_metadata(path, None)?;
    match meta.format {
        DocumentFormat::Pptx => pptx::parse_pptx(path, image_cache_dir, &mut meta),
        DocumentFormat::Odp => odp::parse_odp(path, image_cache_dir, &mut meta),
        other => Err(OpisError::UnsupportedFormat {
            detail: format!("Expected PPTX/ODP format, got {other:?}"),
        }),
    }
}
