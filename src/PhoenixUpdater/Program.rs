use phoenix_updater::contracts::{failure, installinfo, packageinfo, result};
use phoenix_updater::settings::{APP_DIRECTORY, LOCK_FILE};
use phoenix_updater::{download, install, launch, verify};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use windows_sys::Win32::System::Console::GetConsoleProcessList;

type handler = fn(&optionsinfo) -> result<()>;

struct optionsinfo
{
	root: PathBuf,
	package: Option<PathBuf>,
}

const DEFAULT_COMMAND: &str = "start";

const HELP: &str = "PhoenixUpdater [command] [--directory FOLDER] [--package full.distro]

start    update if needed, verify the files and start the app (default)
update   install or update only
check    show the installed and latest versions
verify   check that the files have not been changed
help     show this help

--directory  where Discord Phoenix is installed (default: next to this program)
--package    use an already downloaded Discord package";

const RELEVANT_COMMANDS: &[(&str, handler)] = &[
	("start", invoke_start),
	("update", invoke_update),
	("check", invoke_check),
	("verify", invoke_verify),
	("help", invoke_help),
	("--help", invoke_help),
	("-h", invoke_help),
];

fn get_verified_install(directory: &Path) -> result<installinfo>
{
	let current: installinfo = verify::read_install(directory)?;
	verify::check_install(directory, &current)?;

	Ok(current)
}

fn make_lock(root: &Path) -> result<File>
{
	std::fs::create_dir_all(root)?;
	let lock: File = File::create(root.join(LOCK_FILE))?;
	lock.try_lock().map_err(|_| failure::from_message("PhoenixUpdater is already updating Discord Phoenix"))?;

	Ok(lock)
}

fn invoke_update(options: &optionsinfo) -> result<()>
{
	let _lock: File = make_lock(&options.root)?;
	let directory: PathBuf = options.root.join(APP_DIRECTORY);
	let package: packageinfo = download::get_latest_package()?;
	let is_current: bool = verify::read_install(&directory).is_ok_and(|current| current.package_sha256 == package.sha256);

	if is_current && get_verified_install(&directory).is_ok()
	{
		println!("Already up to date: {}", package.version);

		return Ok(());
	}

	let installed: installinfo = install::apply_update(&options.root, &package, options.package.as_deref())?;
	let changed: usize = installed.patches.iter().map(|patch| patch.patched.len()).sum();
	println!("Done: version {}, {changed} bytes changed, everything else matches the original", installed.version);

	Ok(())
}

fn invoke_start(options: &optionsinfo) -> result<()>
{
	let directory: PathBuf = options.root.join(APP_DIRECTORY);

	if let Err(error) = invoke_update(options)
	{
		if verify::read_install(&directory).is_err()
		{
			return Err(error);
		}

		println!("Update failed: {error}");
		println!("Starting the installed version");
		get_verified_install(&directory)?;
	}

	launch::start_app(&directory)
}

fn invoke_check(options: &optionsinfo) -> result<()>
{
	let installed: String =
		verify::read_install(&options.root.join(APP_DIRECTORY)).map_or_else(|_| "none".to_owned(), |current| current.version);
	println!("Installed: {installed}");
	println!("Latest: {}", download::get_latest_package()?.version);

	Ok(())
}

fn invoke_verify(options: &optionsinfo) -> result<()>
{
	let current: installinfo = get_verified_install(&options.root.join(APP_DIRECTORY))?;
	println!("Version {}: {} files checked, no unexpected changes", current.version, current.files.len());

	for patch in &current.patches
	{
		println!("  {:#x}: {:02x?} -> {:02x?}", patch.offset, patch.original, patch.patched);
	}

	Ok(())
}

fn invoke_help(_: &optionsinfo) -> result<()>
{
	println!("{HELP}");

	Ok(())
}

fn read_arguments() -> result<(handler, optionsinfo)>
{
	let mut command: String = DEFAULT_COMMAND.to_owned();
	let mut root: Option<PathBuf> = None;
	let mut package: Option<PathBuf> = None;
	let mut arguments = std::env::args_os().skip(1).peekable();

	if let Some(name) = arguments.next_if(|argument| !argument.to_string_lossy().starts_with("--") || argument == "--help")
	{
		command = name.to_string_lossy().into_owned();
	}

	while let Some(name) = arguments.next()
	{
		let target: &mut Option<PathBuf> = match name.to_str()
		{
			Some("--directory") => &mut root,
			Some("--package") => &mut package,
			_ => return Err(failure::from_message(format!("Unknown option: {}", name.display()))),
		};
		let value = arguments.next().ok_or_else(|| failure::from_message(format!("Missing value for {}", name.display())))?;
		*target = Some(std::path::absolute(value)?);
	}

	let (_, invoke) = RELEVANT_COMMANDS
		.iter()
		.find(|(name, _)| *name == command)
		.ok_or_else(|| failure::from_message(format!("Unknown command: {command}. Run PhoenixUpdater help for the list")))?;
	let program: PathBuf = std::env::current_exe()?;
	let root: PathBuf = root.or_else(|| program.parent().map(Path::to_path_buf)).unwrap_or_default();

	Ok((*invoke, optionsinfo { root, package }))
}

fn invoke_command() -> result<()>
{
	let (invoke, options): (handler, optionsinfo) = read_arguments()?;

	invoke(&options)
}

fn is_console_own() -> bool
{
	let mut processes: [u32; 2] = [0; 2];

	unsafe { GetConsoleProcessList(processes.as_mut_ptr(), processes.len() as u32) == 1 }
}

fn main() -> ExitCode
{
	let Err(error) = invoke_command()
	else
	{
		return ExitCode::SUCCESS;
	};
	eprintln!("Error: {error}");

	if is_console_own()
	{
		eprintln!("Press Enter to close this window");
		let _ = std::io::stdin().read_line(&mut String::new());
	}

	ExitCode::FAILURE
}
