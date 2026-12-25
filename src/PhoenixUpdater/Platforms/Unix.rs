use crate::contracts::result;
use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

const EXECUTABLE_BITS: u32 = 0o111;
const EXECUTABLE_MODE: u32 = 0o755;

pub fn set_permissions(path: &Path, mode: u32) -> result<()>
{
	if mode & EXECUTABLE_BITS != 0
	{
		fs::set_permissions(path, Permissions::from_mode(EXECUTABLE_MODE))?;
	}

	Ok(())
}

pub fn get_system_proxy() -> Option<String>
{
	None
}

pub fn is_console_own() -> bool
{
	false
}
