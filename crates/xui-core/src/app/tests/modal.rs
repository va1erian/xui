//! Modal windows: who owns them, and when their owner comes back.

use super::*;
use crate::backend::headless::WindowCall::{self, Closed, Enabled};

struct Idle;

impl App for Idle {
    type Msg = ();

    fn update(&mut self, _msg: (), _ui: &mut Ui<()>) {}
}

/// Enabling and closing calls, without the theme ones.
fn calls(backend: &HeadlessBackend) -> Vec<WindowCall> {
    let mut calls = backend.window_calls();
    calls.retain(|call| matches!(call, Enabled(..) | Closed(..)));
    calls
}

#[test]
fn a_modal_window_is_owned_by_its_opener_and_a_plain_one_is_not() {
    let (backend, window, _core, ui) = setup();
    let child = ui
        .open_window(PlatformSpec::new("plain"), |_| Idle)
        .unwrap();
    assert_eq!(backend.window_owner(child.window()), None);
    child.close();
    assert_eq!(
        calls(&backend),
        [Closed(child.window())],
        "nothing disabled"
    );

    let seen = Cell::new(None);
    let _: Option<()> = ui.open_modal(PlatformSpec::new("modal"), |child| {
        seen.set(backend.window_owner(child.window()));
        Idle
    });
    assert_eq!(seen.get(), Some(window));
}

#[test]
fn a_user_close_gives_the_owner_back_before_the_modal_is_destroyed() {
    let (backend, window, _core, ui) = setup();
    let weak = Rc::downgrade(&backend);
    backend.on_modal(move |modal| {
        let backend = weak.upgrade().unwrap();
        assert!(!backend.window_enabled(window), "disabled while it runs");
        backend.inject(modal, WidgetId::NONE, Event::Close);
    });
    let modal = Cell::new(None);
    let _: Option<()> = ui.open_modal(PlatformSpec::new("modal"), |child| {
        modal.set(Some(child.window()));
        Idle
    });
    let modal = modal.get().unwrap();
    assert_eq!(
        calls(&backend),
        [Enabled(window, false), Enabled(window, true), Closed(modal)]
    );
}

#[test]
fn the_app_closing_its_modal_gives_the_owner_back_first() {
    let (backend, window, _core, ui) = setup();
    let modal = Cell::new(None);
    let result: Option<u32> = ui.open_modal(PlatformSpec::new("modal"), |child| {
        modal.set(Some(child.window()));
        child.close_with_result(7u32);
        Idle
    });
    assert_eq!(result, Some(7));
    let modal = modal.get().unwrap();
    assert_eq!(
        calls(&backend),
        [Enabled(window, false), Enabled(window, true), Closed(modal)]
    );
}

#[test]
fn a_modal_that_fails_to_build_leaves_its_owner_enabled() {
    let (backend, window, _core, ui) = setup();
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        ui.open_modal::<Idle, _, ()>(PlatformSpec::new("modal"), |_| panic!("no app"))
    }));
    assert!(failed.is_err());
    assert!(backend.window_enabled(window));
}

#[test]
fn a_nested_modal_gives_back_only_its_own_owner() {
    let (backend, window, _core, ui) = setup();
    let _: Option<()> = ui.open_modal(PlatformSpec::new("outer"), |outer| {
        let first = outer.window();
        let _: Option<()> = outer.open_modal(PlatformSpec::new("inner"), |inner| {
            assert_eq!(backend.window_owner(inner.window()), Some(first));
            assert!(!backend.window_enabled(window));
            assert!(!backend.window_enabled(first));
            inner.close();
            Idle
        });
        assert!(backend.window_enabled(first));
        assert!(!backend.window_enabled(window), "the outer modal is open");
        Idle
    });
    assert!(backend.window_enabled(window));
}

#[test]
fn two_modals_of_one_owner_give_it_back_when_the_last_closes() {
    let (backend, window, _core, ui) = setup();
    let _: Option<()> = ui.open_modal(PlatformSpec::new("first"), |_| {
        let _: Option<()> = ui.open_modal(PlatformSpec::new("second"), |second| {
            second.close();
            Idle
        });
        assert!(!backend.window_enabled(window), "the first is still open");
        Idle
    });
    assert!(backend.window_enabled(window));
}
