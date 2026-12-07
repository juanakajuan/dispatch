use super::keys::{Key, key_of};
use super::mouse::HitTarget;
use super::msg::Cmd;
use super::sessions::{begin_start, goto_session};
use super::toast;
use super::{Focus, State};
use crate::domain::{BranchName, Issue, Mode, ModelName, PullRequest, SessionKey};
use crate::session::request::{StartFrom, StartRequest};
use crate::session::request::{prompt_for_pr, start_defaults};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

pub struct StartDialog {
    pub key: SessionKey,
    /// Where the branch starts. Only a new issue branch is editable: a PR
    /// session works on the PR's own branch.
    pub from: StartFrom,
    pub title: String,
    pub branch: tui_textarea::TextArea<'static>,
    pub mode: Mode,
    /// What the Model row offers after `default`: the configured harness's
    /// list. A fixed list, so a typo can not fail the start.
    pub models: Vec<ModelName>,
    /// `None` is `default`: the harness's own model, with no flag.
    pub model: Option<ModelName>,
    pub prompt: tui_textarea::TextArea<'static>,
    pub field: DialogField,
    /// Inline validation error (bad branch name). The dialog stays open.
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogField {
    Branch,
    Mode,
    Model,
    Prompt,
}

pub(super) const FIELDS: [DialogField; 4] =
    [DialogField::Branch, DialogField::Mode, DialogField::Model, DialogField::Prompt];

impl StartDialog {
    pub fn branch_editable(&self) -> bool {
        self.from == StartFrom::Base
    }

    /// The Model row, in order: `None` (`default`), then each model.
    pub fn model_choices(&self) -> impl Iterator<Item = Option<&ModelName>> {
        std::iter::once(None).chain(self.models.iter().map(Some))
    }

    /// Moves the model `by` places along the row, wrapping at each end.
    fn step_model(&mut self, by: usize) {
        let count = self.models.len() + 1;
        let at = self.model_choices().position(|m| m == self.model.as_ref()).unwrap_or(0);
        self.pick_model((at + by) % count);
    }

    /// Picks the choice at `index` of `model_choices`. Out of range picks `default`.
    fn pick_model(&mut self, index: usize) {
        self.model = index.checked_sub(1).and_then(|i| self.models.get(i)).cloned();
    }
}

fn dialog(
    key: SessionKey,
    from: StartFrom,
    title: &str,
    branch: &BranchName,
    mode: Mode,
    models: Vec<ModelName>,
    prompt: &str,
) -> StartDialog {
    let mut field = tui_textarea::TextArea::new(vec![branch.as_str().to_string()]);
    field.move_cursor(tui_textarea::CursorMove::End);
    StartDialog {
        key,
        from,
        title: title.to_string(),
        branch: field,
        mode,
        models,
        model: None,
        prompt: tui_textarea::TextArea::new(prompt.split('\n').map(str::to_string).collect()),
        field: DialogField::Branch,
        error: None,
    }
}

/// The dialog for an issue. `models` is the Model row after `default`.
pub(super) fn open_dialog(issue: &Issue, models: Vec<ModelName>) -> StartDialog {
    let d = start_defaults(issue);
    dialog(issue.number.into(), StartFrom::Base, &issue.title, &d.branch, d.mode, models, &d.prompt)
}

/// The dialog for a PR: `branch` and `from` come from the PR's head.
pub(super) fn open_pr_dialog(
    pr: &PullRequest,
    branch: &BranchName,
    from: StartFrom,
    models: Vec<ModelName>,
) -> StartDialog {
    dialog(pr.number.into(), from, &pr.title, branch, Mode::Implement, models, &prompt_for_pr(pr))
}

pub(super) fn dialog_key(state: &mut State, ev: &KeyEvent) -> Vec<Cmd> {
    let Focus::Dialog(dialog) = &mut state.focus else { return Vec::new() };
    let key = key_of(ev);
    let on_text =
        dialog.field == DialogField::Prompt || (dialog.field == DialogField::Branch && dialog.branch_editable());
    match key {
        Some(Key::Code(KeyCode::Esc)) => state.focus = Focus::List,
        Some(Key::Ctrl('s')) => return confirm_dialog(state),
        Some(Key::Code(KeyCode::Enter)) if dialog.field != DialogField::Prompt => return confirm_dialog(state),
        Some(Key::Code(KeyCode::Enter)) if ev.modifiers.contains(KeyModifiers::CONTROL) => {
            return confirm_dialog(state);
        }
        Some(Key::Code(KeyCode::Tab)) => dialog.field = step_field(dialog.field, 1),
        Some(Key::Code(KeyCode::BackTab)) => dialog.field = step_field(dialog.field, FIELDS.len() - 1),
        Some(Key::Code(KeyCode::Down)) if dialog.field != DialogField::Prompt => {
            dialog.field = step_field(dialog.field, 1);
        }
        Some(Key::Code(KeyCode::Up)) if dialog.field != DialogField::Prompt => {
            dialog.field = step_field(dialog.field, FIELDS.len() - 1);
        }
        Some(Key::Code(KeyCode::Left | KeyCode::Right) | Key::Char(' ')) if dialog.field == DialogField::Mode => {
            dialog.mode = match dialog.mode {
                Mode::PlanFirst => Mode::Implement,
                Mode::Implement => Mode::PlanFirst,
            };
        }
        Some(Key::Code(KeyCode::Right) | Key::Char(' ')) if dialog.field == DialogField::Model => dialog.step_model(1),
        Some(Key::Code(KeyCode::Left)) if dialog.field == DialogField::Model => {
            dialog.step_model(dialog.models.len());
        }
        _ if on_text => {
            let target = if dialog.field == DialogField::Branch { &mut dialog.branch } else { &mut dialog.prompt };
            target.input(*ev);
            dialog.error = None;
        }
        _ => {}
    }
    Vec::new()
}

pub(super) fn step_field(field: DialogField, by: usize) -> DialogField {
    let at = FIELDS.iter().position(|f| *f == field).unwrap_or(0);
    FIELDS[(at + by) % FIELDS.len()]
}

pub(super) fn confirm_dialog(state: &mut State) -> Vec<Cmd> {
    let Focus::Dialog(dialog) = &mut state.focus else { return Vec::new() };
    let branch = match BranchName::parse(&dialog.branch.lines().join("")) {
        Ok(b) => b,
        Err(e) => {
            dialog.error = Some(e.to_string());
            dialog.field = DialogField::Branch;
            return Vec::new();
        }
    };
    let prompt = dialog.prompt.lines().join("\n").trim().to_string();
    if prompt.is_empty() {
        dialog.error = Some("The prompt is empty.".to_string());
        dialog.field = DialogField::Prompt;
        return Vec::new();
    }
    let req = StartRequest {
        key: dialog.key,
        branch,
        mode: dialog.mode,
        model: dialog.model.clone(),
        prompt,
        from: dialog.from.clone(),
    };
    let n = req.key;
    let busy = if state.sessions.contains_key(&n) {
        Some(format!("{n} already has a session."))
    } else if state.starting.contains(&n) {
        Some(format!("{n} is already starting."))
    } else {
        None
    };
    if let Some(why) = busy {
        state.focus = Focus::List;
        goto_session(state, n);
        toast::info(state, why);
        return Vec::new();
    }
    let cmd = begin_start(state, req);
    state.focus = Focus::List;
    goto_session(state, n);
    toast::info(state, format!("Starting {n}…"));
    vec![cmd]
}

/// A click inside the start dialog. `at` is the click's offset in the target's rect.
pub(super) fn click_dialog(dialog: &mut StartDialog, target: HitTarget, at: (u16, u16)) {
    match target {
        HitTarget::Field(field) => dialog.field = field,
        HitTarget::Mode(mode) => {
            dialog.mode = mode;
            dialog.field = DialogField::Mode;
        }
        HitTarget::Model(index) => {
            dialog.pick_model(index);
            dialog.field = DialogField::Model;
        }
        HitTarget::Text { field, top, left } => {
            dialog.field = field;
            let input = if field == DialogField::Branch { &mut dialog.branch } else { &mut dialog.prompt };
            input.move_cursor(tui_textarea::CursorMove::Jump(top.saturating_add(at.1), left.saturating_add(at.0)));
        }
        HitTarget::Tab(_)
        | HitTarget::Row(_)
        | HitTarget::Key(_)
        | HitTarget::Setting(_)
        | HitTarget::Binding(_)
        | HitTarget::Scrollbar(_) => {}
    }
}
