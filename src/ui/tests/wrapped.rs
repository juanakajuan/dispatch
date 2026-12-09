use crate::ui::wrapped::{Row, layout, soft_wrap};

fn rows_of(line: &str, width: usize) -> Vec<String> {
    soft_wrap(line, width).into_iter().map(|r| line.chars().skip(r.start).take(r.len()).collect()).collect()
}

#[test]
fn a_long_line_breaks_after_the_last_space_that_fits_and_keeps_every_char() {
    assert_eq!(rows_of("the quick brown fox", 10), ["the quick ", "brown fox"]);
    assert_eq!(rows_of("abcdefghij", 4), ["abcd", "efgh", "ij"], "a word wider than a row is split");
    assert_eq!(rows_of("", 4), [""], "an empty line is still one row");
    assert_eq!(rows_of("a  b", 2), ["a ", " b"], "spaces are kept as typed");
    assert_eq!(rows_of("日本語", 4), ["日本", "語"], "wide chars count as two cells");
}

#[test]
fn the_cursor_lands_on_the_row_and_cell_that_hold_it() {
    let lines = vec!["the quick brown fox".to_string(), "x".to_string()];
    let (rows, at) = layout(&lines, (0, 12), 10);
    assert_eq!(rows, [Row { line: 0, chars: 0..10 }, Row { line: 0, chars: 10..19 }, Row { line: 1, chars: 0..1 }]);
    assert_eq!(at, (1, 2), "char 12 is the third cell of the second row");
    assert_eq!(layout(&lines, (1, 1), 10).1, (2, 1));
}

#[test]
fn a_cursor_after_a_full_row_starts_a_new_row_inside_the_field() {
    let lines = vec!["abcd".to_string()];
    let (rows, at) = layout(&lines, (0, 4), 4);
    assert_eq!(rows, [Row { line: 0, chars: 0..4 }, Row { line: 0, chars: 4..4 }]);
    assert_eq!(at, (1, 0));
}
