//! The script-side handles: small copyable references to model objects, resolved against the
//! document on every use (a handle to a deleted shape fails cleanly, as in lDiagrams).

use diagcraft_model::{PageId, ShapeId};

/// A shape (`Shape` in scripts).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShapeRef {
    pub page: PageId,
    pub id: ShapeId,
}

/// A page (`Page`).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PageRef {
    pub id: PageId,
}

/// The document (`doc`, `app.document`).
#[derive(Clone, Copy, Default)]
pub struct DocRef;

/// The selection of the current page (`selection`, `app.selection`).
#[derive(Clone, Copy, Default)]
pub struct SelectionRef;

/// The application (`app`).
#[derive(Clone, Copy, Default)]
pub struct AppRef;

/// The command palette's actions (`app.actions`).
#[derive(Clone, Copy, Default)]
pub struct ActionsRef;

/// The `ld` namespace: events, transactions, helpers.
#[derive(Clone, Copy, Default)]
pub struct LdRef;

/// `shape.data` (`Prop.*` cells) or `shape.user` (`User.*` cells).
#[derive(Clone, Copy)]
pub struct DataRef {
    pub shape: ShapeRef,
    pub prefix: &'static str,
}
