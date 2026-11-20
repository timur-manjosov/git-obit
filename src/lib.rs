//! # git-obit
//!
//! Obituaries for deleted code.
//!
//! `git obit` walks the first-parent history of a repository, reconstructs the life of
//! every function at the AST level (birth, modifications, renames, moves, death,
//! resurrection) and writes a dignified, slightly absurd death notice for each function
//! that died.
//!
//! The crate is organized as a pipeline of small modules with strict one-way
//! dependencies; see `docs/DESIGN.md` for the architecture and the lifecycle state
//! machine.

pub mod history;

pub mod extract;

pub mod lifecycle;

pub mod chronicle;

pub mod obituary;

pub mod stats;

pub mod render;

pub mod cli;
