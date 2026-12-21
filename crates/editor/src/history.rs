//! Undo and redo, with typing and deleting coalesced into one step.

use std::time::{Duration, Instant};

/// One replacement, in the coordinates of the text after it: `new` sits at `start`, where `old` was.
#[derive(Clone, Debug)]
pub struct Change {
    pub start: usize,
    pub old: String,
    pub new: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EditKind {
    Other,
    Typing,
    DeleteBack,
    DeleteForward,
}

pub struct Step {
    pub changes: Vec<Change>,
    /// The selection (anchor, head) before and after.
    pub before: (usize, usize),
    pub after: (usize, usize),
    kind: EditKind,
    at: Instant,
}

#[derive(Default)]
pub struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
}

const COALESCE: Duration = Duration::from_millis(1000);
const LIMIT: usize = 1000;

impl History {
    pub fn push(
        &mut self,
        changes: Vec<Change>,
        before: (usize, usize),
        after: (usize, usize),
        kind: EditKind,
    ) {
        self.redo.clear();
        if let Some(last) = self.undo.last_mut()
            && kind != EditKind::Other
            && last.kind == kind
            && last.at.elapsed() < COALESCE
            && let ([l], [c]) = (last.changes.as_mut_slice(), changes.as_slice())
        {
            let merged = match kind {
                EditKind::Typing => {
                    let ok = l.old.is_empty()
                        && c.old.is_empty()
                        && c.start == l.start + l.new.len()
                        && !c.new.contains('\n');
                    if ok {
                        l.new.push_str(&c.new);
                    }
                    ok
                }
                EditKind::DeleteBack => {
                    let ok =
                        l.new.is_empty() && c.new.is_empty() && c.start + c.old.len() == l.start;
                    if ok {
                        l.start = c.start;
                        l.old.insert_str(0, &c.old);
                    }
                    ok
                }
                EditKind::DeleteForward => {
                    let ok = l.new.is_empty() && c.new.is_empty() && c.start == l.start;
                    if ok {
                        l.old.push_str(&c.old);
                    }
                    ok
                }
                EditKind::Other => false,
            };
            if merged {
                last.after = after;
                last.at = Instant::now();
                return;
            }
        }
        if self.undo.len() == LIMIT {
            self.undo.remove(0);
        }
        self.undo.push(Step {
            changes,
            before,
            after,
            kind,
            at: Instant::now(),
        });
    }

    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    /// Folds the steps from the n-th on into one, the single `change`.
    pub fn squash(
        &mut self,
        n: usize,
        change: Change,
        before: (usize, usize),
        after: (usize, usize),
    ) {
        self.undo.truncate(n);
        self.undo.push(Step {
            changes: vec![change],
            before,
            after,
            kind: EditKind::Other,
            at: Instant::now(),
        });
    }

    pub fn pop_undo(&mut self) -> Option<Step> {
        self.undo.pop()
    }

    pub fn pop_redo(&mut self) -> Option<Step> {
        self.redo.pop()
    }

    /// Records an undone step (its changes now the ones that redo it).
    pub fn undone(&mut self, mut step: Step, changes: Vec<Change>) {
        step.changes = changes;
        self.redo.push(step);
    }

    /// Records a redone step without clearing what's left to redo.
    pub fn redone(&mut self, mut step: Step, changes: Vec<Change>) {
        step.changes = changes;
        step.kind = EditKind::Other;
        self.undo.push(step);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

impl Change {
    /// The replacement that undoes this one.
    pub fn inverse(&self) -> (std::ops::Range<usize>, String) {
        (self.start..self.start + self.new.len(), self.old.clone())
    }
}
