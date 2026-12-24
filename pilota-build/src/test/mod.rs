#![cfg(test)]

use std::{
    fs::{self, File},
    path::Path,
    process::Command,
};

use tempfile::tempdir;

use crate::{IdlService, plugin::SerdePlugin};

fn diff_file(old: impl AsRef<Path>, new: impl AsRef<Path>) {
    let old_content =
        unsafe { String::from_utf8_unchecked(std::fs::read(old).unwrap()) }.replace("\r", "");

    let new_content =
        unsafe { String::from_utf8_unchecked(std::fs::read(new).unwrap()) }.replace("\r", "");
    let patch = diffy::create_patch(&old_content, &new_content);
    if !patch.hunks().is_empty() {
        panic!("\n{}\n", patch)
    }
}

fn diff_dir(old: impl AsRef<Path>, new: impl AsRef<Path>) {
    let old_files: Vec<_> = fs::read_dir(old.as_ref())
        .unwrap()
        .map(|res| res.unwrap().path())
        .collect();
    let new_files: Vec<_> = fs::read_dir(new.as_ref())
        .unwrap()
        .map(|res| res.unwrap().path())
        .collect();

    if old_files.len() != new_files.len() {
        panic!(
            "Number of files are different between {} and {}: {} vs {}",
            old.as_ref().to_str().unwrap(),
            new.as_ref().to_str().unwrap(),
            old_files.len(),
            new_files.len()
        );
    }

    for old_file in old_files {
        let file_name = old_file.file_name().unwrap();
        let corresponding_new_file = new.as_ref().join(file_name);
        if !corresponding_new_file.exists() {
            panic!("File {:?} does not exist in the new directory", file_name);
        }

        if old_file.is_file() && corresponding_new_file.is_file() {
            diff_file(old_file, corresponding_new_file);
        } else if !old_file.is_file() && !corresponding_new_file.is_file() {
            diff_dir(old_file, corresponding_new_file)
        } else {
            panic!(
                "{} and {} are not both files or directories",
                old_file.to_str().unwrap(),
                corresponding_new_file.to_str().unwrap()
            );
        }
    }
}

fn check_cargo_build(target: impl AsRef<Path>) {
    let tmp_dir = tempdir().unwrap();
    let tmp_target = tmp_dir.path().join(target.as_ref().file_name().unwrap());

    fn copy_dir_recursively(src: impl AsRef<Path>, dst: impl AsRef<Path>) -> std::io::Result<()> {
        fs::create_dir_all(&dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            let path = entry.path();
            let dst_path = dst.as_ref().join(entry.file_name());
            if path.is_dir() {
                copy_dir_recursively(path, dst_path)?;
            } else {
                fs::copy(path, dst_path)?;
            }
        }
        Ok(())
    }

    // `cargo build` produces the `target` directory and the `Cargo.lock` file
    // To not pollute the test data, copy the directory to a temporary one
    copy_dir_recursively(&target, &tmp_target).unwrap();

    println!("Running cargo build in {}", tmp_target.display());

    let result = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
        .current_dir(&tmp_target)
        .arg("build")
        .output();

    match result {
        Ok(status) => {
            if !status.status.success() {
                eprintln!("{}", String::from_utf8_lossy(&status.stderr));
                panic!(
                    "cargo build returned non-zero exit code for {}. See above for more details",
                    tmp_target.display()
                );
            }
        }
        Err(_) => {
            panic!("cargo build failed for {}", tmp_target.display());
        }
    }
}

fn test_pb(source: impl AsRef<Path>, target: impl AsRef<Path>) {
    test_with_builder(source, target, |source, target| {
        crate::Builder::pb()
            .ignore_unused(false)
            .include_dirs(vec![source.parent().unwrap().to_path_buf()])
            .compile_with_config(
                vec![IdlService::from_path(source.to_path_buf())],
                crate::Output::File(target.into()),
            )
    });
}

fn test_pb_with_descriptor(source: impl AsRef<Path>, target: impl AsRef<Path>) {
    test_with_builder(source, target, |source, target| {
        crate::Builder::pb()
            .ignore_unused(false)
            .include_dirs(vec![source.parent().unwrap().to_path_buf()])
            .with_descriptor(true)
            .compile_with_config(
                vec![IdlService::from_path(source.to_path_buf())],
                crate::Output::File(target.into()),
            )
    });
}

fn test_pb_with_split(
    source: impl AsRef<Path>,
    target: impl AsRef<Path>,
    gen_dir: impl AsRef<Path>,
) {
    test_with_split_builder(source, target, gen_dir, |source, target| {
        crate::Builder::pb()
            .ignore_unused(false)
            .split_generated_files(true)
            .include_dirs(vec![source.parent().unwrap().to_path_buf()])
            .compile_with_config(
                vec![IdlService::from_path(source.to_path_buf())],
                crate::Output::File(target.into()),
            )
    });
}

fn test_with_builder<F: FnOnce(&Path, &Path)>(
    source: impl AsRef<Path>,
    target: impl AsRef<Path>,
    f: F,
) {
    if std::env::var("UPDATE_TEST_DATA").as_deref() == Ok("1") {
        f(source.as_ref(), target.as_ref());
    } else {
        let dir = tempdir().unwrap();
        let path = dir.path().join(format!(
            "{}.rs",
            target
                .as_ref()
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap()
        ));
        println!("{path:?}");

        f(source.as_ref(), &path);
        diff_file(target, path);
    }
}

fn test_with_builder_workspace<F: FnOnce(&Path, &Path)>(
    source: impl AsRef<Path>,
    target: impl AsRef<Path>,
    f: F,
) {
    if std::env::var("UPDATE_TEST_DATA").as_deref() == Ok("1") {
        fs::remove_dir_all(&target).unwrap();
        fs::create_dir_all(&target).unwrap();
        let cargo_toml_path = target.as_ref().join("Cargo.toml");
        File::create(cargo_toml_path).unwrap();

        f(source.as_ref(), target.as_ref());

        check_cargo_build(target)
    } else {
        let dir = tempdir().unwrap();
        let path = dir.path().join(
            target
                .as_ref()
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap(),
        );
        let mut base_dir_tmp = path.clone();
        base_dir_tmp.pop();
        base_dir_tmp.push(path.file_stem().unwrap());
        println!("{path:?}");

        fs::create_dir_all(&path).unwrap();
        let cargo_toml_path = path.join("Cargo.toml");
        File::create(cargo_toml_path).unwrap();

        f(source.as_ref(), &path);
        diff_dir(&target, &base_dir_tmp);

        check_cargo_build(target)
    }
}

fn test_with_split_builder<F: FnOnce(&Path, &Path)>(
    source: impl AsRef<Path>,
    target: impl AsRef<Path>,
    gen_dir: impl AsRef<Path>,
    f: F,
) {
    if std::env::var("UPDATE_TEST_DATA").as_deref() == Ok("1") {
        f(source.as_ref(), target.as_ref());
    } else {
        let dir = tempdir().unwrap();
        let path = dir.path().join(
            target
                .as_ref()
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap(),
        );
        let mut base_dir_tmp = path.clone();
        base_dir_tmp.pop();
        base_dir_tmp.push(path.file_stem().unwrap());
        println!("{path:?}");

        f(source.as_ref(), &path);
        diff_file(target, path);

        diff_dir(gen_dir, base_dir_tmp);
    }
}

fn test_thrift(source: impl AsRef<Path>, target: impl AsRef<Path>) {
    test_with_builder(source, target, |source, target| {
        crate::Builder::thrift()
            .with_comments(true)
            .ignore_unused(false)
            .compile_with_config(
                vec![IdlService::from_path(source.to_owned())],
                crate::Output::File(target.into()),
            )
    });
}

fn test_thrift_with_field_mask(source: impl AsRef<Path>, target: impl AsRef<Path>) {
    test_with_builder(source, target, |source, target| {
        crate::Builder::thrift()
            .with_comments(true)
            .with_field_mask(true)
            .ignore_unused(false)
            .compile_with_config(
                vec![IdlService::from_path(source.to_owned())],
                crate::Output::File(target.into()),
            )
    })
}

fn test_thrift_workspace(
    input_dir: impl AsRef<Path>,
    output_dir: impl AsRef<Path>,
    service_names: Vec<&str>,
) {
    let services: Vec<IdlService> = service_names
        .iter()
        .map(|name| IdlService::from_path(input_dir.as_ref().join(format!("{}.thrift", name))))
        .collect();
    test_with_builder_workspace(input_dir, output_dir, |_, target| {
        crate::Builder::thrift()
            .with_comments(true)
            .ignore_unused(false)
            .compile_with_config(services, crate::Output::Workspace(target.into()));
    });
}

fn test_thrift_workspace_with_split(
    input_dir: impl AsRef<Path>,
    output_dir: impl AsRef<Path>,
    service_names: Vec<&str>,
) {
    let services: Vec<IdlService> = service_names
        .iter()
        .map(|name| IdlService::from_path(input_dir.as_ref().join(format!("{}.thrift", name))))
        .collect();
    test_with_builder_workspace(input_dir, output_dir, |_, target| {
        crate::Builder::thrift()
            .with_comments(true)
            .ignore_unused(false)
            .split_generated_files(true)
            .compile_with_config(services, crate::Output::Workspace(target.into()))
    });
}

fn test_thrift_with_split(
    source: impl AsRef<Path>,
    target: impl AsRef<Path>,
    gen_dir: impl AsRef<Path>,
) {
    test_with_split_builder(source, target, gen_dir, |source, target| {
        crate::Builder::thrift()
            .with_comments(true)
            .ignore_unused(false)
            .split_generated_files(true)
            .compile_with_config(
                vec![IdlService::from_path(source.to_owned())],
                crate::Output::File(target.into()),
            )
    });
}

fn test_plugin_thrift(source: impl AsRef<Path>, target: impl AsRef<Path>) {
    test_with_builder(source, target, |source, target| {
        crate::Builder::thrift()
            .ignore_unused(false)
            .plugin(SerdePlugin)
            .compile_with_config(
                vec![IdlService::from_path(source.to_path_buf())],
                crate::Output::File(target.into()),
            )
    });
}

fn test_plugin_preserve_idl_names_thrift(source: impl AsRef<Path>, target: impl AsRef<Path>) {
    test_with_builder(source, target, |source, target| {
        crate::Builder::thrift()
            .ignore_unused(false)
            .plugin(SerdePlugin.preserve_idl_field_names(true))
            .compile_with_config(
                vec![IdlService::from_path(source.to_path_buf())],
                crate::Output::File(target.into()),
            )
    });
}

fn test_plugin_preserve_idl_names_pb(source: impl AsRef<Path>, target: impl AsRef<Path>) {
    test_with_builder(source, target, |source, target| {
        crate::Builder::pb()
            // The IDL imports `pilota.proto` for the option extensions, which
            // transitively pulls in `descriptor.proto`. Keeping unused items
            // would generate all of it, burying the cases under test, so touch
            // `A` instead: it is the only root here, as there is no service.
            .ignore_unused(true)
            .touch([(source.to_path_buf(), vec!["A"])])
            .plugin(SerdePlugin.preserve_idl_field_names(true))
            .include_dirs(vec![source.parent().unwrap().to_path_buf()])
            .compile_with_config(
                vec![IdlService::from_path(source.to_path_buf())],
                crate::Output::File(target.into()),
            )
    });
}

fn test_plugin_pb(source: impl AsRef<Path>, target: impl AsRef<Path>) {
    test_with_builder(source, target, |source, target| {
        crate::Builder::pb()
            .ignore_unused(false)
            .plugin(SerdePlugin)
            .include_dirs(vec![source.parent().unwrap().to_path_buf()])
            .compile_with_config(
                vec![IdlService::from_path(source.to_path_buf())],
                crate::Output::File(target.into()),
            )
    });
}

#[test]
fn test_thrift_gen() {
    let test_data_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("test_data")
        .join("thrift");

    test_data_dir.read_dir().unwrap().for_each(|f| {
        let f = f.unwrap();

        let path = f.path();

        if let Some(ext) = path.extension() {
            if ext == "thrift" {
                let mut rs_path = path.clone();
                rs_path.set_extension("rs");
                test_thrift(path, rs_path);
            }
        }
    });
}

#[test]
fn test_thrift_gen_with_field_mask() {
    let test_data_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("test_data")
        .join("thrift_with_field_mask");

    test_data_dir.read_dir().unwrap().for_each(|f| {
        let f = f.unwrap();

        let path = f.path();

        if let Some(ext) = path.extension() {
            if ext == "thrift" {
                let mut rs_path = path.clone();
                rs_path.set_extension("rs");
                test_thrift_with_field_mask(path, rs_path);
            }
        }
    });
}

#[test]
fn test_thrift_workspace_gen() {
    let test_data_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("test_data")
        .join("thrift_workspace");

    let input_dir = test_data_dir.join("input");
    let output_dir = test_data_dir.join("output");

    test_thrift_workspace(input_dir, output_dir, vec!["article", "author", "image"]);
}

#[test]
fn test_thrift_workspace_with_split_gen() {
    let test_data_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("test_data")
        .join("thrift_workspace_with_split");

    let input_dir = test_data_dir.join("input");
    let output_dir = test_data_dir.join("output");

    test_thrift_workspace_with_split(input_dir, output_dir, vec!["article", "author", "image"]);
}

#[test]
fn test_thrift_gen_with_split() {
    let test_data_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("test_data")
        .join("thrift_with_split");

    test_data_dir.read_dir().unwrap().for_each(|f| {
        let f = f.unwrap();

        let path = f.path();

        if let Some(ext) = path.extension() {
            if ext == "thrift" {
                let mut rs_path = path.clone();
                rs_path.set_extension("rs");

                let mut gen_dir = path.clone();
                gen_dir.pop();
                gen_dir.push(rs_path.file_stem().unwrap());

                test_thrift_with_split(path, rs_path, gen_dir.as_path());
            }
        }
    });
}

#[test]
fn test_protobuf_gen() {
    let test_data_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("test_data")
        .join("protobuf");

    test_data_dir.read_dir().unwrap().for_each(|f| {
        let f = f.unwrap();

        let path = f.path();

        if let Some(ext) = path.extension() {
            if ext == "proto" {
                let mut rs_path = path.clone();
                rs_path.set_extension("rs");
                test_pb(path, rs_path);
            }
        }
    });
}

#[test]
fn test_protobuf_with_descriptor() {
    let test_data_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("test_data")
        .join("protobuf_with_descriptor");

    test_data_dir.read_dir().unwrap().for_each(|f| {
        let f = f.unwrap();

        let path = f.path();

        if let Some(ext) = path.extension() {
            if ext == "proto" {
                let mut rs_path = path.clone();
                let path_clone = path.clone();
                rs_path.set_extension("rs");
                test_pb_with_descriptor(path_clone, rs_path);
            }
        }
    });
}

#[test]
fn test_protobuf_gen_with_split() {
    let test_data_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("test_data")
        .join("protobuf_with_split");

    test_data_dir.read_dir().unwrap().for_each(|f| {
        let f = f.unwrap();

        let path = f.path();

        if let Some(ext) = path.extension() {
            if ext == "proto" {
                let file_name = path.file_name().unwrap();
                let mut path_clone = path.clone();

                path_clone.pop();
                path_clone.push("pb");
                path_clone.push(file_name);
                path_clone.set_extension("rs");

                let mut gen_dir = path_clone.clone();
                gen_dir.pop();
                gen_dir.push(path_clone.file_stem().unwrap());

                test_pb_with_split(&path, path_clone, gen_dir.as_path());
            }
        }
    });
}

#[test]
fn test_plugin_gen() {
    let test_data_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("test_data")
        .join("plugin");

    test_data_dir.read_dir().unwrap().for_each(|f| {
        let f = f.unwrap();

        let path = f.path();

        if let Some(ext) = path.extension() {
            if ext == "thrift" {
                let mut rs_path = path.clone();
                rs_path.set_extension("rs");
                test_plugin_thrift(path, rs_path);
            } else if ext == "proto" {
                let mut rs_path = path.clone();
                rs_path.set_extension("rs");
                test_plugin_pb(path, rs_path);
            }
        }
    });
}

#[test]
fn test_serde_preserve_idl_names_gen() {
    let file_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("test_data")
        .join("plugin_preserve_idl_names")
        .join("serde_preserve_idl_names.thrift");

    let mut out_path = file_path.clone();
    out_path.set_extension("rs");

    test_plugin_preserve_idl_names_thrift(file_path, out_path);
}

/// Annotation keys configured for passthrough reach plugins as
/// `PassthroughAnnotations` — on fields, enum variants (including the ones
/// lowered from `throws`), and service items — and a rename a plugin derives
/// from one composes with `SerdePlugin`'s fallback through
/// `rename_unless_renamed`.
#[test]
fn test_annotation_passthrough_gen() {
    /// Interprets the passed-through `test.rename` annotation, the way an
    /// application-side plugin would.
    struct RenameFromAnnotation {
        /// `(node, value)` pairs seen on service items, which have no serde
        /// output in the snapshot to assert on.
        seen: std::sync::Arc<std::sync::Mutex<Vec<(String, String)>>>,
    }

    impl crate::Plugin for RenameFromAnnotation {
        fn on_item(
            &mut self,
            cx: &crate::Context,
            def_id: crate::DefId,
            item: std::sync::Arc<crate::rir::Item>,
        ) {
            if let crate::rir::Item::Service(s) = &*item {
                if let Some(name) = cx.node_tags(def_id).and_then(|tags| {
                    tags.get::<crate::tags::PassthroughAnnotations>()
                        .and_then(|anns| anns.get("test.rename").cloned())
                }) {
                    self.seen
                        .lock()
                        .unwrap()
                        .push((s.name.raw_str().into(), name.to_string()));
                }
            }
            crate::plugin::walk_item(self, cx, def_id, item)
        }

        fn on_field(
            &mut self,
            cx: &crate::Context,
            def_id: crate::DefId,
            f: std::sync::Arc<crate::rir::Field>,
        ) {
            let Some(name) = cx.tags(f.tags_id).and_then(|tags| {
                tags.get::<crate::tags::PassthroughAnnotations>()
                    .and_then(|anns| anns.get("test.rename").cloned())
            }) else {
                return;
            };
            // The explicit serde attribute is added by SerdePlugin, which
            // runs after this plugin, so pass it along for the precedence
            // check.
            let idl_attr = cx
                .tags(f.tags_id)
                .and_then(|tags| tags.get::<crate::tags::SerdeAttribute>().cloned())
                .map(|attribute| attribute.0.replace('\\', ""));
            crate::plugin::rename_unless_renamed(cx, def_id, &name, idl_attr.as_deref());
        }

        fn on_variant(
            &mut self,
            cx: &crate::Context,
            def_id: crate::DefId,
            variant: std::sync::Arc<crate::rir::EnumVariant>,
        ) {
            let Some(name) = cx.node_tags(variant.did).and_then(|tags| {
                tags.get::<crate::tags::PassthroughAnnotations>()
                    .and_then(|anns| anns.get("test.rename").cloned())
            }) else {
                return;
            };
            crate::plugin::rename_unless_renamed(cx, def_id, &name, None);
        }
    }

    let file_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("test_data")
        .join("plugin_passthrough")
        .join("passthrough.thrift");

    let mut out_path = file_path.clone();
    out_path.set_extension("rs");

    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen_in_plugin = seen.clone();

    test_with_builder(file_path, out_path, |source, target| {
        crate::Builder::thrift()
            .ignore_unused(false)
            .pass_through_annotations(["test.rename"])
            .plugin(RenameFromAnnotation {
                seen: seen_in_plugin,
            })
            .plugin(
                SerdePlugin
                    .preserve_idl_field_names(true)
                    .defer_to_plugin_renames(true),
            )
            .compile_with_config(
                vec![IdlService::from_path(source.to_path_buf())],
                crate::Output::File(target.into()),
            )
    });

    assert_eq!(
        *seen.lock().unwrap(),
        [("KeptService".to_string(), "svc".to_string())]
    );
}

#[test]
fn test_serde_preserve_idl_names_pb_gen() {
    let file_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("test_data")
        .join("plugin_preserve_idl_names")
        .join("serde_preserve_idl_names_pb.proto");

    let mut out_path = file_path.clone();
    out_path.set_extension("rs");

    test_plugin_preserve_idl_names_pb(file_path, out_path);
}

#[test]
fn test_touch() {
    let file_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("test_data")
        .join("must_gen_items.thrift");

    let mut out_path = file_path.clone();
    out_path.set_extension("rs");

    test_with_builder(file_path, out_path, |source, target| {
        crate::Builder::thrift()
            .touch([(source.into(), vec!["A"])])
            .compile_with_config(
                vec![IdlService::from_path(source.to_path_buf())],
                crate::Output::File(target.into()),
            )
    });
}

#[test]
fn test_unknown_fields() {
    let file_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("test_data")
        .join("unknown_fields.thrift");

    let mut out_path = file_path.clone();
    out_path.set_extension("rs");

    test_with_builder(file_path, out_path, |source, target| {
        crate::Builder::thrift()
            .ignore_unused(false)
            .keep_unknown_fields([source.into()])
            .plugin(SerdePlugin)
            .compile_with_config(
                vec![IdlService::from_path(source.to_path_buf())],
                crate::Output::File(target.into()),
            )
    });

    // new pb
    let file_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("test_data")
        .join("unknown_fields_pb.proto");

    let mut out_path = file_path.clone();
    out_path.set_file_name("unknown_fields_pb.rs");

    test_with_builder(file_path, out_path, |source, target| {
        crate::Builder::pb()
            .ignore_unused(false)
            .keep_unknown_fields([source.into()])
            .include_dirs(vec![source.parent().unwrap().to_path_buf()])
            .plugin(SerdePlugin)
            .compile_with_config(
                vec![IdlService::from_path(source.to_path_buf())],
                crate::Output::File(target.into()),
            )
    });
}

#[test]
#[should_panic(expected = "duplicate ID `1` in struct `User`")]
fn test_duplicate_field_id() {
    let file_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("test_data")
        .join("duplicate_field_id.thrift");

    let mut out_path = file_path.clone();
    out_path.set_extension("rs");

    crate::Builder::thrift()
        .touch([(file_path.clone().into(), vec!["User"])])
        .compile_with_config(
            vec![IdlService::from_path(file_path)],
            crate::Output::File(out_path),
        );
}

mod tests {

    // use self::decode_error::decode_error::A;

    // include!("../../test_data/thrift/decode_error.rs");

    // #[test]
    // fn test_decode_error() {
    //     let mut data = BytesMut::from(&[
    //         12_u8, 0, 1, 12, 0, 1, 11, 0, 1, 0, 0, 0, 10, 104, 101, 108, 108,
    // 111, 32, 119, 111,         114, 108, 100, 0, 0, 0,
    //     ] as &[u8])
    //     .freeze();

    //     let err = A::decode(&mut TBinaryProtocol::new(&mut data,
    // false)).unwrap_err();

    //     assert_eq!(
    //         err.to_string(),
    //         "Protocol(ProtocolException { kind: InvalidData, message:
    // \"decode struct `A` field(#1) failed, caused by: decode struct `B`
    // field(#1) failed, caused by: invalid ttype 100\" })"     )
    // }
}

#[test]
fn test_pb_options() {
    let file_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("test_data")
        .join("custom_options.proto");

    let mut out_path = file_path.clone();
    out_path.set_extension("rs");

    test_with_builder(file_path, out_path, |source, target| {
        crate::Builder::pb()
            .ignore_unused(true)
            .with_descriptor(true)
            .include_dirs(vec![source.parent().unwrap().to_path_buf()])
            .compile_with_config(
                vec![IdlService::from_path(source.to_path_buf())],
                crate::Output::File(target.into()),
            );
    });
}

/// The values of the custom options can be read during codegen.
#[test]
fn test_pb_option_values() {
    use pilota::pb::{
        UnknownValueRef,
        extension::{OptionValueExtractor, StrOptionValueExtractor, UInt32OptionValueExtractor},
    };

    use crate::middle::ext::pb::{ExtendeeIndex, ExtendeeKind};

    const IDL: &str = r#"
syntax = "proto3";
package option_values;

import "google/protobuf/descriptor.proto";

message Route {
  string path = 1;
  int32 version = 2;
}

extend google.protobuf.ServiceOptions {
  optional uint32 service_option_id = 10001;
  repeated string labels = 10002;
  optional Route route = 10003;
}

extend google.protobuf.MethodOptions {
  optional uint32 method_option_id = 10001;
}

message RegisterRequest {}
message RegisterResponse {}

service UserRegisterDB {
  option (service_option_id) = 0x10016f;
  option (labels) = "first";
  option (labels) = "second";
  option (route).path = "/r";
  option (route).version = 2;

  rpc Register(RegisterRequest) returns (RegisterResponse) {
    option (method_option_id) = 0x1;
  }
  rpc Unregister(RegisterRequest) returns (RegisterResponse);
}
"#;

    struct CheckOptionValues {
        checked: std::sync::Arc<std::sync::atomic::AtomicBool>,
    }

    impl crate::Plugin for CheckOptionValues {
        fn on_item(
            &mut self,
            cx: &crate::Context,
            def_id: crate::DefId,
            item: std::sync::Arc<crate::rir::Item>,
        ) {
            if let crate::rir::Item::Service(s) = &*item {
                let index = |extendee_kind, tag_id| ExtendeeIndex {
                    extendee_kind,
                    tag_id,
                };
                let uint32 = |v| UInt32OptionValueExtractor::get_from_unknown(v).unwrap();
                let string = |v| StrOptionValueExtractor::get_from_unknown(v).unwrap();

                let options = &s.item_exts.unwrap_as_pb().used_options;
                let id = index(ExtendeeKind::Service, 10001);
                assert_eq!(options.get(&id).map(uint32), Some(0x10016f));

                let labels = index(ExtendeeKind::Service, 10002);
                assert_eq!(options.get(&labels).map(string), Some("second".into()));
                let labels: Vec<_> = options.get_all(&labels).into_iter().map(string).collect();
                assert_eq!(labels, ["first", "second"]);

                // each value holds the field that was set
                assert_eq!(
                    options.get_all(&index(ExtendeeKind::Service, 10003)),
                    [
                        UnknownValueRef::LengthDelimited(b"\x0a\x02/r"),
                        UnknownValueRef::LengthDelimited(b"\x10\x02"),
                    ]
                );

                // neither an unused option, nor one of another kind with the
                // same tag id
                assert!(options.get(&index(ExtendeeKind::Service, 10004)).is_none());
                assert!(options.get(&index(ExtendeeKind::Method, 10001)).is_none());

                let id = index(ExtendeeKind::Method, 10001);
                let ids: Vec<_> = s
                    .methods
                    .iter()
                    .map(|m| {
                        let options = &m.item_exts.unwrap_as_pb().used_options;
                        options.get(&id).map(uint32)
                    })
                    .collect();
                assert_eq!(ids, [Some(0x1), None]);

                self.checked
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            }
            crate::plugin::walk_item(self, cx, def_id, item)
        }
    }

    let dir = tempdir().unwrap();
    let idl_path = dir.path().join("option_values.proto");
    fs::write(&idl_path, IDL).unwrap();

    let checked = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    crate::Builder::pb()
        .include_dirs(vec![dir.path().to_path_buf()])
        .plugin(CheckOptionValues {
            checked: checked.clone(),
        })
        .compile_with_config(
            vec![IdlService::from_path(idl_path)],
            crate::Output::File(dir.path().join("option_values.rs")),
        );
    assert!(checked.load(std::sync::atomic::Ordering::Relaxed));
}

#[test]
fn test_pb_no_service() {
    let file_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("test_data")
        .join("protobuf")
        .join("no_service.proto");

    let mut out_path = file_path.clone();
    out_path.set_extension("rs");

    test_with_builder(file_path, out_path, |source, target| {
        crate::Builder::pb()
            .include_dirs(vec![source.parent().unwrap().to_path_buf()])
            .touch_files(vec![source.to_path_buf()])
            .compile_with_config(
                vec![IdlService::from_path(source.to_path_buf())],
                crate::Output::File(target.into()),
            );
    });
}

#[test]
fn test_thrift_no_service() {
    let file_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("test_data")
        .join("thrift")
        .join("no_service.thrift");

    let mut out_path = file_path.clone();
    out_path.set_extension("rs");

    test_with_builder(file_path, out_path, |source, target| {
        crate::Builder::thrift()
            .with_comments(true)
            .touch_files(vec![source.to_path_buf()])
            .compile_with_config(
                vec![IdlService::from_path(source.to_path_buf())],
                crate::Output::File(target.into()),
            );
    });
}

mod enum_key_map_tests;
