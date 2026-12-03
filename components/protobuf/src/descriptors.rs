//! Where a message's descriptors come from (ADR 0123 decisions 2 and 4): the schemas an interaction
//! recorded, when a request carries them, else the `.proto` files under the directories the
//! component was granted, compiled here with `protox`. A message is looked up by its full name.

use prost::Message as _;
use prost_reflect::{DescriptorPool, FileDescriptor, MessageDescriptor};
use prost_types::{FileDescriptorProto, FileDescriptorSet};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The descriptors one call reads with, and where they came from.
pub struct Descriptors {
  pub pool: DescriptorPool,
  /// Whether they came from the grant, so a `compile` answers what it read with for the interaction to
  /// record. Descriptors the interaction recorded are not answered again.
  pub from_grant: bool,
}

/// The descriptors in recorded `schemas`, each an encoded `FileDescriptorSet`.
pub fn from_schemas(schemas: &[Vec<u8>]) -> Result<Descriptors, String> {
  let mut pool = DescriptorPool::new();
  for schema in schemas {
    pool
      .decode_file_descriptor_set(schema.as_slice())
      .map_err(|err| format!("a recorded schema is not a descriptor set this component reads: {err}"))?;
  }
  Ok(Descriptors {
    pool,
    from_grant: false,
  })
}

/// The descriptors compiled from every `.proto` file under `roots`, each root an import path.
pub fn from_roots(roots: &[PathBuf]) -> Result<Descriptors, String> {
  if roots.is_empty() {
    return Err(
      "no descriptors to read with: the interaction recorded none, and the component was granted no \
       directory of .proto files"
        .to_string(),
    );
  }
  let mut files = BTreeSet::new();
  for root in roots {
    proto_files(root, Path::new(""), &mut files)
      .map_err(|err| format!("reading the granted directory '{}': {err}", root.display()))?;
  }
  if files.is_empty() {
    let roots: Vec<String> = roots.iter().map(|root| format!("'{}'", root.display())).collect();
    return Err(format!("no .proto file under the granted {}", roots.join(", ")));
  }
  let pool = compile(roots, files)?;
  Ok(Descriptors {
    pool,
    from_grant: true,
  })
}

/// `files`, named relative to the import paths `roots`, compiled into one pool.
pub fn compile(
  roots: &[PathBuf],
  files: impl IntoIterator<Item = PathBuf>,
) -> Result<DescriptorPool, String> {
  let mut compiler = protox::Compiler::new(roots).map_err(|err| err.to_string())?;
  compiler.include_imports(true).include_source_info(false);
  for file in files {
    compiler
      .open_file(&file)
      .map_err(|err| format!("compiling '{}': {err}", file.display()))?;
  }
  Ok(compiler.descriptor_pool())
}

/// Every `.proto` file under `root`, by its path relative to it, `/`-separated whatever the system.
fn proto_files(root: &Path, at: &Path, files: &mut BTreeSet<PathBuf>) -> std::io::Result<()> {
  let mut entries: Vec<_> = std::fs::read_dir(root.join(at))?.collect::<Result<_, _>>()?;
  entries.sort_by_key(|entry| entry.file_name());
  for entry in entries {
    let relative = at.join(entry.file_name());
    let kind = entry.file_type()?;
    if kind.is_dir() {
      proto_files(root, &relative, files)?;
    } else if relative.extension().is_some_and(|extension| extension == "proto") {
      let named: Vec<String> = relative
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect();
      files.insert(PathBuf::from(named.join("/")));
    }
  }
  Ok(())
}

/// The message `name` names, with or without a leading dot.
pub fn message(pool: &DescriptorPool, name: &str) -> Result<MessageDescriptor, String> {
  let full = name.strip_prefix('.').unwrap_or(name);
  pool
    .get_message_by_name(full)
    .ok_or_else(|| format!("no message '.{full}' in the descriptors"))
}

/// What a contract records for `message`: a descriptor set of its file and every file that file
/// imports, dependencies first, without source info, so a comment does not change it.
pub fn schema(message: &MessageDescriptor) -> Vec<u8> {
  let mut seen = BTreeSet::new();
  let mut file = Vec::new();
  collect(&message.parent_file(), &mut seen, &mut file);
  FileDescriptorSet { file }.encode_to_vec()
}

fn collect(descriptor: &FileDescriptor, seen: &mut BTreeSet<String>, files: &mut Vec<FileDescriptorProto>) {
  if !seen.insert(descriptor.name().to_string()) {
    return;
  }
  for dependency in descriptor.dependencies() {
    collect(&dependency, seen, files);
  }
  files.push(FileDescriptorProto {
    source_code_info: None,
    ..descriptor.file_descriptor_proto().clone()
  });
}
