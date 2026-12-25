pub use crate::unix::{get_system_proxy, is_console_own, set_permissions};

use crate::contracts::{failure, fileinfo, result};
use crate::hash;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

pub const NAME: &str = "osx";
pub const EXECUTABLE: &str = "Discord Development.app/Contents/MacOS/Discord Development";

const BUNDLE: &str = "Discord Development.app";
const RESOURCE_LIST: &str = "Discord Development.app/Contents/_CodeSignature/CodeResources";
const CODESIGN: &str = "/usr/bin/codesign";
const OPEN: &str = "/usr/bin/open";
const DISCORD_REQUIREMENT: &str = "-R=anchor apple generic and certificate leaf[subject.OU] = \"53Q6R32WPB\"";

fn invoke_codesign(bundle: &Path, arguments: &[&str]) -> result<()>
{
	let output: Output = Command::new(CODESIGN).args(arguments).arg(bundle).output()?;

	if !output.status.success()
	{
		return Err(failure::from_message(format!("codesign failed: {}", String::from_utf8_lossy(&output.stderr).trim())));
	}

	Ok(())
}

pub fn check_signatures(directory: &Path, _: &[fileinfo]) -> result<()>
{
	println!("Checking digital signatures");

	invoke_codesign(&directory.join(BUNDLE), &["--verify", "--deep", "--strict", DISCORD_REQUIREMENT])
}

pub fn apply_signature(directory: &Path) -> result<Vec<fileinfo>>
{
	println!("Signing the changed app for this Mac");
	let bundle: PathBuf = directory.join(BUNDLE);
	invoke_codesign(&bundle, &["--force", "--sign", "-"])?;
	invoke_codesign(&bundle, &["--verify", "--deep", "--strict"])?;

	[EXECUTABLE, RESOURCE_LIST]
		.into_iter()
		.map(|path| Ok(fileinfo { path: path.to_owned(), sha256: hash::get_file_hash(&directory.join(path))? }))
		.collect()
}

pub fn make_launch_command(directory: &Path) -> Command
{
	let mut command: Command = Command::new(OPEN);
	command.arg(directory.join(BUNDLE));

	command
}
