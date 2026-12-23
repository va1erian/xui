#![forbid(unsafe_code)]

use super::support::two_panels;
use crate::geometry::Rect;
use crate::message::Key;

#[test]
fn enter_floats_and_docks_the_panel() {
    let f = two_panels();
    f.key(f.caption("a"), Key::RETURN);
    assert!(f.panel_state("a").floating);
    f.key(f.caption("a"), Key::RETURN);
    assert!(!f.panel_state("a").floating);
    assert_eq!(f.messages(), 2);
}

#[test]
fn the_arrow_keys_move_a_floating_panel() {
    let f = two_panels();
    f.key(f.caption("a"), Key::RETURN);
    for key in [Key::RIGHT, Key::RIGHT, Key::DOWN, Key::LEFT, Key::UP] {
        f.key(f.caption("a"), key);
    }
    assert_eq!(f.bounds(f.frame("a")), Rect::new(56, 48, 256, 288));
    assert_eq!(f.messages(), 6);
}

#[test]
fn the_arrow_keys_leave_a_docked_panel_where_it_is() {
    let f = two_panels();
    let before = f.area.state();
    f.key(f.caption("a"), Key::RIGHT);
    assert_eq!(f.area.state(), before);
    assert_eq!(f.messages(), 0);
}

#[test]
fn the_focus_home_gets_the_keyboard_back_when_the_button_is_up() {
    let f = two_panels();
    let (caption, home) = (f.caption("a"), f.area.shared.center.id());
    let edge = f.area.shared.edges[0];
    f.ui.focus(caption);
    f.drag(caption, (50, 10), (50, 10));
    assert_eq!(f.backend.focused(), Some(caption), "no home yet");

    f.area.set_focus_home(home);
    for node in [caption, edge] {
        f.ui.focus(node);
        f.press(node, (50, 10));
        assert_eq!(f.backend.focused(), Some(node), "while it is held");
        f.release(node, (50, 10));
        assert_eq!(f.backend.focused(), Some(home));
    }

    f.ui.set_visible(home, false);
    f.ui.focus(caption);
    f.drag(caption, (50, 10), (50, 10));
    assert_eq!(f.backend.focused(), Some(caption), "a hidden home");
}
