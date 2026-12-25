pub use crate::unix::{get_system_proxy, is_console_own, set_permissions};

use crate::contracts::{fileinfo, result};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

pub const NAME: &str = "linux";
pub const EXECUTABLE: &str = "bin/discord-phoenix";

const LAUNCHER: &str = "DiscordDevelopment";

pub fn check_signatures(_: &Path, _: &[fileinfo]) -> result<()>
{
	Ok(())
}

pub fn apply_signature(_: &Path) -> result<Vec<fileinfo>>
{
	Ok(Vec::new())
}

pub fn make_launch_command(directory: &Path) -> Command
{
	let mut command: Command = Command::new(directory.join(LAUNCHER));
	command.process_group(0);

	command
}
