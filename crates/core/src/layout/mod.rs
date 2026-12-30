//! Library layout: templates, grouping files into item folders, proposing a
//! template for existing folders, and placing new files by write policy.

mod group;
pub mod inherit;
mod place;
mod propose;
mod template;

pub use group::{Group, Hints, corrected_ids, group, has_ids};
pub use place::{Incoming, LayoutExample, Placement, WritePolicy, example, examples, place};
pub use propose::{Proposal, propose};
pub use template::{
    DEFAULT_MOVIES, DEFAULT_TV, ID_TOKENS, LibraryKind, Template, TemplateError, TemplatePiece,
    TemplateRole,
};
