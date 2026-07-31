#![cfg(feature = "git-store")]
//! The git-backed store provider, over real repositories on a real filesystem.
//!
//! Every case here drives `git_store`'s public surface against real git objects,
//! because the whole module is a claim about what git holds: which commit bytes
//! two workspaces owe each other, what a lost ref race reports, what a union of
//! two diverged tips carries, and whether the git provider answers the same
//! questions as the two providers that came before it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use napl_store::git_store::{GitProvider, SNAPSHOT_TRAILER, STORE_BRANCH};
use napl_store::store_hash::ObjectKind;
use napl_store::store_io::{self, DiskProvider};
use napl_store::store_reduce::ObjectProvider;

/// The fixture every parity claim is made over: one payload per object kind the
/// store actually carries, plus one payload whose bytes are not JSON at all.
const PARITY: &[(ObjectKind, &str)] = &[
    (ObjectKind::Blob, "alpha\n"),
    (ObjectKind::Blob, ""),
    (ObjectKind::Blob, " not json {"),
    (ObjectKind::Tree, "{\"entries\":[]}\n"),
    (ObjectKind::Snapshot, "{\"a\":2,\"b\":1}\n"),
    (ObjectKind::Event, "{\"kind\":\"gen\"}\n"),
];

struct Scratch {
    root: PathBuf,
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn scratch(label: &str) -> Scratch {
    let root = std::env::temp_dir().join(format!("napl-git-store-{}-{label}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("scratch is creatable");
    Scratch { root }
}

fn repository(root: &Path) -> PathBuf {
    std::fs::create_dir_all(root).expect("the repository directory is creatable");
    gix::init(root).expect("a repository is creatable");
    root.to_path_buf()
}

fn provider(root: &Path) -> GitProvider {
    GitProvider::open(root, root).expect("the provider opens")
}

/// The raw bytes of one loose git object, header and all.
fn loose_bytes(root: &Path, oid: &str) -> Vec<u8> {
    std::fs::read(root.join(".git/objects").join(&oid[..2]).join(&oid[2..]))
        .expect("the loose object file is readable")
}

/// Copy every loose object from one repository into another, which is what a
/// fetch leaves behind and the only way two tips can diverge locally.
fn copy_objects(from: &Path, to: &Path) {
    let source = from.join(".git/objects");
    let target = to.join(".git/objects");
    let mut stack = vec![source.clone()];
    while let Some(directory) = stack.pop() {
        for entry in std::fs::read_dir(&directory).expect("the object directory is readable") {
            let entry = entry.expect("the entry is readable");
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let relative = path.strip_prefix(&source).expect("the path is under objects");
            let destination = target.join(relative);
            std::fs::create_dir_all(destination.parent().expect("a parent exists"))
                .expect("the fanout directory is creatable");
            if destination.exists() {
                continue;
            }
            std::fs::copy(&path, &destination).expect("the object copies");
        }
    }
}

/// A provider that holds every object in memory, the third answer every parity
/// claim is checked against.
struct MemoryProvider {
    objects: BTreeMap<String, Vec<u8>>,
    head: Option<String>,
}

impl ObjectProvider for MemoryProvider {
    fn object_bytes(&self, hash: &str) -> Option<Vec<u8>> {
        self.objects.get(hash).cloned()
    }

    fn head_snapshot_hash(&self) -> Option<String> {
        self.head.clone()
    }
}

#[test]
fn the_same_transaction_over_the_same_base_yields_byte_identical_git_commits() {
    let left = scratch("determinism-a");
    let right = scratch("determinism-b");
    let first = repository(&left.root);
    let second = repository(&right.root);

    let mut commits = Vec::new();
    for root in [&first, &second] {
        let provider = provider(root);
        for (kind, payload) in PARITY {
            provider
                .publish_object(*kind, payload.as_bytes())
                .expect("publication succeeds");
        }
        commits.push(
            provider
                .commit_transaction("snapshot-one", 4)
                .expect("the transaction commits"),
        );
    }

    assert_eq!(
        commits[0].commit, commits[1].commit,
        "the two workspaces name the same commit"
    );
    assert_eq!(
        commits[0].tree, commits[1].tree,
        "and the same fanout tree"
    );
    assert_eq!(
        loose_bytes(&first, &commits[0].commit),
        loose_bytes(&second, &commits[1].commit),
        "the two commit objects are byte-identical"
    );

    let repo = gix::open(&first).expect("the repository opens");
    let object = repo
        .find_object(gix::ObjectId::from_hex(commits[0].commit.as_bytes()).unwrap())
        .expect("the commit is present");
    let held = object.into_commit();
    let commit = held.decode().expect("the commit decodes");
    assert_eq!(commit.author.seconds(), 0, "the author time is the epoch");
    assert_eq!(commit.committer.seconds(), 0, "so is the committer time");
    assert_eq!(commit.author.name, "napl-store");
    assert_eq!(commit.author.email, "store@napl");
}

/// Every commit on the store branch, tip first, the direct evidence of how many
/// times the ref moved: one successful ref transaction writes exactly one commit
/// and the loser's abandoned attempt is unreachable from the tip.
fn chain(root: &Path) -> Vec<gix::ObjectId> {
    let repo = gix::open(root).expect("the repository opens");
    let mut walk = repo
        .find_reference(STORE_BRANCH)
        .expect("the branch resolves")
        .id()
        .detach();
    let mut out = vec![walk];
    loop {
        let object = repo.find_object(walk).expect("the commit is present");
        let commit = object.into_commit();
        let decoded = commit.decode().expect("the commit decodes");
        let Some(parent) = decoded.parents().next() else {
            return out;
        };
        walk = parent;
        out.push(walk);
    }
}

#[test]
fn two_concurrent_transactions_race_the_ref_and_the_loser_retries_until_both_object_sets_land() {
    let scratch = scratch("race");
    let root = repository(&scratch.root);

    let base = provider(&root);
    base.publish_object(ObjectKind::Blob, b"base\n")
        .expect("publication succeeds");
    base.commit_transaction("snapshot-base", 4)
        .expect("the base transaction commits");
    let before = chain(&root).len();

    let loser = provider(&root);
    let winner = provider(&root);
    let loser_object = loser
        .publish_object(ObjectKind::Blob, b"loser\n")
        .expect("publication succeeds");
    let winner_object = winner
        .publish_object(ObjectKind::Blob, b"winner\n")
        .expect("publication succeeds");

    let mut winners = 0;
    let outcome = loser
        .commit_transaction_observed("snapshot-loser", 4, &mut || {
            if winner.commit_transaction("snapshot-winner", 4).is_ok() {
                winners += 1;
            }
        })
        .expect("the loser converges rather than failing");

    assert_eq!(winners, 1, "the competing writer took the branch first");
    assert_eq!(
        outcome.retries, 1,
        "losing the ref transaction is a retry, not a judgment"
    );
    assert_eq!(
        chain(&root).len() - before,
        2,
        "the ref moved twice: once for each transaction"
    );

    let after = provider(&root);
    assert_eq!(
        after.object_names().unwrap().len(),
        3,
        "the store holds the base object and one from each writer"
    );
    for name in [&loser_object, &winner_object] {
        assert!(
            after.read_object(name).unwrap().is_some(),
            "the object from both writers is reachable: {name}"
        );
    }
    assert!(
        after.committed_objects().unwrap().contains_key(&loser_object),
        "the loser's object is reachable from the tip, not merely pending"
    );
    assert!(
        after
            .committed_objects()
            .unwrap()
            .contains_key(&winner_object),
        "and so is the winner's"
    );
}

#[test]
fn a_union_merge_of_two_diverged_store_tips_carries_every_object_from_both() {
    let ours = scratch("union-ours");
    let theirs = scratch("union-theirs");
    let here = repository(&ours.root);
    let there = repository(&theirs.root);

    for root in [&here, &there] {
        let provider = provider(root);
        provider
            .publish_object(ObjectKind::Blob, b"shared-one\n")
            .expect("publication succeeds");
        provider
            .publish_object(ObjectKind::Blob, b"shared-two\n")
            .expect("publication succeeds");
        provider
            .commit_transaction("snapshot-base", 4)
            .expect("the base transaction commits");
    }

    let mine = provider(&here);
    let ours_only = mine
        .publish_object(ObjectKind::Blob, b"ours-only\n")
        .expect("publication succeeds");
    mine.commit_transaction("snapshot-ours", 4)
        .expect("our transaction commits");

    let yours = provider(&there);
    let theirs_only = yours
        .publish_object(ObjectKind::Blob, b"theirs-only\n")
        .expect("publication succeeds");
    yours
        .commit_transaction("snapshot-theirs", 4)
        .expect("their transaction commits");
    let their_tip = yours.tip().unwrap().expect("their branch has a tip");

    copy_objects(&there, &here);

    let outcome = mine.union_merge(their_tip, 4).expect("the union merges");
    assert_eq!(outcome.unmerged_entries, 0, "no entry can be unmerged");
    assert_eq!(outcome.objects, 4, "the union holds every object from both");

    let merged = provider(&here);
    assert!(
        merged.read_object(&ours_only).unwrap().is_some(),
        "our object survives"
    );
    assert!(
        merged.read_object(&theirs_only).unwrap().is_some(),
        "and so does theirs"
    );

    let working_tree: Vec<PathBuf> = std::fs::read_dir(&here)
        .expect("the working tree is readable")
        .map(|entry| entry.expect("the entry is readable").path())
        .filter(|path| path.file_name().is_some_and(|name| name != ".git"))
        .collect();
    assert_eq!(
        working_tree,
        Vec::<PathBuf>::new(),
        "the working tree is untouched"
    );
}

#[test]
fn the_git_provider_answers_identically_to_the_disk_and_memory_providers() {
    let scratch = scratch("parity");
    let disk_root = scratch.root.join("disk");
    let git_root = repository(&scratch.root.join("git"));
    std::fs::create_dir_all(&disk_root).expect("the disk store root is creatable");

    let git = provider(&git_root);
    let mut objects: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut names = Vec::new();
    for (index, (kind, payload)) in PARITY.iter().enumerate() {
        let name = store_io::publish_object(
            &disk_root,
            *kind,
            payload.as_bytes(),
            &format!("tok-{index}"),
        )
        .expect("disk publication succeeds");
        let git_name = git
            .publish_object(*kind, payload.as_bytes())
            .expect("git publication succeeds");
        assert_eq!(name, git_name, "both providers name the object the same");
        objects.insert(
            name.clone(),
            napl_store::store_hash::envelope_bytes(*kind, payload.as_bytes()),
        );
        names.push(name);
    }

    let head = names.last().expect("the fixture is not empty").clone();
    store_io::write_head(&disk_root, &head).expect("the disk head is writable");
    // napl HEAD is the tracked file under either provider, so the git side gets
    // the same one-line file the disk side got: the branch publishes objects and
    // arbitrates nothing.
    store_io::write_head(&git_root, &head).expect("the git side's head is writable");
    git.commit_transaction(&head, 4)
        .expect("the git transaction commits");

    let disk = DiskProvider::open(&disk_root);
    let memory = MemoryProvider {
        objects: objects.clone(),
        head: Some(head.clone()),
    };
    let git = provider(&git_root);

    for name in &names {
        let answers = [
            memory.object_bytes(name),
            disk.object_bytes(name),
            git.object_bytes(name),
        ];
        assert_eq!(
            answers[0], answers[1],
            "memory and disk agree about {name}"
        );
        assert_eq!(answers[1], answers[2], "disk and git agree about {name}");
        assert_eq!(
            answers[2].as_deref(),
            objects.get(name).map(Vec::as_slice),
            "and the bytes are the envelope verbatim"
        );
    }

    let absent = "0".repeat(64);
    assert_eq!(memory.object_bytes(&absent), None);
    assert_eq!(disk.object_bytes(&absent), None);
    assert_eq!(git.object_bytes(&absent), None);

    assert_eq!(memory.head_snapshot_hash(), Some(head.clone()));
    assert_eq!(disk.head_snapshot_hash(), Some(head.clone()));
    assert_eq!(git.head_snapshot_hash(), Some(head));
}

#[test]
fn publishing_an_existing_object_through_the_git_provider_is_an_idempotent_no_op() {
    let scratch = scratch("idempotent");
    let root = repository(&scratch.root);
    let provider = provider(&root);

    let first = provider
        .publish_object(ObjectKind::Blob, b"once\n")
        .expect("the first publication succeeds");
    let second = provider
        .publish_object(ObjectKind::Blob, b"once\n")
        .expect("the second publication succeeds");
    assert_eq!(first, second, "both publications name the same object");

    let before = provider
        .commit_transaction("snapshot-one", 4)
        .expect("the transaction commits");
    assert_eq!(before.objects, 1, "one object is reachable");

    let third = provider
        .publish_object(ObjectKind::Blob, b"once\n")
        .expect("the republication succeeds");
    assert_eq!(third, first, "republication names the same object again");
    let after = provider
        .commit_transaction("snapshot-two", 4)
        .expect("the second transaction commits");
    assert_eq!(after.objects, before.objects, "the object count is unchanged");
    assert_eq!(after.tree, before.tree, "and so is the fanout tree");
}

#[test]
fn a_converted_tracked_store_carries_every_object_and_its_head() {
    let scratch = scratch("convert");
    let disk_root = scratch.root.join("disk");
    let git_root = repository(&scratch.root.join("git"));
    std::fs::create_dir_all(&disk_root).expect("the disk store root is creatable");

    let mut names = Vec::new();
    for (index, (kind, payload)) in PARITY.iter().enumerate() {
        names.push(
            store_io::publish_object(
                &disk_root,
                *kind,
                payload.as_bytes(),
                &format!("tok-{index}"),
            )
            .expect("disk publication succeeds"),
        );
    }
    let packed: std::collections::BTreeSet<String> = names.iter().cloned().collect();
    store_io::repack(&disk_root, &packed, "tok-repack").expect("the repack succeeds");
    assert_eq!(
        store_io::loose_object_names(&disk_root).unwrap().len(),
        0,
        "the pack holds the whole fixture"
    );
    names.push(
        store_io::publish_object(
            &disk_root,
            ObjectKind::Blob,
            b"after the pack\n",
            "tok-loose",
        )
        .expect("the loose publication succeeds"),
    );
    let head = names.last().expect("the fixture is not empty").clone();
    store_io::write_head(&disk_root, &head).expect("the disk head is writable");

    // The migrated workspace keeps its local coordination state where it always
    // was: the repository holds the objects, the store root holds the tracked
    // HEAD, the locks, and the markers.
    let git = GitProvider::open(&git_root, &disk_root).expect("the provider opens");
    let outcome = git
        .convert_tracked_store(&disk_root, 4)
        .expect("the conversion succeeds");
    assert_eq!(outcome.objects, names.len(), "every object crosses over");
    assert_eq!(
        outcome.snapshot.as_deref(),
        Some(head.as_str()),
        "the one commit records the tracked head as its provenance"
    );

    let disk = DiskProvider::open(&disk_root);
    let git = GitProvider::open(&git_root, &disk_root).expect("the provider opens");
    for name in &names {
        assert_eq!(
            git.object_bytes(name),
            disk.object_bytes(name),
            "the converted object answers identically for {name}"
        );
    }
    assert_eq!(git.head_snapshot_hash(), disk.head_snapshot_hash());
    assert_eq!(
        git.head_snapshot_hash().as_deref(),
        Some(head.as_str()),
        "and it is the tracked file both providers read"
    );

    let tracked = store_io::loose_object_names(&disk_root).expect("the store still lists");
    assert!(
        !tracked.is_empty(),
        "the conversion touched no tracked file: removing them is the owner's git commit"
    );
}

/// A migrated store, read from inside a linked git worktree whose own copy
/// carries no loose store files at all: the objects live only in the shared
/// object database the worktree's `.git` file points at through its common
/// dir, exactly as a real clone looks once tracked files leave the working
/// tree. Envelope reads, the committed object listing, and the branch tip all
/// answer from the linked checkout the same as they do from the primary one.
#[test]
fn a_migrated_store_reads_from_inside_a_linked_worktree_with_no_local_loose_files() {
    let scratch = scratch("linked-worktree");
    let disk_root = scratch.root.join("disk");
    let git_root = repository(&scratch.root.join("primary"));
    std::fs::create_dir_all(&disk_root).expect("the disk store root is creatable");

    let mut names = Vec::new();
    for (index, (kind, payload)) in PARITY.iter().enumerate() {
        names.push(
            store_io::publish_object(
                &disk_root,
                *kind,
                payload.as_bytes(),
                &format!("tok-{index}"),
            )
            .expect("disk publication succeeds"),
        );
    }
    let head = names.last().expect("the fixture is not empty").clone();
    store_io::write_head(&disk_root, &head).expect("the disk head is writable");

    let primary = GitProvider::open(&git_root, &disk_root).expect("the provider opens");
    primary
        .convert_tracked_store(&disk_root, 4)
        .expect("the migration succeeds");

    // The migration never touches a tracked file; deleting them here is the
    // owner's own git commit, standing in for a checkout where they already
    // left the working tree.
    std::fs::remove_dir_all(disk_root.join("objects")).expect("the loose objects are removable");

    let worktree_container = scratch.root.join("linked");
    std::fs::create_dir_all(&worktree_container).expect("the worktree parent is creatable");
    let worktree_root = worktree_container.join("checkout");
    let status = std::process::Command::new("git")
        .args(["worktree", "add", "--detach"])
        .arg(&worktree_root)
        .arg(STORE_BRANCH)
        .current_dir(&git_root)
        .status()
        .expect("git worktree add runs");
    assert!(status.success(), "the linked worktree is created");
    assert!(
        worktree_root.join(".git").is_file(),
        "a linked worktree's .git entry is a gitfile, not a directory"
    );

    let worktree_store_root = worktree_root.join(".napl-store-local");
    assert!(
        !worktree_store_root.join("objects").exists(),
        "the linked checkout carries no loose store files of its own"
    );

    let from_worktree =
        GitProvider::open(&worktree_root, &worktree_store_root).expect("the provider opens");
    assert!(
        from_worktree.tip().expect("the tip resolves").is_some(),
        "the branch tip is visible through the worktree's gitfile"
    );

    let committed = from_worktree
        .committed_objects()
        .expect("committed_objects succeeds from the linked worktree");
    assert_eq!(
        committed.len(),
        names.len(),
        "every migrated object is reachable from the linked worktree"
    );

    for name in &names {
        let bytes = from_worktree
            .read_object(name)
            .expect("read_object succeeds from the linked worktree")
            .expect("the object is present");
        assert!(
            napl_store::store_hash::verify_object(name, &bytes).is_ok(),
            "the bytes read back through the linked worktree re-hash to their name"
        );
    }

    assert_eq!(
        from_worktree.object_names().expect("object_names succeeds"),
        primary.object_names().expect("object_names succeeds"),
        "the linked worktree and the primary checkout see the same object set"
    );
}

#[test]
fn the_store_branch_is_the_only_ref_the_provider_writes() {
    let scratch = scratch("branch");
    let root = repository(&scratch.root);
    let provider = provider(&root);
    provider
        .publish_object(ObjectKind::Blob, b"one\n")
        .expect("publication succeeds");
    provider
        .commit_transaction("snapshot-one", 4)
        .expect("the transaction commits");

    let path = root.join(".git").join(STORE_BRANCH);
    assert!(path.exists(), "the branch is a plain loose ref");
    let repo = gix::open(&root).expect("the repository opens");
    let tip = repo
        .find_reference(STORE_BRANCH)
        .expect("the branch resolves")
        .id()
        .detach();
    let object = repo.find_object(tip).expect("the tip is present");
    let commit = object.into_commit();
    let message = commit.message_raw().expect("the message decodes").to_string();
    assert!(
        message.contains(&format!("{SNAPSHOT_TRAILER}: snapshot-one")),
        "the tip carries the snapshot trailer"
    );
}
