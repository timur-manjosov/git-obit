//! Integration tests for the `history` module against real repositories built with git.

// Tests and their helpers may unwrap: a failing fixture is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use git_obit::history::{
    ChangeKind, CommitId, CommitInfo, DiffBase, HistoryError, Horizon, PathFilter, Repository,
};
use support::{ALICE, BOB, Commit, TestRepo, shallow_clone};

fn rust_filter() -> PathFilter {
    PathFilter::new(["rs"], &[]).unwrap()
}

fn id(hex: &str) -> CommitId {
    CommitId::from_hex(hex).unwrap()
}

#[test]
fn first_parent_chain_is_oldest_first_and_rooted() {
    let repo = TestRepo::new();
    let first = repo.commit(Commit::new("one").write("a.rs", "fn a() {}"));
    let second = repo.commit(Commit::new("two").write("b.rs", "fn b() {}"));
    let third = repo.commit(Commit::new("three").write("c.rs", "fn c() {}"));

    let chain = Repository::open(repo.path())
        .unwrap()
        .first_parent_chain(None)
        .unwrap();

    assert_eq!(chain.commits, [id(&first), id(&second), id(&third)]);
    assert_eq!(chain.horizon, Horizon::Root);
}

#[test]
fn merged_branches_are_collapsed_into_the_merge_commit() {
    let repo = TestRepo::new();
    let base = repo.commit(Commit::new("base").write("a.rs", "fn a() {}"));
    repo.git(&["checkout", "--quiet", "-b", "feature"]);
    repo.commit(Commit::new("feature 1").write("f1.rs", "fn f1() {}"));
    repo.commit(Commit::new("feature 2").write("f2.rs", "fn f2() {}"));
    repo.git(&["checkout", "--quiet", "main"]);
    let mainline = repo.commit(Commit::new("mainline").write("m.rs", "fn m() {}"));
    repo.git_as(
        BOB,
        "2021-03-20T12:00:00+00:00",
        &[
            "merge",
            "--quiet",
            "--no-ff",
            "-m",
            "Merge branch feature",
            "feature",
        ],
    );
    let merge = repo.head();

    let repository = Repository::open(repo.path()).unwrap();
    let chain = repository.first_parent_chain(None).unwrap();
    assert_eq!(chain.commits, [id(&base), id(&mainline), id(&merge)]);

    // The merge is diffed against its first parent: both feature files arrive at once.
    let changes = repository
        .reader()
        .changes(id(&merge), DiffBase::FirstParent, &rust_filter())
        .unwrap();
    let paths: Vec<_> = changes.iter().map(|c| c.path.as_str()).collect();
    assert_eq!(paths, ["f1.rs", "f2.rs"]);

    let infos = repository.reader().commit_infos(&chain.commits).unwrap();
    assert!(infos[2].is_merge());
    assert!(!infos[1].is_merge());
}

#[test]
fn changes_report_added_modified_and_deleted_files_sorted_by_path() {
    let repo = TestRepo::new();
    repo.commit(
        Commit::new("setup")
            .write("src/a.rs", "fn a() {}")
            .write("src/b.rs", "fn b() {}")
            .write("notes.txt", "hello"),
    );
    let change = repo.commit(
        Commit::new("churn")
            .write("src/a.rs", "fn a() { 1; }")
            .delete("src/b.rs")
            .write("src/c.rs", "fn c() {}")
            .write("notes.txt", "changed, but not Rust"),
    );

    let repository = Repository::open(repo.path()).unwrap();
    let changes = repository
        .reader()
        .changes(id(&change), DiffBase::FirstParent, &rust_filter())
        .unwrap();

    let summary: Vec<(&str, &str)> = changes
        .iter()
        .map(|c| {
            let kind = match c.kind {
                ChangeKind::Added { .. } => "added",
                ChangeKind::Modified { .. } => "modified",
                ChangeKind::Deleted { .. } => "deleted",
            };
            (c.path.as_str(), kind)
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("src/a.rs", "modified"),
            ("src/b.rs", "deleted"),
            ("src/c.rs", "added")
        ]
    );
}

#[test]
fn root_commit_is_diffed_against_the_empty_tree() {
    let repo = TestRepo::new();
    let root = repo.commit(
        Commit::new("root")
            .write("a.rs", "fn a() {}")
            .write("d/b.rs", "fn b() {}"),
    );

    let changes = Repository::open(repo.path())
        .unwrap()
        .reader()
        .changes(id(&root), DiffBase::FirstParent, &rust_filter())
        .unwrap();

    assert_eq!(changes.len(), 2);
    assert!(
        changes
            .iter()
            .all(|c| matches!(c.kind, ChangeKind::Added { .. }))
    );
}

#[test]
fn empty_tree_base_imports_everything_even_for_a_commit_with_a_parent() {
    let repo = TestRepo::new();
    repo.commit(Commit::new("one").write("a.rs", "fn a() {}"));
    let second = repo.commit(Commit::new("two").write("b.rs", "fn b() {}"));

    let changes = Repository::open(repo.path())
        .unwrap()
        .reader()
        .changes(id(&second), DiffBase::EmptyTree, &rust_filter())
        .unwrap();

    let paths: Vec<_> = changes.iter().map(|c| c.path.as_str()).collect();
    assert_eq!(paths, ["a.rs", "b.rs"]);
}

#[test]
fn mode_only_changes_and_symlinks_are_not_changes() {
    let repo = TestRepo::new();
    repo.commit(Commit::new("setup").write("a.rs", "fn a() {}"));
    // Staged through the index rather than the file system, so that the test means the
    // same on Windows, where neither the executable bit nor symlinks exist by default.
    repo.git(&["update-index", "--chmod=+x", "a.rs"]);
    std::fs::write(repo.path().join("link-target"), "a.rs").unwrap();
    let target = repo.git(&["hash-object", "-w", "link-target"]);
    std::fs::remove_file(repo.path().join("link-target")).unwrap();
    let entry = format!("120000,{target},link.rs");
    repo.git(&["update-index", "--add", "--cacheinfo", &entry]);
    repo.git(&["commit", "--quiet", "-m", "chmod and symlink"]);
    let commit = repo.head();
    assert_eq!(
        repo.git(&["ls-tree", "HEAD"]).lines().count(),
        2,
        "the commit holds the executable file and the symlink"
    );

    let changes = Repository::open(repo.path())
        .unwrap()
        .reader()
        .changes(id(&commit), DiffBase::FirstParent, &rust_filter())
        .unwrap();

    assert!(changes.is_empty(), "got {changes:?}");
}

#[test]
fn path_patterns_restrict_the_changes() {
    let repo = TestRepo::new();
    let commit = repo.commit(
        Commit::new("two dirs")
            .write("keep/a.rs", "fn a() {}")
            .write("drop/b.rs", "fn b() {}"),
    );
    let filter = PathFilter::new(["rs"], &["keep".to_owned()]).unwrap();

    let changes = Repository::open(repo.path())
        .unwrap()
        .reader()
        .changes(id(&commit), DiffBase::FirstParent, &filter)
        .unwrap();

    let paths: Vec<_> = changes.iter().map(|c| c.path.as_str()).collect();
    assert_eq!(paths, ["keep/a.rs"]);
}

#[test]
fn blobs_can_be_read_back() {
    let repo = TestRepo::new();
    let commit = repo.commit(Commit::new("x").write("a.rs", "fn answer() -> u8 { 42 }"));
    let repository = Repository::open(repo.path()).unwrap();
    let reader = repository.reader();

    let changes = reader
        .changes(id(&commit), DiffBase::FirstParent, &rust_filter())
        .unwrap();
    let blob = changes[0].new_blob().unwrap();

    assert_eq!(reader.read_blob(blob).unwrap(), b"fn answer() -> u8 { 42 }");
    assert_eq!(reader.blob_size(blob).unwrap(), 24);
}

#[test]
fn commit_infos_carry_author_time_and_message() {
    let repo = TestRepo::new();
    let commit = repo.commit(
        Commit::new("fix: the thing\n\nBody text.")
            .by(BOB)
            .on("2022-07-01T09:30:00+02:00")
            .write("a.rs", "fn a() {}"),
    );
    let repository = Repository::open(repo.path()).unwrap();

    let infos = repository.reader().commit_infos(&[id(&commit)]).unwrap();
    let info = &infos[0];

    assert_eq!(info.author.name, "Bob Example");
    assert_eq!(info.author.email, "bob@example.com");
    assert_eq!(info.headline(), "fix: the thing");
    assert_eq!(info.parent_count, 0);
    assert_eq!(info.time.offset_seconds, 2 * 3600);
    assert_eq!(info.time.seconds, 1_656_660_600); // 2022-07-01T07:30:00Z
}

#[test]
fn mailmap_merges_identities() {
    let repo = TestRepo::new();
    repo.commit(Commit::new("add mailmap").write(
        ".mailmap",
        "Robert Example <bob@example.com> <bob@old-employer.example>\n",
    ));
    let commit = repo.commit(Commit::new("old address").by(support::Person {
        name: "bob",
        email: "bob@old-employer.example",
    }));

    let repository = Repository::open(repo.path()).unwrap();
    let info = &repository.reader().commit_infos(&[id(&commit)]).unwrap()[0];

    assert_eq!(info.author.name, "Robert Example");
    assert_eq!(info.author.email, "bob@example.com");
}

#[test]
fn limit_truncates_to_the_newest_commits() {
    let repo = TestRepo::new();
    for n in 0..5 {
        repo.commit(Commit::new(&format!("commit {n}")).write(&format!("f{n}.rs"), "fn f() {}"));
    }
    let repository = Repository::open(repo.path()).unwrap();

    let chain = repository.first_parent_chain(Some(2)).unwrap();
    let infos = repository.reader().commit_infos(&chain.commits).unwrap();

    assert_eq!(chain.horizon, Horizon::Truncated);
    let messages: Vec<_> = infos.iter().map(CommitInfo::headline).collect();
    assert_eq!(messages, ["commit 3", "commit 4"]);
}

#[test]
fn a_limit_that_covers_everything_still_reports_the_root() {
    let repo = TestRepo::new();
    repo.commit(Commit::new("only").write("a.rs", "fn a() {}"));
    let chain = Repository::open(repo.path())
        .unwrap()
        .first_parent_chain(Some(100))
        .unwrap();
    assert_eq!(chain.horizon, Horizon::Root);
}

#[test]
fn shallow_clones_are_detected_and_stop_at_the_boundary() {
    let origin = TestRepo::new();
    for n in 0..4 {
        origin.commit(Commit::new(&format!("commit {n}")).write(&format!("f{n}.rs"), "fn f() {}"));
    }
    let (_guard, clone) = shallow_clone(&origin, 2);

    let repository = Repository::open(&clone).unwrap();
    assert!(repository.is_shallow().unwrap());
    let chain = repository.first_parent_chain(None).unwrap();

    assert_eq!(chain.commits.len(), 2);
    assert_eq!(chain.horizon, Horizon::Shallow);

    // The boundary commit must be importable as a whole: its parent is missing.
    let changes = repository
        .reader()
        .changes(chain.commits[0], DiffBase::EmptyTree, &rust_filter())
        .unwrap();
    assert_eq!(
        changes.len(),
        3,
        "f0, f1 and f2 exist in the boundary commit's tree"
    );
}

#[test]
fn full_clones_are_not_shallow() {
    let repo = TestRepo::new();
    repo.commit(Commit::new("x").write("a.rs", "fn a() {}"));
    assert!(!Repository::open(repo.path()).unwrap().is_shallow().unwrap());
}

#[test]
fn empty_repositories_are_reported_as_such() {
    let repo = TestRepo::new();
    let error = Repository::open(repo.path())
        .unwrap()
        .first_parent_chain(None)
        .unwrap_err();
    assert!(
        matches!(error, HistoryError::EmptyRepository),
        "got {error:?}"
    );
}

#[test]
fn directories_outside_any_repository_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let error = Repository::open(dir.path())
        .err()
        .expect("no repository here");
    assert!(
        matches!(error, HistoryError::NotARepository { .. }),
        "got {error:?}"
    );
    assert!(error.to_string().starts_with("not a git repository"));
}

#[test]
fn repositories_are_found_from_subdirectories_and_named_after_their_directory() {
    let repo = TestRepo::new();
    repo.commit(Commit::new("x").write("deep/er/a.rs", "fn a() {}"));
    let repository = Repository::open(repo.path().join("deep/er")).unwrap();
    let expected = repo
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert_eq!(repository.name(), expected);
}

#[test]
fn bare_repositories_work() {
    let origin = TestRepo::new();
    origin.commit(Commit::new("x").write("a.rs", "fn a() {}"));
    let dir = tempfile::tempdir().unwrap();
    let bare = dir.path().join("project.git");
    support::run_git(
        dir.path(),
        ALICE,
        "2021-03-14T12:00:00+00:00",
        &[
            "clone",
            "--quiet",
            "--bare",
            origin.path().to_str().unwrap(),
            bare.to_str().unwrap(),
        ],
    );

    let repository = Repository::open(&bare).unwrap();
    assert_eq!(repository.name(), "project");
    assert_eq!(
        repository.first_parent_chain(None).unwrap().commits.len(),
        1
    );
}
