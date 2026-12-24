#![forbid(unsafe_code)]

//! Unit tests of the matching rules and the popup state machine.

use super::*;

fn items(labels: &[&str]) -> Vec<CompletionItem> {
    labels
        .iter()
        .map(|label| CompletionItem::new(*label, CompletionKind::Other))
        .collect()
}

fn popup(labels: &[&str], prefix: &str) -> Popup {
    Popup::open(
        Completion {
            start: 0,
            items: items(labels),
        },
        prefix,
    )
    .expect("something matches")
}

fn shown(popup: &Popup) -> Vec<&str> {
    (0..popup.len())
        .map(|row| popup.item(row).expect("row").label.as_str())
        .collect()
}

#[test]
fn prefix_matches_come_before_subsequence_matches() {
    let list = items(&["my_print", "print", "println", "Printer"]);
    let order: Vec<&str> = rank(&list, "pri")
        .into_iter()
        .map(|index| list[index].label.as_str())
        .collect();
    assert_eq!(order, ["print", "println", "Printer", "my_print"]);
}

#[test]
fn matching_ignores_case_and_keeps_the_hosts_order_within_a_group() {
    let list = items(&["Beta", "bar", "BAZ"]);
    assert_eq!(rank(&list, "ba"), [1, 2, 0], "Beta only has b..a in order");
    assert_eq!(rank(&list, "BA"), [1, 2, 0]);
    assert_eq!(rank(&list, "b"), [0, 1, 2]);
}

#[test]
fn a_subsequence_matches_when_no_prefix_does() {
    let list = items(&["to_string", "tail", "push_str"]);
    assert_eq!(rank(&list, "tstr"), [0], "t..s..t..r in order");
    assert_eq!(rank(&list, "zz"), Vec::<usize>::new());
}

#[test]
fn an_empty_prefix_matches_everything() {
    let list = items(&["b", "a"]);
    assert_eq!(rank(&list, ""), [0, 1]);
}

#[test]
fn an_item_that_equals_the_prefix_is_left_out() {
    let list = items(&["print", "println"]);
    assert_eq!(rank(&list, "print"), [1], "print would change nothing");
    let only = items(&["print"]);
    assert!(rank(&only, "print").is_empty());
}

#[test]
fn filtering_compares_chars_not_bytes() {
    let list = items(&["éclair", "Écu", "eel", "ça"]);
    assert_eq!(rank(&list, "é"), [0, 1], "É folds to é");
    assert_eq!(rank(&list, "ça"), Vec::<usize>::new(), "an exact insert");
    assert_eq!(rank(&list, "ç"), [3]);
}

#[test]
fn open_needs_at_least_one_match() {
    let completion = Completion {
        start: 3,
        items: items(&["alpha"]),
    };
    assert!(Popup::open(completion.clone(), "zz").is_none());
    let popup = Popup::open(completion, "al").expect("alpha matches");
    assert_eq!(popup.start(), 3);
    assert_eq!(popup.current().map(|i| i.label.as_str()), Some("alpha"));
}

#[test]
fn refilter_narrows_and_resets_the_selection() {
    let mut popup = popup(&["apple", "apricot", "avocado"], "a");
    popup.move_by(2, false);
    assert_eq!(popup.selected(), 2);
    assert!(popup.refilter("ap"));
    assert_eq!(shown(&popup), ["apple", "apricot"]);
    assert_eq!(popup.selected(), 0);
    assert!(!popup.refilter("apx"), "nothing left");
    assert_eq!(popup.len(), 0);
    assert!(popup.current().is_none());
    // A wider prefix finds the earlier candidates again.
    assert!(popup.refilter("a"));
    assert_eq!(popup.len(), 3);
}

#[test]
fn refiltering_by_the_same_prefix_keeps_the_selection() {
    let mut popup = popup(&["apple", "apricot", "avocado"], "a");
    popup.move_by(2, false);
    assert!(popup.refilter("a"));
    assert_eq!(popup.selected(), 2);
}

#[test]
fn up_and_down_wrap_when_asked_and_clamp_otherwise() {
    let mut popup = popup(&["a1", "a2", "a3"], "a");
    popup.move_by(-1, true);
    assert_eq!(popup.selected(), 2, "up from the first wraps to the last");
    popup.move_by(1, true);
    assert_eq!(popup.selected(), 0, "down from the last wraps to the first");
    popup.move_by(-5, false);
    assert_eq!(popup.selected(), 0);
    popup.move_by(99, false);
    assert_eq!(popup.selected(), 2);
}

#[test]
fn moving_on_an_empty_list_does_nothing() {
    let mut popup = popup(&["a1"], "a");
    popup.refilter("zz");
    popup.move_by(1, true);
    popup.move_by(-1, false);
    assert_eq!(popup.selected(), 0);
}

fn many(count: usize) -> Popup {
    let labels: Vec<String> = (0..count).map(|n| format!("item{n:02}")).collect();
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    popup(&refs, "item")
}

#[test]
fn the_list_shows_at_most_eight_rows() {
    let popup = many(20);
    assert_eq!(popup.len(), 20);
    assert_eq!(popup.visible_rows(), MAX_ROWS);
    assert_eq!(popup.first(), 0);
    assert_eq!(many(3).visible_rows(), 3);
}

#[test]
fn the_selection_scrolls_into_view() {
    let mut popup = many(20);
    popup.move_by(9, false);
    assert_eq!(popup.selected(), 9);
    assert_eq!(popup.first(), 2, "scrolled just enough to show row 9");
    popup.move_by(-8, false);
    assert_eq!(popup.selected(), 1);
    assert_eq!(popup.first(), 1);
    popup.move_by(-1, true);
    popup.move_by(-1, true);
    assert_eq!(popup.selected(), 19, "wrapped to the last row");
    assert_eq!(popup.first(), 12);
}

#[test]
fn the_wheel_scrolls_without_moving_the_selection_and_clamps() {
    let mut popup = many(20);
    popup.scroll_by(3);
    assert_eq!((popup.first(), popup.selected()), (3, 0));
    popup.scroll_by(99);
    assert_eq!(popup.first(), 12, "20 rows, 8 visible");
    popup.scroll_by(-99);
    assert_eq!(popup.first(), 0);
    let mut short = many(5);
    short.scroll_by(2);
    assert_eq!(short.first(), 0, "nothing to scroll");
}

#[test]
fn selecting_a_row_scrolls_it_into_view_and_ignores_missing_rows() {
    let mut popup = many(20);
    popup.select(15);
    assert_eq!(popup.selected(), 15);
    assert_eq!(popup.first(), 8);
    popup.select(99);
    assert_eq!(popup.selected(), 15);
}

#[test]
fn items_build_with_an_insert_and_a_detail() {
    let item = CompletionItem::new("print", CompletionKind::Function)
        .with_insert("print(")
        .with_detail("fn(any)");
    assert_eq!(item.label, "print");
    assert_eq!(item.insert, "print(");
    assert_eq!(item.detail.as_deref(), Some("fn(any)"));
    let plain = CompletionItem::new("x", CompletionKind::Variable);
    assert_eq!(plain.insert, "x");
    assert_eq!(plain.detail, None);
}

#[test]
fn every_kind_has_a_distinct_marker_letter() {
    let kinds = [
        CompletionKind::Keyword,
        CompletionKind::Function,
        CompletionKind::Variable,
        CompletionKind::Property,
        CompletionKind::Method,
        CompletionKind::Module,
        CompletionKind::Snippet,
        CompletionKind::Other,
    ];
    let mut letters: Vec<char> = kinds.iter().map(|kind| kind.letter()).collect();
    letters.sort_unstable();
    letters.dedup();
    assert_eq!(letters.len(), kinds.len());
}

#[test]
fn closures_and_shared_completers_are_completers() {
    let by_closure = |_: &str, caret: usize| {
        Some(Completion {
            start: caret,
            items: items(&["x"]),
        })
    };
    assert_eq!(by_closure.complete("", 0).expect("some").start, 0);
    let shared: Rc<dyn Completer> = Rc::new(by_closure);
    assert_eq!(shared.complete("ab", 2).expect("some").start, 2);
    let boxed: Rc<Rc<dyn Completer>> = Rc::new(shared);
    assert!(boxed.complete("", 0).is_some());
}
