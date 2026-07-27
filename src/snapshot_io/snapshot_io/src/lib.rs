use hash::content_hash;
use snapshot_filter::SnapshotFilter;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use store_hash::{object_name, ObjectKind};
use store_tree::{build_tree, TreeFile, EXEC_MODE, FILE_MODE};

/// Walk `dir` and record each surviving file's content hash, keyed by its
/// absolute path.
pub fn snapshot_hashes(
    dir: &Path,
    filter: &SnapshotFilter,
) -> Result<BTreeMap<String, String>, String> {
    let mut records = BTreeMap::new();
    walk(dir, filter, true, &mut records, &|content| content_hash(content))?;
    Ok(records)
}

/// Walk `dir` and record each surviving file's raw content, keyed by its
/// absolute path.
pub fn snapshot_contents(
    dir: &Path,
    filter: &SnapshotFilter,
) -> Result<BTreeMap<String, String>, String> {
    let mut records = BTreeMap::new();
    walk(dir, filter, true, &mut records, &|content| content.to_string())?;
    Ok(records)
}

/// Observe `dir` as a single content-addressed store tree name, or `None` when
/// no file survives the filter.
pub fn observe_generated_tree(
    dir: &Path,
    filter: &SnapshotFilter,
) -> Result<Option<String>, String> {
    let mut files = Vec::new();
    collect_tree_files(dir, filter, true, "", &mut files)?;
    if files.is_empty() {
        return Ok(None);
    }
    let built = build_tree(&files).map_err(|err| format!("{:?}", err))?;
    Ok(Some(built.root))
}

fn collect_tree_files(
    dir: &Path,
    filter: &SnapshotFilter,
    at_root: bool,
    prefix: &str,
    files: &mut Vec<TreeFile>,
) -> Result<(), String> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return Ok(()),
    };
    for entry in entries {
        let entry = entry.map_err(|err| err.to_string())?;
        let file_type = entry.file_type().map_err(|err| err.to_string())?;
        let name = entry.file_name().to_string_lossy().to_string();
        let path = entry.path();
        let relative = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{}/{}", prefix, name)
        };
        if file_type.is_dir() {
            if !filter.is_excluded_dir(&name) {
                collect_tree_files(&path, filter, false, &relative, files)?;
            }
        } else if file_type.is_file() && !filter.is_excluded_file(&name, at_root) {
            let bytes = fs::read(&path).map_err(|err| err.to_string())?;
            files.push(TreeFile {
                path: relative,
                hash: object_name(ObjectKind::Blob, &bytes),
                mode: observed_mode(&path)?,
            });
        }
    }
    Ok(())
}

#[cfg(unix)]
fn observed_mode(path: &Path) -> Result<u32, String> {
    use std::os::unix::fs::PermissionsExt;
    let metadata = fs::metadata(path).map_err(|err| err.to_string())?;
    if metadata.permissions().mode() & 0o100 != 0 {
        Ok(EXEC_MODE)
    } else {
        Ok(FILE_MODE)
    }
}

#[cfg(not(unix))]
fn observed_mode(_path: &Path) -> Result<u32, String> {
    Ok(FILE_MODE)
}

fn walk(
    dir: &Path,
    filter: &SnapshotFilter,
    at_root: bool,
    records: &mut BTreeMap<String, String>,
    record: &dyn Fn(&str) -> String,
) -> Result<(), String> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return Ok(()),
    };
    for entry in entries {
        let entry = entry.map_err(|err| err.to_string())?;
        let file_type = entry.file_type().map_err(|err| err.to_string())?;
        let name = entry.file_name().to_string_lossy().to_string();
        let path = entry.path();
        if file_type.is_dir() {
            if !filter.is_excluded_dir(&name) {
                walk(&path, filter, false, records, record)?;
            }
        } else if file_type.is_file() && !filter.is_excluded_file(&name, at_root) {
            let content = fs::read_to_string(&path).map_err(|err| err.to_string())?;
            records.insert(path.to_string_lossy().to_string(), record(&content));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use snapshot_filter::make_filter;
    use std::path::PathBuf;
    use std::process;

    struct TmpDir {
        path: PathBuf,
    }

    impl TmpDir {
        fn new(tag: &str) -> TmpDir {
            let mut path = std::env::temp_dir();
            path.push(format!("snapshot_io-{}-{}", process::id(), tag));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            TmpDir { path }
        }

        fn write(&self, rel: &str, content: &str) -> PathBuf {
            let target = self.path.join(rel);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::write(&target, content).unwrap();
            target
        }

        #[cfg(unix)]
        fn write_exec(&self, rel: &str, content: &str) -> PathBuf {
            use std::os::unix::fs::PermissionsExt;
            let target = self.write(rel, content);
            let mut permissions = fs::metadata(&target).unwrap().permissions();
            permissions.set_mode(0o755);
            fs::set_permissions(&target, permissions).unwrap();
            target
        }

        fn key(&self, rel: &str) -> String {
            self.path.join(rel).to_string_lossy().to_string()
        }
    }

    impl Drop for TmpDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn strs(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn excluded_dirs_files_and_suffixes_are_omitted() {
        let dir = TmpDir::new("exclusions");
        dir.write("keep.ts", "keep me");
        dir.write("AGENTS.md", "guidance");
        dir.write("types.d.ts", "declare const x: number;");
        dir.write("node_modules/dep.js", "module.exports = {};");

        let filter = make_filter(
            &strs(&["node_modules"]),
            &strs(&["AGENTS.md"]),
            &[],
            &strs(&[".d.ts"]),
        );
        let snapshot = snapshot_hashes(&dir.path, &filter).unwrap();

        assert_eq!(
            snapshot.keys().cloned().collect::<Vec<String>>(),
            vec![dir.key("keep.ts")]
        );
        assert_eq!(snapshot[&dir.key("keep.ts")], content_hash("keep me"));
    }

    #[test]
    fn root_only_exclusions_keep_nested_namesakes() {
        let dir = TmpDir::new("root-only");
        dir.write("Cargo.toml", "[workspace]");
        dir.write("member/Cargo.toml", "[package]");
        dir.write("member/lib.rs", "pub fn f() {}");

        let filter = make_filter(&[], &[], &strs(&["Cargo.toml"]), &[]);
        let snapshot = snapshot_hashes(&dir.path, &filter).unwrap();

        let mut keys = snapshot.keys().cloned().collect::<Vec<String>>();
        keys.sort();
        assert_eq!(
            keys,
            vec![dir.key("member/Cargo.toml"), dir.key("member/lib.rs")]
        );
    }

    #[test]
    fn content_snapshot_records_raw_content() {
        let dir = TmpDir::new("contents");
        dir.write("a.txt", "alpha");
        dir.write("nested/b.txt", "beta");

        let filter = make_filter(&[], &[], &[], &[]);
        let snapshot = snapshot_contents(&dir.path, &filter).unwrap();

        assert_eq!(snapshot[&dir.key("a.txt")], "alpha");
        assert_eq!(snapshot[&dir.key("nested/b.txt")], "beta");
    }

    #[test]
    fn unreadable_root_yields_no_entries() {
        let dir = TmpDir::new("unreadable");
        let filter = make_filter(&[], &[], &[], &[]);

        let missing = dir.path.join("does-not-exist");
        assert!(snapshot_hashes(&missing, &filter).unwrap().is_empty());
        assert!(snapshot_contents(&missing, &filter).unwrap().is_empty());
    }

    fn tree_file(path: &str, content: &str, mode: u32) -> TreeFile {
        TreeFile {
            path: path.to_string(),
            hash: object_name(ObjectKind::Blob, content.as_bytes()),
            mode,
        }
    }

    #[test]
    fn flat_generated_directory_names_the_built_tree() {
        let dir = TmpDir::new("observe-flat");
        dir.write("lib.rs", "pub fn f() {}");
        dir.write("mod.rs", "pub mod inner;");

        let filter = make_filter(&[], &[], &[], &[]);
        let observed = observe_generated_tree(&dir.path, &filter).unwrap();

        let expected = build_tree(&[
            tree_file("lib.rs", "pub fn f() {}", FILE_MODE),
            tree_file("mod.rs", "pub mod inner;", FILE_MODE),
        ])
        .unwrap();
        assert_eq!(observed, Some(expected.root));
    }

    #[test]
    fn nested_generated_directory_resolves_through_the_built_nested_tree() {
        let dir = TmpDir::new("observe-nested");
        dir.write("Cargo.toml", "[package]");
        dir.write("src/lib.rs", "pub fn g() {}");

        let filter = make_filter(&[], &[], &[], &[]);
        let observed = observe_generated_tree(&dir.path, &filter).unwrap();

        let expected = build_tree(&[
            tree_file("Cargo.toml", "[package]", FILE_MODE),
            tree_file("src/lib.rs", "pub fn g() {}", FILE_MODE),
        ])
        .unwrap();
        assert_eq!(observed, Some(expected.root));
    }

    #[test]
    fn observer_honors_the_exclusion_filter() {
        let dir = TmpDir::new("observe-excluded");
        dir.write("keep.ts", "keep me");
        dir.write("types.d.ts", "declare const x: number;");
        dir.write("node_modules/dep.js", "module.exports = {};");

        let filter = make_filter(&strs(&["node_modules"]), &[], &[], &strs(&[".d.ts"]));
        let observed = observe_generated_tree(&dir.path, &filter).unwrap();

        let expected = build_tree(&[tree_file("keep.ts", "keep me", FILE_MODE)]).unwrap();
        assert_eq!(observed, Some(expected.root));
    }

    #[test]
    fn absent_directory_observes_none() {
        let dir = TmpDir::new("observe-absent");
        let filter = make_filter(&[], &[], &[], &[]);

        let missing = dir.path.join("does-not-exist");
        assert_eq!(observe_generated_tree(&missing, &filter).unwrap(), None);
    }

    #[test]
    fn directory_with_every_file_excluded_observes_none() {
        let dir = TmpDir::new("observe-all-excluded");
        dir.write("types.d.ts", "declare const x: number;");

        let filter = make_filter(&[], &[], &[], &strs(&[".d.ts"]));
        assert_eq!(observe_generated_tree(&dir.path, &filter).unwrap(), None);
    }

    #[cfg(unix)]
    #[test]
    fn executable_file_observes_the_exec_mode_tree() {
        let dir = TmpDir::new("observe-exec");
        dir.write_exec("run.sh", "#!/bin/sh\n");

        let filter = make_filter(&[], &[], &[], &[]);
        let observed = observe_generated_tree(&dir.path, &filter).unwrap();

        let expected = build_tree(&[tree_file("run.sh", "#!/bin/sh\n", EXEC_MODE)]).unwrap();
        assert_eq!(observed, Some(expected.root));
    }

    #[cfg(unix)]
    #[test]
    fn non_executable_file_observes_the_file_mode_tree() {
        let dir = TmpDir::new("observe-non-exec");
        dir.write("run.sh", "#!/bin/sh\n");

        let filter = make_filter(&[], &[], &[], &[]);
        let observed = observe_generated_tree(&dir.path, &filter).unwrap();

        let expected = build_tree(&[tree_file("run.sh", "#!/bin/sh\n", FILE_MODE)]).unwrap();
        assert_eq!(observed, Some(expected.root));
    }

    #[test]
    fn unchanged_directory_observes_the_same_name_twice() {
        let dir = TmpDir::new("observe-stable");
        dir.write("a.rs", "alpha");
        dir.write("nested/b.rs", "beta");
        dir.write("nested/c.rs", "gamma");

        let filter = make_filter(&[], &[], &[], &[]);
        let first = observe_generated_tree(&dir.path, &filter).unwrap();
        let second = observe_generated_tree(&dir.path, &filter).unwrap();

        assert!(first.is_some());
        assert_eq!(first, second);
    }
}
