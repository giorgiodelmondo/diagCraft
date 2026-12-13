//! The Visio package read through `craft::opc`, within limits for untrusted files: parts,
//! relationships (cached per source part) and content types. Replaces lDiagrams `io/vsdx/Opc` and
//! `Zip`.

use crate::{Error, Result};
use craft::opc::{ContentTypes, Limits, Oversized, Package, Rel, Rels};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Most ZIP entries in a package.
pub(crate) const MAX_ENTRIES: usize = 20_000;
/// Most bytes one part inflates to.
pub(crate) const MAX_PART: u64 = 64 * 1024 * 1024;
/// Most bytes the whole package inflates to.
pub(crate) const MAX_TOTAL: u64 = 512 * 1024 * 1024;

/// A package opened for reading.
pub(crate) struct Pkg {
    pkg: Package,
    types: ContentTypes,
    rels: RefCell<HashMap<String, Rc<Rels>>>,
}

impl Pkg {
    /// Opens a package from its bytes. Parts over the limits are left out.
    pub(crate) fn open(bytes: &[u8]) -> Result<Pkg> {
        let limits = Limits { oversized: Oversized::Skip, ..Limits::new(MAX_ENTRIES, MAX_PART, MAX_TOTAL) };
        let pkg = Package::open(bytes, &limits)
            .map_err(|e| Error::NotVisio(format!("The file is not a Visio package ({e}).")))?;
        let types = pkg.content_types();
        Ok(Pkg { pkg, types, rels: RefCell::new(HashMap::new()) })
    }

    pub(crate) fn has_part(&self, name: &str) -> bool {
        !name.is_empty() && self.pkg.get(name).is_some()
    }

    /// The bytes of part `name`; empty when there is no such part.
    pub(crate) fn part(&self, name: &str) -> &[u8] {
        self.pkg.get(name).unwrap_or_default()
    }

    /// The content type of part `name`; empty when unknown.
    pub(crate) fn content_type(&self, name: &str) -> String {
        self.types.of(name).unwrap_or_default().to_owned()
    }

    /// The relationships whose source is `part` (`""` = the package itself).
    pub(crate) fn relationships(&self, part: &str) -> Rc<Rels> {
        if let Some(r) = self.rels.borrow().get(part) {
            return Rc::clone(r);
        }
        let r = Rc::new(self.pkg.rels(part));
        self.rels.borrow_mut().insert(part.to_owned(), Rc::clone(&r));
        r
    }

    /// The target of the first relationship of `part` whose type ends with `/suffix`; empty when
    /// there is none.
    pub(crate) fn target(&self, part: &str, suffix: &str) -> String {
        self.relationships(part).first(suffix).map(|r| r.target.clone()).unwrap_or_default()
    }

    /// The target of relationship `id` of `part`; empty when there is none.
    pub(crate) fn target_by_id(&self, part: &str, id: &str) -> String {
        if id.is_empty() {
            return String::new();
        }
        self.relationships(part).by_id(id).map(|r| r.target.clone()).unwrap_or_default()
    }

    /// Every relationship of `part`.
    pub(crate) fn rel_list(&self, part: &str) -> Vec<Rel> {
        self.relationships(part).list.clone()
    }
}
