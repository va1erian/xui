//! Animations and timers of an app embedded in another's window, on a
//! scripted clock.

use std::time::Duration;

use super::*;
use crate::app::Embedded;
use crate::motion::{Animated, Easing, Motion};
use crate::widget::Control;

const LINEAR: Motion = Motion::new(Duration::from_millis(100), Easing::Linear);

/// A guest with one control, and the host it is in.
struct Rig {
    backend: Rc<HeadlessBackend>,
    host: Rc<Runtime<TestApp>>,
    guest: Embedded<u32, u32>,
    /// The guest's own `Ui`.
    ui: Ui<u32>,
    control: Control<u32>,
    /// What the guest was sent.
    log: Rc<RefCell<Vec<u32>>>,
}

impl Rig {
    fn new(paced: bool) -> Rig {
        let (backend, _, core, ui) = setup();
        backend.set_now(Duration::ZERO);
        backend.set_frame_pacing(paced);
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut inside = None;
        let guest = ui
            .embed(|ui: &mut Ui<u32>| {
                inside = Some(ui.clone());
                test_app(&log)
            })
            .unwrap();
        let ui = inside.unwrap();
        let spec = NodeSpec::new(NodeKind::Custom, Rect::default());
        Rig {
            backend,
            host: Runtime::primary(core, test_app(&Rc::default())),
            guest,
            control: Control::new(&ui, &spec).unwrap(),
            ui,
            log,
        }
    }

    fn start(&self) -> Rc<Animated> {
        let value = Rc::new(Animated::new(0.0));
        self.ui.animate(self.control.id(), &value, 10.0, LINEAR);
        value
    }

    /// Moves the clock by half the animation and delivers `event` to the host.
    fn tick(&self, event: &Event) {
        self.backend.advance(Duration::from_millis(50));
        self.host.deliver(WidgetId::NONE, event);
    }
}

#[test]
fn a_guest_animates_with_the_frames_of_the_window() {
    let rig = Rig::new(true);
    let value = rig.start();
    rig.tick(&Event::Frame);
    assert_eq!(value.value(rig.ui.frame_time()), 5.0);
    rig.tick(&Event::Frame);
    assert_eq!(value.value(rig.ui.frame_time()), 10.0);
}

#[test]
fn without_frame_pacing_the_guests_own_timer_ticks_and_stops() {
    let rig = Rig::new(false);
    let value = rig.start();
    let id = rig.backend.live_timers()[0];
    rig.tick(&Event::Timer { id });
    assert_eq!(value.value(rig.ui.frame_time()), 5.0);
    rig.tick(&Event::Timer { id });
    assert_eq!(value.value(rig.ui.frame_time()), 10.0);
    assert!(rig.backend.live_timers().is_empty());
}

#[test]
fn a_guest_dropped_while_animating_leaves_no_timer_in_the_window() {
    let rig = Rig::new(false);
    rig.start();
    assert_eq!(rig.backend.live_timers().len(), 1);
    let Rig { backend, guest, .. } = rig;
    drop(guest);
    assert!(backend.live_timers().is_empty());
}

#[test]
fn a_timer_of_a_guests_control_ticks_it() {
    let rig = Rig::new(true);
    let id = rig.control.set_timer(20, || Some(7)).unwrap();
    rig.tick(&Event::Timer { id });
    rig.host.deliver(WidgetId::NONE, &Event::Wake);
    assert_eq!(*rig.log.borrow(), [7]);
    rig.guest.send(8);
    rig.host.deliver(WidgetId::NONE, &Event::Wake);
    assert_eq!(*rig.log.borrow(), [7, 8]);
}
