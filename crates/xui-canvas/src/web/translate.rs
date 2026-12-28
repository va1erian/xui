#![forbid(unsafe_code)]

//! What a browser says of keys and of the wheel in the portable words, without
//! touching the page, so that it is tested on any computer.
//!
//! The keys of a browser as the portable ones, by `KeyboardEvent.key`: the names are
//! those of the UI Events KeyboardEvent key Values specification. Which keys have a
//! portable code is the same as in the windowed backend.

use xui_core::message::Key;

/// The portable code of the key `name`, if it has one.
pub(super) fn virtual_key(name: &str) -> Option<Key> {
    Some(match name {
        "Enter" => Key::RETURN,
        " " => Key::SPACE,
        "Escape" => Key::ESCAPE,
        "Tab" => Key::TAB,
        "Backspace" => Key::BACK,
        "Delete" => Key::DELETE,
        "Insert" => Key::INSERT,
        "Control" => Key::CONTROL,
        "Home" => Key::HOME,
        "End" => Key::END,
        "PageUp" => Key::PAGE_UP,
        "PageDown" => Key::PAGE_DOWN,
        "ArrowLeft" => Key::LEFT,
        "ArrowRight" => Key::RIGHT,
        "ArrowUp" => Key::UP,
        "ArrowDown" => Key::DOWN,
        "F1" => Key::F1,
        "F2" => Key::F2,
        "F3" => Key::F3,
        "F4" => Key::F4,
        "F5" => Key::F5,
        "F6" => Key::F6,
        "F7" => Key::F7,
        "F8" => Key::F8,
        "F9" => Key::F9,
        "F10" => Key::F10,
        "F11" => Key::F11,
        "F12" => Key::F12,
        _ => return character_key(name),
    })
}

/// The code of a letter or a digit.
fn character_key(name: &str) -> Option<Key> {
    let mut characters = name.chars();
    let (Some(character), None) = (characters.next(), characters.next()) else {
        return None;
    };
    character
        .is_ascii_alphanumeric()
        .then(|| Key::from_code(character.to_ascii_uppercase() as u16))
}

/// Whether the key `name` types a character rather than naming what it does.
pub(super) fn types(name: &str) -> bool {
    name.chars().count() == 1
}

/// Splits what the wheel has turned into the whole units to tell of now and the
/// rest, which is kept for the next time: a touch pad turns a little at a time.
pub(super) fn whole_turns(turned: f64) -> (i16, f64) {
    // `as` keeps it inside the range of the event.
    (turned.trunc() as i16, turned.fract())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_the_codes_of_the_windowed_backend() {
        for (name, key) in [
            ("Enter", Key::RETURN),
            (" ", Key::SPACE),
            ("ArrowLeft", Key::LEFT),
            ("F12", Key::F12),
            ("Control", Key::CONTROL),
            ("a", Key::A),
            ("A", Key::A),
            ("7", Key::DIGIT7),
        ] {
            assert_eq!(virtual_key(name), Some(key), "{name}");
        }
        for name in ["-", "\u{e9}", "Dead", "Unidentified", "F13", "", "ab"] {
            assert_eq!(virtual_key(name), None, "{name}");
        }
    }

    #[test]
    fn only_characters_type() {
        for name in ["a", "{", "\u{e9}", " "] {
            assert!(types(name), "{name}");
        }
        for name in ["Enter", "Dead", "F1", ""] {
            assert!(!types(name), "{name}");
        }
    }

    #[test]
    fn small_turns_of_the_wheel_add_up() {
        let (mut kept, mut told) = (0.0, 0);
        for _ in 0..100 {
            let (whole, rest) = whole_turns(kept + 1.25);
            (kept, told) = (rest, told + i32::from(whole));
        }
        assert_eq!(told, 125);
        assert_eq!(whole_turns(-120.5), (-120, -0.5));
        // What no wheel turns is told as the most there is.
        assert_eq!(whole_turns(1e12).0, i16::MAX);
        assert_eq!(whole_turns(f64::NAN).0, 0);
    }
}
