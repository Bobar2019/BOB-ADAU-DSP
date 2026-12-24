//! The French tooltip layer for the toolbox cells — the French counterpart of the English
//! descriptions in `engine/data/param_semantics.json`. This table is NOT generated: it is
//! maintained by hand.
//!
//! - Keys: the SigmaStudio catalog class names (left column of `param_semantics.json`). They are
//!   the identity of a cell (catalog lookup, projects, `sigma100::params::schema`): do not rename
//!   them.
//! - Format: `(class, texte FR)`.
//! - Entries are added in batches. v1 covers the ~214 catalog cells eligible for the toolbox
//!   (`toolbox: show` in `param_semantics.json` — the eligible list is tracked in `NOTES-BOB.md`);
//!   families, native presets and hidden cells are deferred to v2.

/// `(SigmaStudio class, French description)`. Looked up by a linear scan in `help::fr_for`:
/// the table is small (~200 entries), no index needed.
pub(super) static FR: &[(&str, &str)] = &[];
