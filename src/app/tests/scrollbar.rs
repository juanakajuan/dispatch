use crate::app::scrollbar::{Bar, ScrollView};

/// Every bar from 2 to 40 lines in a track of 1 to 12 rows, at every top.
fn bars() -> impl Iterator<Item = Bar> {
    (1..=12usize).flat_map(|shown| {
        (shown + 1..=40).flat_map(move |lines| {
            (0..=lines - shown).filter_map(move |top| Bar::new(ScrollView::Overlay, lines, shown, top))
        })
    })
}

#[test]
fn a_view_whose_lines_all_fit_has_no_bar() {
    assert_eq!(Bar::new(ScrollView::List, 10, 10, 0), None);
    assert_eq!(Bar::new(ScrollView::List, 3, 10, 0), None);
    assert_eq!(Bar::new(ScrollView::List, 3, 0, 0), None);
}

#[test]
fn the_thumb_fills_part_of_the_track_from_the_top_at_the_first_line_to_the_end_at_the_last() {
    for bar in bars() {
        let thumb = bar.thumb();
        assert!(!thumb.is_empty() && thumb.end <= bar.shown, "{bar:?} {thumb:?}");
        if bar.top == 0 {
            assert_eq!(thumb.start, 0, "{bar:?}");
        }
        if bar.top == bar.lines - bar.shown {
            assert_eq!(thumb.end, bar.shown, "{bar:?}");
        }
    }
}

#[test]
fn a_thumb_moved_to_a_track_row_is_drawn_from_that_row() {
    for bar in bars() {
        let last = Bar { top: bar.lines - bar.shown, ..bar }.thumb().start;
        for start in 0..=last {
            let top = bar.top_for(start);
            assert_eq!(Bar { top, ..bar }.thumb().start, start, "{bar:?} to row {start}");
        }
        assert_eq!(bar.top_for(bar.shown + 5), bar.lines - bar.shown, "{bar:?}: past the end is the end");
    }
}
