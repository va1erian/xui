use super::*;

#[test]
fn keyboard_navigation_skips_hidden_rows() {
    let (runtime, tree, _) = harness_model(false);
    tree.select(Some(2));
    send(&runtime, &tree, &key(Key::UP));
    assert_eq!(tree.selected(), Some(1), "the hidden children are skipped");
    send(&runtime, &tree, &key(Key::DOWN));
    assert_eq!(tree.selected(), Some(2));

    tree.select(Some(1));
    send(&runtime, &tree, &key(Key::RIGHT));
    send(&runtime, &tree, &key(Key::DOWN));
    assert_eq!(tree.selected(), Some(11));
    send(&runtime, &tree, &key(Key::DOWN));
    assert_eq!(tree.selected(), Some(12));
    send(&runtime, &tree, &key(Key::DOWN));
    assert_eq!(tree.selected(), Some(2));
    send(&runtime, &tree, &key(Key::UP));
    assert_eq!(tree.selected(), Some(12));
}

#[test]
fn home_and_end_choose_visible_rows() {
    let (runtime, tree, _) = harness_model(false);
    tree.select(Some(2));
    send(&runtime, &tree, &key(Key::HOME));
    assert_eq!(tree.selected(), Some(1));
    send(&runtime, &tree, &key(Key::END));
    assert_eq!(tree.selected(), Some(2));
}

#[test]
fn keyboard_selection_raises_on_select_once_per_change() {
    let (runtime, tree, _) = harness_model(false);
    for k in [Key::DOWN, Key::UP, Key::HOME] {
        send(&runtime, &tree, &key(k));
    }
    assert_eq!(log(), vec![1], "the first row stays selected");
    for k in [Key::DOWN, Key::END, Key::DOWN, Key::UP, Key::HOME] {
        send(&runtime, &tree, &key(k));
    }
    assert_eq!(log(), vec![1, 2, 1], "staying put raises nothing");
}

#[test]
fn home_and_end_raise_on_select_when_they_move() {
    let (runtime, tree, _) = harness_model(false);
    for k in [Key::END, Key::END, Key::HOME, Key::HOME] {
        send(&runtime, &tree, &key(k));
    }
    assert_eq!(log(), vec![2, 1]);
}
