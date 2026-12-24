//! Following the system's theme.

use super::*;
use crate::backend::headless::WindowCall;

struct Idle;

impl App for Idle {
    type Msg = ();

    fn update(&mut self, _msg: (), _ui: &mut Ui<()>) {}
}

/// A primary window whose runtime hears the backend.
fn attached() -> (Rc<HeadlessBackend>, WindowId, Rc<Runtime<TestApp>>, Ui<u32>) {
    let (backend, window, core, ui) = setup();
    let runtime = Runtime::primary(core, test_app(&Rc::default()));
    runtime.attach(backend.as_ref());
    (backend, window, runtime, ui)
}

fn themed(backend: &HeadlessBackend) -> usize {
    let calls = backend.window_calls();
    calls
        .iter()
        .filter(|call| matches!(call, WindowCall::Themed(_)))
        .count()
}

#[test]
fn a_window_follows_the_system_until_the_app_sets_a_theme() {
    let (backend, window, _runtime, ui) = attached();
    let widgets = ui.theme_handle();
    backend.change_system_theme(window, Theme::nightfall());
    assert_eq!(widgets.get(), Theme::nightfall());
    assert_eq!(backend.window_theme(window), Some(Theme::nightfall()));

    ui.set_theme(Theme::midnight());
    backend.change_system_theme(window, Theme::daylight());
    assert_eq!(widgets.get(), Theme::midnight());
    assert_eq!(backend.window_theme(window), Some(Theme::midnight()));
}

#[test]
fn the_same_theme_again_repaints_nothing() {
    let (backend, window, _runtime, _ui) = attached();
    backend.change_system_theme(window, Theme::nightfall());
    let before = themed(&backend);
    backend.change_system_theme(window, Theme::nightfall());
    assert_eq!(themed(&backend), before);
}

#[test]
fn a_secondary_window_takes_after_its_opener() {
    let (backend, _window, _runtime, ui) = attached();
    let free = ui.open_window(PlatformSpec::new("free"), |_| Idle).unwrap();
    backend.change_system_theme(free.window(), Theme::nightfall());
    assert_eq!(
        backend.window_theme(free.window()),
        Some(Theme::nightfall())
    );

    ui.set_theme(Theme::midnight());
    let kept = ui.open_window(PlatformSpec::new("kept"), |_| Idle).unwrap();
    backend.change_system_theme(kept.window(), Theme::daylight());
    assert_eq!(backend.window_theme(kept.window()), Some(Theme::midnight()));
}

#[test]
fn a_guest_that_chose_its_theme_keeps_it_when_the_system_changes() {
    let (backend, window, _runtime, ui) = attached();
    let (free, chose) = (Rc::new(RefCell::new(None)), Rc::new(RefCell::new(None)));
    let slot = Rc::clone(&free);
    let _free = ui
        .embed(move |guest| {
            *slot.borrow_mut() = Some(guest.theme_handle());
            Idle
        })
        .unwrap();
    let slot = Rc::clone(&chose);
    let _chose = ui
        .embed(move |guest| {
            guest.set_theme(Theme::midnight());
            *slot.borrow_mut() = Some(guest.theme_handle());
            Idle
        })
        .unwrap();
    backend.change_system_theme(window, Theme::nightfall());
    assert_eq!(free.borrow().as_ref().unwrap().get(), Theme::nightfall());
    assert_eq!(chose.borrow().as_ref().unwrap().get(), Theme::midnight());
}

#[test]
fn a_window_a_guest_opens_takes_after_the_host() {
    for embed_first in [true, false] {
        let (backend, _window, _runtime, ui) = attached();
        let opened = Rc::new(RefCell::new(None));
        let embed = || {
            let slot = Rc::clone(&opened);
            ui.embed(move |guest| {
                *slot.borrow_mut() = Some(guest.clone());
                Idle
            })
            .unwrap()
        };
        let early = embed_first.then(embed);
        ui.set_theme(Theme::midnight());
        let _guest = early.unwrap_or_else(embed);
        let guest = opened.borrow().clone().unwrap();
        let child = guest
            .open_window(PlatformSpec::new("child"), |_| Idle)
            .unwrap();
        backend.change_system_theme(child.window(), Theme::daylight());
        assert_eq!(
            backend.window_theme(child.window()),
            Some(Theme::midnight()),
            "embedded first: {embed_first}"
        );
        // The next round's backend hands out the same window ids.
        child.close();
    }
}
