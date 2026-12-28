use super::*;

/// A backend that only creates its window when the loop starts, like `winit`:
/// `run_with` reports a real DPI and then builds the app, so a test can prove
/// the deferred path lays out at that DPI.
#[derive(Default)]
struct DeferredBackend {
    dpi: Cell<u32>,
    /// Whether it keeps the app when `run` returns, as in a browser.
    keeps: bool,
    kept: RefCell<Option<Rc<dyn std::any::Any>>>,
    /// Whether the window was closed.
    closed: Cell<bool>,
}

impl Backend for DeferredBackend {
    fn run(&self) -> i32 {
        0
    }

    fn run_with(&self, _window: WindowId, on_ready: &mut dyn FnMut()) -> i32 {
        // The platform window now exists and reports a real (non-96) DPI.
        self.dpi.set(120);
        on_ready();
        0
    }

    fn keep_running(&self, app: Rc<dyn std::any::Any>) -> bool {
        if self.keeps {
            *self.kept.borrow_mut() = Some(app);
        }
        self.keeps
    }

    fn quit(&self, _code: i32) {}

    fn wake(&self, _window: WindowId) {}

    fn waker(&self, _window: WindowId) -> Waker {
        Box::new(|| {})
    }

    fn set_event_sink(&self, _window: WindowId, _sink: Rc<dyn crate::router::WidgetHost>) {}

    fn open_window(&self, _spec: &PlatformSpec) -> BackendResult<WindowId> {
        Ok(WindowId::from_raw(1))
    }

    fn close_window(&self, _window: WindowId) {
        self.closed.set(true);
    }

    fn create(&self, _parent: ParentRef, _spec: &NodeSpec) -> BackendResult<WidgetId> {
        Err(BackendError::CreateFailed("deferred test backend"))
    }

    fn destroy(&self, _id: WidgetId) {}

    fn apply_moves(&self, _window: WindowId, _moves: &[(WidgetId, Rect)]) {}

    fn set_visible(&self, _id: WidgetId, _visible: bool) {}

    fn set_enabled(&self, _id: WidgetId, _enabled: bool) {}

    fn focus(&self, _id: WidgetId) {}

    fn set_text(&self, _id: WidgetId, _text: &str) {}

    fn invalidate(&self, _id: WidgetId) {}

    fn invalidate_rect(&self, _id: WidgetId, _rect: Rect) {}

    fn set_painter(&self, _id: WidgetId, _painter: Painter) {}

    fn measure_text(&self, _text: &str, _style: &TextStyle, _dpi: u32) -> TextMetrics {
        TextMetrics {
            width: 0,
            height: 0,
            ascent: 0,
            descent: 0,
        }
    }

    fn dpi(&self, _window: WindowId) -> u32 {
        self.dpi.get()
    }

    fn client_rect(&self, _window: WindowId) -> Rect {
        Rect::new(0, 0, 640, 480)
    }

    fn set_theme(&self, _window: WindowId, _theme: &Theme) {}

    fn set_timer(&self, _window: WindowId, _millis: u32) -> TimerId {
        TimerId(0)
    }

    fn kill_timer(&self, _window: WindowId, _id: TimerId) {}
}

#[test]
fn run_app_builds_the_app_after_the_window_reports_its_dpi() {
    struct Recording {
        received: Rc<RefCell<Vec<u32>>>,
    }

    impl App for Recording {
        type Msg = u32;

        fn update(&mut self, msg: u32, _ui: &mut Ui<u32>) {
            self.received.borrow_mut().push(msg);
        }
    }

    let backend: Rc<dyn Backend> = Rc::new(DeferredBackend::default());
    let seen_dpi = Rc::new(Cell::new(0u32));
    let received = Rc::new(RefCell::new(Vec::new()));
    let seen_for_make = Rc::clone(&seen_dpi);
    let received_for_make = Rc::clone(&received);

    run_app(backend, PlatformSpec::new("deferred"), move |ui| {
        seen_for_make.set(ui.dpi());
        // Queue a message while building; `prime` must drain it once the
        // app exists, even though the sink already exists.
        ui.emit(7);
        Recording {
            received: received_for_make,
        }
    })
    .expect("the app ran");

    assert_eq!(seen_dpi.get(), 120, "make saw the window's real DPI");
    assert_eq!(
        *received.borrow(),
        vec![7],
        "a message queued by make reached `App::update`"
    );
}

#[test]
fn a_backend_whose_loop_is_not_its_own_keeps_the_app() {
    struct Alive {
        _life: Rc<()>,
    }

    impl App for Alive {
        type Msg = ();

        fn update(&mut self, _msg: (), _ui: &mut Ui<()>) {}
    }

    for keeps in [true, false] {
        let backend = Rc::new(DeferredBackend {
            keeps,
            ..DeferredBackend::default()
        });
        let life = Rc::new(());
        let of_app = Rc::clone(&life);
        let dynamic: Rc<dyn Backend> = backend.clone();
        run_app(dynamic, PlatformSpec::new("hosted"), move |_| Alive {
            _life: of_app,
        })
        .expect("the app ran");
        assert_eq!(Rc::strong_count(&life) == 2, keeps, "the app lives on");
        assert_eq!(backend.closed.get(), !keeps, "its window stays open");
    }
}

#[test]
fn a_backend_that_leaves_reduced_motion_alone_reports_no_preference() {
    // `DeferredBackend` implements only the methods without a default, as an
    // existing backend written before `prefers_reduced_motion` does.
    let backend = DeferredBackend::default();
    assert!(!backend.prefers_reduced_motion());
}

#[test]
fn a_backend_that_implements_no_clock_and_no_frames_gets_instant_changes() {
    use crate::motion::{Animated, Motion};

    // `DeferredBackend` leaves `now` and `request_frame` at their defaults.
    let backend: Rc<dyn Backend> = Rc::new(DeferredBackend::default());
    let window = backend.open_window(&PlatformSpec::new("plain")).unwrap();
    assert_eq!(backend.now(), None);
    assert!(!backend.request_frame(window));

    let core: Rc<Core<u32>> = Core::new(Rc::clone(&backend), window);
    let ui = Ui::new(core);
    assert!(!ui.animations());
    let value = Rc::new(Animated::new(0.0));
    ui.animate(WidgetId::from_raw(1), &value, 1.0, Motion::TRAVEL);
    assert_eq!(value.value(ui.frame_time()), 1.0);
}
