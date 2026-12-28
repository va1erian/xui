//! [`app`]: a window on the right backend in one call, with headless
//! screenshots for free.

use std::cell::RefCell;
use std::rc::Rc;

use xui_canvas::OffscreenBackend;
use xui_canvas::snapshot::{Gallery, SnapshotError};
use xui_core::app::{App, Ui};
use xui_core::backend::{Backend, BackendError, PlatformSpec, Result, WindowIcon};
use xui_core::{Dip, Theme};

/// Starts describing an app window titled `title`, on the backend
/// [`default_backend`] picks:
///
/// ```no_run
/// use xui::prelude::*;
///
/// struct Hello;
///
/// impl App for Hello {
///     type Msg = ();
///     fn update(&mut self, _msg: (), _ui: &mut Ui<()>) {}
/// }
///
/// fn main() -> Result<()> {
///     xui::app("Hello").size(320, 120).run(|ui| {
///         ui.root(column().padding(16).child(label("Hello, world")))?;
///         Ok(Hello)
///     })
/// }
/// ```
pub fn app(title: impl Into<String>) -> Launch {
    Launch {
        inner: xui_core::app(title),
        backend: None,
    }
}

/// An app window about to run; see [`app`].
pub struct Launch {
    inner: xui_core::Launch,
    backend: Option<Rc<dyn Backend>>,
}

impl Launch {
    /// The window's initial client size, in design units.
    pub fn size(mut self, width: impl Into<Dip>, height: impl Into<Dip>) -> Launch {
        self.inner = self.inner.size(width, height);
        self
    }

    /// The app's icon, inherited by the windows it opens later; see
    /// [`xui_core::Launch::icon`].
    pub fn icon(mut self, icon: impl Into<WindowIcon>) -> Launch {
        self.inner = self.inner.icon(icon);
        self
    }

    /// Adjusts the rest of the window's [`PlatformSpec`].
    pub fn spec(mut self, f: impl FnOnce(PlatformSpec) -> PlatformSpec) -> Launch {
        self.inner = self.inner.spec(f);
        self
    }

    /// Runs on `backend` instead of the default one.
    pub fn backend(mut self, backend: Rc<dyn Backend>) -> Launch {
        self.backend = Some(backend);
        self
    }

    /// Opens the window, builds the app with `make` and runs it, as
    /// [`xui_core::Launch::run`] does.
    ///
    /// With `XUI_SNAPSHOT=<dir>` the app instead renders headlessly, saves
    /// `<exe>-light.png` and `<exe>-dark.png` into `<dir>` and ends; with
    /// `XUI_BACKEND=offscreen` it runs headlessly without saving.
    pub fn run<A, F>(self, make: F) -> Result<()>
    where
        A: App,
        F: FnOnce(&mut Ui<A::Msg>) -> Result<A>,
    {
        let gallery = Gallery::from_env();
        let (backend, offscreen) = match self.backend {
            Some(backend) => (backend, None),
            None if gallery.offscreen() => {
                let offscreen = Rc::new(OffscreenBackend::new());
                (Rc::clone(&offscreen) as Rc<dyn Backend>, Some(offscreen))
            }
            None => (default_backend(), None),
        };
        let failed: Rc<RefCell<Option<BackendError>>> = Rc::default();
        let failure = Rc::clone(&failed);
        self.inner.backend(backend).run(move |ui| {
            let app = make(ui)?;
            if let Some(offscreen) = offscreen {
                save_snapshots(&offscreen, ui, gallery, failure);
            }
            Ok(app)
        })?;
        failed.take().map_or(Ok(()), Err)
    }
}

/// The backend an app runs on by default: the portable software backend.
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
pub fn default_backend() -> Rc<dyn Backend> {
    Rc::new(xui_canvas::WinitBackend::new())
}

/// The backend an app runs on by default: the page's. Running the app returns at
/// once there, and the app goes on.
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub fn default_backend() -> Rc<dyn Backend> {
    Rc::new(xui_canvas::WebBackend::new())
}

/// Arranges for the offscreen run to save a light and a dark screenshot named
/// after the executable once the app is built, then end. A capture or save
/// that fails is kept in `failed` for [`Launch::run`] to return.
fn save_snapshots<M: 'static>(
    backend: &OffscreenBackend,
    ui: &Ui<M>,
    gallery: Gallery,
    failed: Rc<RefCell<Option<BackendError>>>,
) {
    if gallery.dir().is_none() {
        return;
    }
    let ui = ui.clone();
    let name = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "app".to_string());
    backend.set_run_hook(move || {
        for (variant, theme) in [("light", Theme::light()), ("dark", Theme::dark())] {
            ui.set_theme(theme);
            let saved = ui
                .capture()
                .map_err(SnapshotError::from)
                .and_then(|image| gallery.save(&name, variant, &image));
            if let Err(error) = saved {
                *failed.borrow_mut() =
                    Some(BackendError::Other(format!("{name}-{variant}: {error}")));
                return;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use xui_canvas::OffscreenBackend;
    use xui_core::backend::Backend;
    use xui_core::{Image, WindowIcon};

    struct Quiet;

    impl xui_core::App for Quiet {
        type Msg = ();

        fn update(&mut self, _msg: (), _ui: &mut xui_core::Ui<()>) {}
    }

    #[test]
    fn the_launch_icon_reaches_the_window() {
        let backend = Rc::new(OffscreenBackend::new());
        let image = Image::from_rgba(2, 2, vec![0x40; 16]).expect("image");
        let mut seen = None;
        super::app("icon")
            .icon(image.clone())
            .backend(Rc::clone(&backend) as Rc<dyn Backend>)
            .run(|ui| {
                seen = Some(backend.window_icon(ui.window()));
                Ok(Quiet)
            })
            .expect("the app ran");
        assert_eq!(seen, Some(Some(WindowIcon::image(image))));
    }
}
