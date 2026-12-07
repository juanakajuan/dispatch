//! What a Claude session used: `$4.10 in 2h13m` on its row, or `1.2M tok in
//! 2h13m` when a model it used has no price, and the total of all sessions
//! in the header.

use crate::app::State;
use crate::config::prices::Micros;
use crate::domain::SessionKey;
use crate::session::SessionState;
use crate::transcript::Usage;

/// `$4.10` when each model has a price, else `1.2M tok`.
fn amount(state: &State, usage: &Usage) -> String {
    state.config.prices.cost(usage).map_or_else(|| tokens(usage.total()), Micros::dollars)
}

/// `950 tok`, `845k tok`, `1.2M tok`, `3.4B tok`.
pub(super) fn tokens(n: u64) -> String {
    let tenths = |unit: u64| {
        let t = n / (unit / 10);
        format!("{}.{}", t / 10, t % 10)
    };
    match n {
        0..1_000 => format!("{n} tok"),
        1_000..1_000_000 => format!("{}k tok", n / 1_000),
        1_000_000..1_000_000_000 => format!("{}M tok", tenths(1_000_000)),
        _ => format!("{}B tok", tenths(1_000_000_000)),
    }
}

/// `45s`, `13m`, `2h13m`, `3d4h`.
pub(super) fn elapsed(from: jiff::Timestamp, to: jiff::Timestamp) -> String {
    let secs = u64::try_from(to.as_second().saturating_sub(from.as_second())).unwrap_or(0);
    match secs {
        0..60 => format!("{secs}s"),
        60..3_600 => format!("{}m", secs / 60),
        3_600..86_400 => format!("{}h{}m", secs / 3_600, secs % 3_600 / 60),
        _ => format!("{}d{}h", secs / 86_400, secs % 86_400 / 3_600),
    }
}

/// The session row's meter. A live session counts to `now`; an exited one
/// stops at its last activity. `None` before Claude used a token.
pub(super) fn meter(state: &State, key: SessionKey, now: jiff::Timestamp) -> Option<String> {
    let t = state.transcripts.get(&key)?;
    if t.usage.total() == 0 {
        return None;
    }
    let amount = amount(state, &t.usage);
    let Some(started) = t.started_at else { return Some(amount) };
    let exited = state.sessions.get(&key).is_some_and(|s| s.state == SessionState::Exited);
    let end = if exited { t.active_at } else { now };
    Some(format!("{amount} in {}", elapsed(started, end)))
}

/// The sum over every session that has a worktree. `None` when none used a
/// token.
pub(super) fn total(state: &State) -> Option<String> {
    let mut usage = Usage::default();
    for t in state.sessions.keys().filter_map(|k| state.transcripts.get(k)) {
        usage.add(&t.usage);
    }
    (usage.total() > 0).then(|| amount(state, &usage))
}
