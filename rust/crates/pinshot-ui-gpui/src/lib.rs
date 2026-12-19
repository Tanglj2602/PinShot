//! The Windows GPUI view receives a native raster and typed host output
//! callbacks. It does not start a capture executable or inspect command-line
//! flags, and does not write a separate settings or history file.
#[cfg(any(windows, test))]
mod geometry;
#[cfg(any(windows, test))]
mod icons;

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use windows::*;
