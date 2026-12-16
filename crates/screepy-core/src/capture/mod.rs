pub mod desk;
pub mod pixels;
mod span;

pub use span::{bounds, compose, scale_of, sharpest};

#[derive(Clone, Debug, PartialEq)]
pub struct OutputInfo {
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
