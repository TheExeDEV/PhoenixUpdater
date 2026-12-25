use crate::contracts::{failure, fileinfo, result};
use crate::{hash, platform};
use crate::settings::{BUFFER_SIZE, UNPACKED_SIZE_LIMIT};
use brotli::Decompressor;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tar::{Archive, Entry};

const FILES_PREFIX: &str = "files/";
const IGNORED_ENTRY: &str = "delta_manifest.json";
const FORBIDDEN_CHARACTERS: &[char] = &['\\', ':', '*', '?', '"', '<', '>', '|'];
const RESERVED_NAMES: &[&str] = &["con", "prn", "aux", "nul"];
const RESERVED_NUMBERED_NAMES: &[&str] = &["com", "lpt"];

fn is_reserved(part: &str) -> bool
{
	let stem: String = part.split('.').next().unwrap_or_default().trim_end().to_lowercase();
	let is_numbered: bool =
		RESERVED_NUMBERED_NAMES.iter().any(|name| stem.strip_prefix(name).is_some_and(|rest| rest.chars().count() == 1));

	RESERVED_NAMES.contains(&stem.as_str()) || is_numbered
}

fn is_part_safe(part: &str) -> bool
{
	!part.is_empty()
		&& !part.ends_with(['.', ' '])
		&& !part.contains(FORBIDDEN_CHARACTERS)
		&& !part.chars().any(char::is_control)
		&& !is_reserved(part)
}

pub fn get_safe_name(path: &str) -> result<&str>
{
	path.strip_prefix(FILES_PREFIX)
		.filter(|name| name.split('/').all(is_part_safe))
		.ok_or_else(|| failure::from_message(format!("Unsafe path in the archive: {path:?}")))
}

fn extract_entry(entry: &mut Entry<'_, impl Read>, destination: &Path) -> result<String>
{
	let mut file: File = File::create_new(destination)?;
	let mut hasher: Sha256 = Sha256::new();
	let mut buffer: Vec<u8> = vec![0; BUFFER_SIZE];

	loop
	{
		let count: usize = entry.read(&mut buffer)?;

		if count == 0
		{
			break;
		}

		hasher.update(&buffer[..count]);
		file.write_all(&buffer[..count])?;
	}

	Ok(hash::to_hex(&hasher.finalize()))
}

pub fn extract_package(package: &Path, directory: &Path) -> result<Vec<fileinfo>>
{
	let decompressor: Decompressor<File> = Decompressor::new(File::open(package)?, BUFFER_SIZE);
	let mut archive: Archive<_> = Archive::new(decompressor.take(UNPACKED_SIZE_LIMIT));
	let mut names: HashSet<String> = HashSet::new();
	let mut files: Vec<fileinfo> = Vec::new();

	for entry in archive.entries()?
	{
		let mut entry: Entry<'_, _> = entry?;
		let path: String = String::from_utf8(entry.path_bytes().into_owned())
			.map_err(|_| failure::from_message("A file name in the archive is not valid UTF-8"))?;

		if path == IGNORED_ENTRY
		{
			continue;
		}

		let name: String = get_safe_name(&path)?.to_owned();

		if !entry.header().entry_type().is_file() || !names.insert(name.to_lowercase())
		{
			return Err(failure::from_message(format!("Unexpected entry in the archive: {path}")));
		}

		let destination: PathBuf = directory.join(&name);

		if let Some(parent) = destination.parent()
		{
			fs::create_dir_all(parent)?;
		}

		let sha256: String = extract_entry(&mut entry, &destination)?;
		platform::set_permissions(&destination, entry.header().mode()?)?;
		files.push(fileinfo { path: name, sha256 });
	}

	Ok(files)
}
