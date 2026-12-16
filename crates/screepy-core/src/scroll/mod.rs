pub mod place;
pub mod stitch;
pub mod work;

use crate::capture::OutputInfo;
use crate::geom::{PixelRect, Rect};

#[derive(Clone, Debug, PartialEq)]
pub struct ScrollRequest {
    pub output: OutputInfo,
    pub area: Rect,
    pub crop: PixelRect,
    pub k: f64,
}
