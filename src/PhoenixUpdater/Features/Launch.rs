use crate::contracts::result;
use crate::settings::EXECUTABLE;
use std::path::Path;
use std::process::{Command, Stdio};

pub fn start_app(directory: &Path) -> result<()>
{
	Command::new(directory.join(EXECUTABLE))
		.current_dir(directory)
		.stdin(Stdio::null())
		.stdout(Stdio::null())
		.stderr(Stdio::null())
		.spawn()?;

	Ok(())
}
