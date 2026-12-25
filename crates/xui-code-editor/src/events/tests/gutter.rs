#![forbid(unsafe_code)]

//! What a gutter press records for the widget to do.

use xui_core::backend::Event;
use xui_core::message::{Modifiers, MouseButton};

use super::{handle, state, with_ui};
use crate::state::Effect;

fn press(x: i32, y: i32) -> Event {
    Event::MouseDown {
        x,
        y,
        button: MouseButton::Left,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn a_wanted_gutter_press_only_focuses() {
    with_ui(|ui, id| {
        let mut state = state("hello\nworld");
        state.gutter_clicks = true;
        let outcome = handle(&mut state, ui, id, &press(2, 2)).expect("handled");
        assert_eq!(outcome.gutter_line, Some(0));
        assert!(!outcome.changed);
        assert_eq!(state.effects, [Effect::Focus], "no capture");
        assert!(state.focused);
        assert!(!state.view.dragging && !state.captured);
    });
}
