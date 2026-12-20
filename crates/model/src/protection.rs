//! Shape protection: the ShapeSheet Protection cells (`LockMoveX`, `LockWidth`, `LockDelete`, ...)
//! that keep a shape from being moved, resized, turned, deleted, selected, retyped or reformatted.
//!
//! A lock is on when its cell holds a value other than 0 (VSDX files write `1`, some `TRUE`).
//! Locks of a group cover its members too: a member of a group that may not move does not move.

use crate::group::parent_group;
use crate::{CellValue, Page, Shape, ShapeId, names, text};

/// One protection lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lock {
    /// The pin keeps its x.
    MoveX,
    /// The pin keeps its y.
    MoveY,
    Width,
    Height,
    /// Resizes keep the width-to-height ratio.
    Aspect,
    /// No rotating or flipping.
    Rotate,
    Delete,
    /// Clicks, marquees and Select All pass the shape by.
    Select,
    TextEdit,
    Format,
}

impl Lock {
    /// Every lock, in the order the Inspector lists them.
    pub const ALL: [Lock; 10] = [
        Lock::Width,
        Lock::Height,
        Lock::Aspect,
        Lock::MoveX,
        Lock::MoveY,
        Lock::Rotate,
        Lock::TextEdit,
        Lock::Format,
        Lock::Select,
        Lock::Delete,
    ];

    /// The ShapeSheet cell holding the lock.
    pub fn cell(self) -> &'static str {
        match self {
            Lock::MoveX => names::LOCK_MOVE_X,
            Lock::MoveY => names::LOCK_MOVE_Y,
            Lock::Width => names::LOCK_WIDTH,
            Lock::Height => names::LOCK_HEIGHT,
            Lock::Aspect => names::LOCK_ASPECT,
            Lock::Rotate => names::LOCK_ROTATE,
            Lock::Delete => names::LOCK_DELETE,
            Lock::Select => names::LOCK_SELECT,
            Lock::TextEdit => names::LOCK_TEXT_EDIT,
            Lock::Format => names::LOCK_FORMAT,
        }
    }
}

/// Whether the cell `name` of `s` is on: a number or boolean other than 0, or text reading as one.
fn on(s: &Shape, name: &str) -> bool {
    match s.value(name) {
        Some(CellValue::Number(n)) => *n != 0.0,
        Some(CellValue::Bool(b)) => *b,
        Some(CellValue::Text(t)) => {
            let t = t.trim();
            t.eq_ignore_ascii_case("true") || t.parse::<f64>().is_ok_and(|n| n != 0.0)
        }
        _ => false,
    }
}

/// Whether `s` itself has `lock` on.
pub fn has_lock(s: &Shape, lock: Lock) -> bool {
    on(s, lock.cell())
}

/// Whether shape `id` of `page`, or a group it belongs to, has `lock` on.
pub fn is_locked(page: &Page, id: ShapeId, lock: Lock) -> bool {
    /// Deeper nesting is taken as a cycle.
    const MAX_DEPTH: usize = 64;
    let mut cur = page.shape(id);
    for _ in 0..MAX_DEPTH {
        let Some(s) = cur else { return false };
        if has_lock(s, lock) {
            return true;
        }
        cur = parent_group(page, s);
    }
    false
}

/// The cells of a shape's format, which [`Lock::Format`] protects: fill, line, shadow, arrows and
/// the text's format.
pub fn is_format_cell(name: &str) -> bool {
    const FORMAT: [&str; 23] = [
        names::FILL_FOREGND,
        names::FILL_PATTERN,
        names::FILL_BKGND,
        names::FILL_TRANS,
        names::FILL_GRADIENT,
        names::FILL_GRADIENT_DIR,
        names::FILL_GRADIENT_ANGLE,
        names::LINE_COLOR,
        names::LINE_PATTERN,
        names::LINE_WEIGHT,
        names::LINE_TRANS,
        names::BEGIN_ARROW,
        names::END_ARROW,
        names::SHADOW_PATTERN,
        names::SHADOW_COLOR,
        names::SHADOW_TRANS,
        names::SHADOW_OFFSET_X,
        names::SHADOW_OFFSET_Y,
        names::CHAR_SIZE,
        names::CHAR_COLOR,
        names::CHAR_STYLE,
        "LineCap",
        "Rounding",
    ];
    FORMAT.contains(&name) || text::FORMAT_CELLS.contains(&name)
}
