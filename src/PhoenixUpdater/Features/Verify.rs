use crate::contracts::{failure, fileinfo, installinfo, packageinfo, result};
use crate::platform::EXECUTABLE;
use crate::settings::{PATCH_REVISION, STATE_FILE};
use crate::{archive, gate_patch, hash};
use std::fs;
use std::path::{Path, PathBuf};

pub fn read_install(directory: &Path) -> result<installinfo>
{
	let path: PathBuf = directory.join(STATE_FILE);

	if !path.exists()
	{
		return Err(failure::from_message("Discord Phoenix is not installed"));
	}

	Ok(serde_json::from_slice(&fs::read(path)?)?)
}

pub fn is_current(install: &installinfo, package: &packageinfo) -> bool
{
	install.package_sha256 == package.sha256 && install.revision == PATCH_REVISION
}

fn check_file(directory: &Path, install: &installinfo, file: &fileinfo) -> result<()>
{
	archive::get_safe_name(&format!("files/{}", file.path))?;
	let path: PathBuf = directory.join(&file.path);
	let signed: Option<&fileinfo> = install.signed.iter().find(|signed| signed.path == file.path);
	let sha256: String = if signed.is_none() && file.path == EXECUTABLE
	{
		let mut bytes: Vec<u8> = fs::read(path)?;
		gate_patch::rem_patches(&mut bytes, &install.patches)?;
		hash::get_bytes_hash(&bytes)
	}
	else
	{
		hash::get_file_hash(&path)?
	};

	if sha256 != signed.unwrap_or(file).sha256
	{
		return Err(failure::from_message(format!("File has been changed: {}", file.path)));
	}

	Ok(())
}

pub fn check_install(directory: &Path, install: &installinfo) -> result<()>
{
	if !install.files.iter().any(|file| file.path == EXECUTABLE)
	{
		return Err(failure::from_message(format!("The installation has no {EXECUTABLE}")));
	}

	install.files.iter().try_for_each(|file| check_file(directory, install, file))
}
