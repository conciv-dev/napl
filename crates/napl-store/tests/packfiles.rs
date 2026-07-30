//! Packed objects and the repack operation, over a real store root.
//!
//! Every case here drives `store_io`'s public surface against real bytes on a
//! real filesystem, because a pack is a claim about what is on disk: what the
//! pack file holds, what its index derives, what survives a repack, and what a
//! reader sees at every instant of one.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use napl_store::store_hash::ObjectKind;
use napl_store::store_io::{
    build_pack, load_pack_index, loose_object_names, pack_index_bytes, pack_index_of, pack_name,
    pack_names, packed_object_names, plan_repack, read_object, repack, verify_packs,
};

struct Scratch {
    root: PathBuf,
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn scratch(label: &str) -> Scratch {
    let root = std::env::temp_dir().join(format!("napl-pack-{}-{label}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("scratch is creatable");
    Scratch { root }
}

/// Publish a handful of blobs and return their names in ascending order.
fn seed(root: &Path, payloads: &[&str]) -> BTreeSet<String> {
    let mut names: BTreeSet<String> = BTreeSet::new();
    for (index, payload) in payloads.iter().enumerate() {
        let name = napl_store::store_io::publish_object(
            root,
            ObjectKind::Blob,
            payload.as_bytes(),
            &format!("tok-{index}"),
        )
        .expect("publication succeeds");
        names.insert(name);
    }
    names
}

fn pack_file(root: &Path, name: &str) -> Vec<u8> {
    std::fs::read(
        root.join("objects")
            .join("pack")
            .join(format!("pack-{name}.naplpack")),
    )
    .expect("the pack file is readable")
}

fn index_path(root: &Path, name: &str) -> PathBuf {
    root.join("objects")
        .join("pack")
        .join(format!("pack-{name}.idx"))
}

#[test]
fn a_repacked_store_answers_every_reachable_object_identically_to_before() {
    let scratch = scratch("parity");
    let root = &scratch.root;
    let names = seed(root, &["alpha\n", "beta\n", "gamma\n", "delta\n"]);

    let before: BTreeMap<String, Vec<u8>> = names
        .iter()
        .map(|name| {
            (
                name.clone(),
                read_object(root, name).unwrap().expect("present before"),
            )
        })
        .collect();

    let outcome = repack(root, &names, "tok-repack").expect("the repack succeeds");
    assert_eq!(outcome.objects_packed, names.len());
    assert!(outcome.pack.is_some());

    let after: BTreeMap<String, Vec<u8>> = names
        .iter()
        .map(|name| {
            (
                name.clone(),
                read_object(root, name).unwrap().expect("present after"),
            )
        })
        .collect();
    assert_eq!(before, after, "every reachable object answers identically");
    assert_eq!(loose_object_names(root).unwrap().len(), 0, "no loose files remain");
    assert_eq!(pack_names(root).unwrap().len(), 1, "one pack holds the world");
}

#[test]
fn two_repacks_over_the_same_object_set_produce_byte_identical_packs() {
    let first = scratch("determinism-a");
    let second = scratch("determinism-b");
    let payloads = ["one\n", "two\n", "three\n"];
    let left = seed(&first.root, &payloads);
    let right = seed(&second.root, &payloads);
    assert_eq!(left, right, "the same payloads name the same objects");

    let a = repack(&first.root, &left, "tok-a").unwrap().pack.unwrap();
    let b = repack(&second.root, &right, "tok-b").unwrap().pack.unwrap();

    assert_eq!(a, b, "the two packs carry the same self-address");
    assert_eq!(
        pack_file(&first.root, &a),
        pack_file(&second.root, &b),
        "the two packs are byte-identical"
    );
    assert_eq!(
        std::fs::read(index_path(&first.root, &a)).unwrap(),
        std::fs::read(index_path(&second.root, &b)).unwrap(),
        "so are their indexes"
    );
}

#[test]
fn a_reader_mid_repack_finds_every_object_loose_or_packed_never_absent() {
    let scratch = scratch("race");
    let root = &scratch.root;
    let names = seed(root, &["red\n", "green\n", "blue\n"]);

    // The instant after the pack and its index are linked in and before a single
    // loose file is removed: every object is present twice, and that duplication
    // is health, not damage.
    let members: BTreeMap<String, Vec<u8>> = names
        .iter()
        .map(|name| (name.clone(), read_object(root, name).unwrap().unwrap()))
        .collect();
    let (bytes, index) = build_pack(&members);
    let name = pack_name(&bytes);
    let dir = root.join("objects").join("pack");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("pack-{name}.naplpack")), &bytes).unwrap();
    std::fs::write(index_path(root, &name), pack_index_bytes(&index)).unwrap();

    for object in &names {
        assert_eq!(
            read_object(root, object).unwrap().as_ref(),
            members.get(object),
            "every object is readable mid-repack"
        );
    }
    assert_eq!(loose_object_names(root).unwrap(), names, "the loose copies are still there");
    assert_eq!(packed_object_names(root).unwrap(), names, "and so are the packed ones");
    assert_eq!(
        verify_packs(root).unwrap(),
        Vec::new(),
        "duplication is tolerated, never a finding"
    );
}

#[test]
fn a_corrupt_or_missing_index_is_regenerated_from_its_pack() {
    let scratch = scratch("index-corrupt");
    let root = &scratch.root;
    let names = seed(root, &["alpha\n", "beta\n"]);
    let pack = repack(root, &names, "tok-repack").unwrap().pack.unwrap();
    let derived = pack_index_of(&pack_file(root, &pack)).unwrap();

    std::fs::write(index_path(root, &pack), b"{ this is not an index").unwrap();
    assert_eq!(
        load_pack_index(root, &pack).unwrap(),
        derived,
        "a corrupt index is regenerated from the pack"
    );
    for object in &names {
        assert!(read_object(root, object).unwrap().is_some(), "reads still succeed");
    }

    std::fs::remove_file(index_path(root, &pack)).unwrap();
    assert_eq!(
        load_pack_index(root, &pack).unwrap(),
        derived,
        "a missing index is regenerated from the pack"
    );
    assert_eq!(
        packed_object_names(root).unwrap(),
        names,
        "no object was lost with the index"
    );
}

#[test]
fn fsck_verifies_pack_and_index_and_counts_packed_objects_present() {
    let scratch = scratch("fsck-packed");
    let root = &scratch.root;
    let names = seed(root, &["alpha\n", "beta\n", "gamma\n"]);
    let pack = repack(root, &names, "tok-repack").unwrap().pack.unwrap();

    assert_eq!(verify_packs(root).unwrap(), Vec::new(), "a healthy store reports nothing");
    assert_eq!(packed_object_names(root).unwrap(), names, "packed objects are present");
    assert_eq!(
        pack_name(&pack_file(root, &pack)),
        pack,
        "the pack's bytes hash to the name it is filed under"
    );

    let mut damaged = pack_file(root, &pack);
    let last = damaged.len() - 1;
    damaged[last] ^= 0xff;
    std::fs::write(
        root.join("objects")
            .join("pack")
            .join(format!("pack-{pack}.naplpack")),
        &damaged,
    )
    .unwrap();
    assert!(
        !verify_packs(root).unwrap().is_empty(),
        "a pack whose bytes no longer hash to its name is reported loudly"
    );
}

#[test]
fn unreachable_objects_are_not_packed_and_are_removed_by_repack() {
    let scratch = scratch("sweeps");
    let root = &scratch.root;
    let all = seed(root, &["keep-one\n", "keep-two\n", "litter\n"]);
    let litter = read_object(root, all.iter().next().unwrap()).unwrap();
    assert!(litter.is_some());

    let unreachable = napl_store::store_hash::object_name(ObjectKind::Blob, b"litter\n");
    let reachable: BTreeSet<String> = all
        .iter()
        .filter(|name| **name != unreachable)
        .cloned()
        .collect();

    let planned = plan_repack(root, &reachable).unwrap();
    let outcome = repack(root, &reachable, "tok-repack").unwrap();
    assert_eq!(planned.pack, outcome.pack, "the dry plan named the pack it would write");
    assert_eq!(planned.objects_packed, outcome.objects_packed);

    assert_eq!(outcome.objects_packed, reachable.len());
    assert_eq!(packed_object_names(root).unwrap(), reachable, "only the reachable is packed");
    assert_eq!(loose_object_names(root).unwrap().len(), 0, "no loose litter survives");
    assert!(
        read_object(root, &unreachable).unwrap().is_none(),
        "the unreachable object is gone"
    );
    for object in &reachable {
        assert!(read_object(root, object).unwrap().is_some(), "the reachable is kept");
    }
}
