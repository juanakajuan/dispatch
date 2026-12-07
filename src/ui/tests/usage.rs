use super::*;
use crate::transcript::{Tokens, Transcript, Usage};
use crate::ui::usage::{elapsed, tokens};

fn used(model: &str, tokens: Tokens) -> Usage {
    let mut usage = Usage::default();
    usage.by_model.insert(model.to_string(), tokens);
    usage
}

const OPUS: Tokens = Tokens { input: 1_000, output: 50_000, cache_read: 1_100_000, cache_write: 80_000 };

fn with_usage(state: &mut State, usage: Usage, started_ago: jiff::SignedDuration) {
    let now = jiff::Timestamp::now();
    let t = Transcript { said: None, active_at: now, usage, started_at: Some(now - started_ago) };
    state.transcripts.insert(issue_key(3), t);
}

fn row_and_header(state: &mut State) -> (String, String) {
    send(state, KeyCode::Char('3'));
    let screen = text(&render(state, 140, 20));
    let row = screen.lines().find(|l| l.contains("#3 Retry")).unwrap_or_else(|| panic!("no row in\n{screen}"));
    let header = screen.lines().find(|l| l.contains("needs you")).unwrap_or_else(|| panic!("no header in\n{screen}"));
    (row.to_string(), header.to_string())
}

#[test]
fn a_claude_session_row_shows_its_tokens_and_how_long_it_has_run() {
    let mut state = full_state();
    with_usage(&mut state, used("claude-opus-5-5", OPUS), jiff::SignedDuration::from_secs(2 * 3600 + 13 * 60 + 5));
    let (row, header) = row_and_header(&mut state);
    assert!(row.contains("1.2M tok in 2h13m"), "{row:?}");
    assert!(header.contains("1.2M tok used"), "{header:?}");
}

#[test]
fn with_a_price_for_each_model_the_row_and_header_show_dollars() {
    let mut state = full_state();
    let price =
        r#"{"prices": {"claude-opus-5-5": {"input": 5, "output": 25, "cache_read": 0.5, "cache_write": 6.25}}}"#;
    state.config = crate::config::parse(price, std::path::Path::new("c.json")).unwrap();
    with_usage(&mut state, used("claude-opus-5-5", OPUS), jiff::SignedDuration::from_mins(5));
    let (row, header) = row_and_header(&mut state);
    assert!(row.contains("$2.31 in 5m"), "0.005 + 1.25 + 0.55 + 0.5 = $2.305: {row:?}");
    assert!(header.contains("$2.31 used"), "{header:?}");

    let mut usage = used("claude-opus-5-5", OPUS);
    usage.by_model.insert("claude-haiku-5-5".to_string(), Tokens { input: 10, ..Tokens::default() });
    with_usage(&mut state, usage, jiff::SignedDuration::from_mins(5));
    let (row, _) = row_and_header(&mut state);
    assert!(row.contains("1.2M tok in 5m"), "a model with no price shows tokens: {row:?}");
}

#[test]
fn an_exited_session_stops_its_clock_at_its_last_activity() {
    let mut state = full_state();
    state.sessions.get_mut(&issue_key(3)).unwrap().state = SessionState::Exited;
    let start = jiff::Timestamp::from_second(1_700_000_000).unwrap();
    let t = Transcript {
        said: None,
        active_at: start + jiff::SignedDuration::from_mins(40),
        usage: used("m", Tokens { output: 950, ..Tokens::default() }),
        started_at: Some(start),
    };
    state.transcripts.insert(issue_key(3), t);
    let (row, _) = row_and_header(&mut state);
    assert!(row.contains("950 tok in 40m"), "{row:?}");
}

#[test]
fn a_session_with_no_tokens_shows_no_meter() {
    let mut state = full_state();
    with_usage(&mut state, Usage::default(), jiff::SignedDuration::from_mins(5));
    let (row, header) = row_and_header(&mut state);
    assert!(!row.contains("tok"), "{row:?}");
    assert!(!header.contains("used"), "{header:?}");
}

#[test]
fn token_counts_and_spans_are_short() {
    assert_eq!(tokens(950), "950 tok");
    assert_eq!(tokens(845_312), "845k tok");
    assert_eq!(tokens(1_234_567), "1.2M tok");
    assert_eq!(tokens(3_456_789_012), "3.4B tok");
    let at = jiff::Timestamp::from_second(1_700_000_000).unwrap();
    let after = |secs: i64| elapsed(at, at + jiff::SignedDuration::from_secs(secs));
    assert_eq!(after(45), "45s");
    assert_eq!(after(13 * 60), "13m");
    assert_eq!(after(2 * 3600 + 13 * 60), "2h13m");
    assert_eq!(after(3 * 86_400 + 4 * 3600), "3d4h");
}
