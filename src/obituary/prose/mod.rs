//! The prose: sentence banks and the logic that assembles them into an obituary.
//!
//! * `banks`: every sentence variant, grouped by purpose;
//! * `vars`: the values placeholders stand for;
//! * `compose`: which sentences apply, which variant is chosen, how they are assembled.

mod banks;
mod compose;
mod vars;

pub(super) use compose::{deceased, living};

#[cfg(test)]
mod tests;
