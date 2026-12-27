use crate::contracts::{failure, fileinfo, installinfo, packageinfo, patchinfo, result};
use crate::platform::EXECUTABLE;
use crate::settings::{APP_DIRECTORY, PACKAGE_FILE, PATCH_REVISION, PREVIOUS_DIRECTORY, STAGING_DIRECTORY, STATE_FILE};
use crate::{archive, build_timer, download, gate_patch, platform, verify};
use std::fs;
use std::path::{Path, PathBuf};

fn rem_directory(directory: &Path) -> result<()>
{
	if directory.symlink_metadata().is_ok()
	{
		fs::remove_dir_all(directory)?;
	}

	Ok(())
}

fn apply_code_patches(staging: &Path) -> result<Vec<patchinfo>>
{
	let executable: PathBuf = staging.join(EXECUTABLE);
	let mut bytes: Vec<u8> = fs::read(&executable)?;
	let mut patches: Vec<patchinfo> = gate_patch::find_gates(&bytes)?;

	match build_timer::find_switches(&bytes)
	{
		Ok(switches) => patches.extend(switches),
		Err(error) => println!("The build expiry timer stays on: {error}"),
	}

	gate_patch::apply_patches(&mut bytes, &patches)?;
	fs::write(&executable, &bytes)?;

	Ok(patches)
}

fn make_staging(package: &packageinfo, package_path: &Path, staging: &Path) -> result<installinfo>
{
	println!("Unpacking");
	fs::create_dir(staging)?;
	let files: Vec<fileinfo> = archive::extract_package(package_path, staging)?;
	platform::check_signatures(staging, &files)?;

	println!("Removing the access check and the build expiry timer");
	let patches: Vec<patchinfo> = apply_code_patches(staging)?;
	let mut install: installinfo = installinfo {
		version: package.version.clone(),
		package_sha256: package.sha256.clone(),
		files,
		patches,
		signed: Vec::new(),
		revision: PATCH_REVISION,
	};

	println!("Comparing the result with the original");
	verify::check_install(staging, &install)?;
	install.signed = platform::apply_signature(staging)?;
	verify::check_install(staging, &install)?;
	fs::write(staging.join(STATE_FILE), serde_json::to_vec_pretty(&install)?)?;

	Ok(install)
}

pub fn set_current(root: &Path, staging: &Path) -> result<()>
{
	let app: PathBuf = root.join(APP_DIRECTORY);
	let previous: PathBuf = root.join(PREVIOUS_DIRECTORY);
	let has_app: bool = app.symlink_metadata().is_ok();

	if has_app
	{
		rem_directory(&previous)?;
		fs::rename(&app, &previous)
			.map_err(|error| failure::from_io("Could not replace the old version, close Discord Phoenix first", &error))?;
	}

	if let Err(error) = fs::rename(staging, &app)
	{
		if has_app
		{
			fs::rename(&previous, &app)?;
		}

		return Err(error.into());
	}

	Ok(())
}

pub fn apply_update(root: &Path, package: &packageinfo, local_package: Option<&Path>) -> result<installinfo>
{
	let staging: PathBuf = root.join(STAGING_DIRECTORY);
	let downloaded: PathBuf = root.join(PACKAGE_FILE);
	let package_path: &Path = local_package.unwrap_or(&downloaded);
	rem_directory(&staging)?;

	if local_package.is_none()
	{
		println!("Downloading Discord Phoenix {} ({} MB)", package.version, package.size / 1024 / 1024);
		download::download_package(package, &downloaded)?;
	}
	else if !download::is_package_valid(package, package_path)
	{
		return Err(failure::from_message("This file does not match the latest Discord package"));
	}

	let outcome: result<installinfo> = make_staging(package, package_path, &staging).and_then(|install| {
		set_current(root, &staging)?;

		Ok(install)
	});

	if outcome.is_err()
	{
		rem_directory(&staging)?;
	}
	else if local_package.is_none()
	{
		fs::remove_file(&downloaded)?;
	}

	outcome
}
