use crate::contracts::{fileinfo, result};
use crate::{signature, system_proxy};
use std::path::Path;
use std::process::Command;
use windows_sys::Win32::System::Console::GetConsoleProcessList;

pub const NAME: &str = "win";
pub const EXECUTABLE: &str = "DiscordDevelopment.exe";

pub fn set_permissions(_: &Path, _: u32) -> result<()>
{
	Ok(())
}

pub fn check_signatures(directory: &Path, files: &[fileinfo]) -> result<()>
{
	println!("Checking digital signatures");
	files
		.iter()
		.filter(|file| signature::is_signed_type(&file.path))
		.try_for_each(|file| signature::check_signature(directory, &file.path))
}

pub fn apply_signature(_: &Path) -> result<Vec<fileinfo>>
{
	Ok(Vec::new())
}

pub fn get_system_proxy() -> Option<String>
{
	system_proxy::read_proxy_address(&system_proxy::get_system_setting()?)
}

pub fn make_launch_command(directory: &Path) -> Command
{
	Command::new(directory.join(EXECUTABLE))
}

pub fn is_console_own() -> bool
{
	let mut processes: [u32; 2] = [0; 2];

	unsafe { GetConsoleProcessList(processes.as_mut_ptr(), processes.len() as u32) == 1 }
}
