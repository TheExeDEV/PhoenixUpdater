use crate::contracts::result;
use crate::platform;
use std::path::Path;
use std::process::Stdio;

pub fn start_app(directory: &Path) -> result<()>
{
	platform::make_launch_command(directory)
		.current_dir(directory)
		.stdin(Stdio::null())
		.stdout(Stdio::null())
		.stderr(Stdio::null())
		.spawn()?;

	Ok(())
}
