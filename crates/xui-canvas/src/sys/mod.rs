//! Platform boundary of the canvas backend. Every `unsafe` block in the crate
//! lives under this module: [`gl`] wraps `glutin`'s context creation and the
//! `glow` loader behind a safe API, [`double_click`] reads the system's
//! double-click thresholds, [`animation`] its animation preference and
//! [`child_window`] parents a `winit` window to another. In a browser there is
//! only [`page_canvas`], the handle of a canvas element.

#[cfg(feature = "winit-backend")]
pub(crate) mod animation;
#[cfg(feature = "winit-backend")]
pub(crate) mod child_window;
#[cfg(feature = "winit-backend")]
pub(crate) mod double_click;
#[cfg(feature = "winit-backend")]
pub(crate) mod gl;
#[cfg(all(feature = "web-backend", target_arch = "wasm32", target_os = "unknown"))]
pub(crate) mod page_canvas;
