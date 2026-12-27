use phoenix_updater::contracts::{failure, fileinfo, installinfo, packageinfo, patchinfo, result};
use phoenix_updater::platform::EXECUTABLE;
use phoenix_updater::settings::{self, APP_DIRECTORY, PATCH_REVISION, PREVIOUS_DIRECTORY, STAGING_DIRECTORY, STATE_FILE};
use phoenix_updater::{archive, download, gate_patch, hash, install, verify};
#[cfg(windows)]
use phoenix_updater::{signature, system_proxy};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

const IMAGE_BASE: u64 = 0x1_4000_0000;
const TEXT_RVA: u32 = 0x1000;
const CONSTANTS_RVA: u32 = 0x2000;
const FUNCTIONS_RVA: u32 = 0x3000;
const TEXT_OFFSET: usize = 0x400;
const CONSTANTS_OFFSET: usize = 0x800;
const FUNCTIONS_OFFSET: usize = 0xc00;
const SECTION_SIZE: usize = 0x400;
const FUNCTION_SIZE: usize = 0x40;
const NAME_OFFSET: usize = 0x100;
const DEFINITION_OFFSET: usize = 0x40;
const UNWIND_OFFSET: usize = 0x200;
const HASH: &str = "98f80e47fc1040c76f6a5e834be4fc5958a8e38b16de2c5df339f4d258f474b3";

struct sandbox
{
	path: PathBuf,
}

impl sandbox
{
	fn from_name(name: &str) -> Self
	{
		let path: PathBuf = std::env::temp_dir().join(format!("phoenix-updater-{}-{name}", std::process::id()));
		fs::create_dir_all(&path).unwrap();

		Self { path }
	}
}

impl Drop for sandbox
{
	fn drop(&mut self)
	{
		let _ = fs::remove_dir_all(&self.path);
	}
}

fn set_bytes(image: &mut [u8], offset: usize, bytes: &[u8])
{
	image[offset..offset + bytes.len()].copy_from_slice(bytes);
}

fn set_section(image: &mut [u8], index: usize, name: &str, rva: u32, offset: usize, flags: u32)
{
	let header: usize = 0x80 + 24 + 240 + index * 40;
	set_bytes(image, header, name.as_bytes());
	set_bytes(image, header + 8, &(SECTION_SIZE as u32).to_le_bytes());
	set_bytes(image, header + 12, &rva.to_le_bytes());
	set_bytes(image, header + 16, &(SECTION_SIZE as u32).to_le_bytes());
	set_bytes(image, header + 20, &(offset as u32).to_le_bytes());
	set_bytes(image, header + 36, &flags.to_le_bytes());
}

fn make_image(name: &str, gates: &[usize], function_count: usize) -> Vec<u8>
{
	let mut image: Vec<u8> = vec![0; FUNCTIONS_OFFSET + SECTION_SIZE];
	set_bytes(&mut image, 0, b"MZ");
	set_bytes(&mut image, 0x3c, &0x80u32.to_le_bytes());
	set_bytes(&mut image, 0x80, b"PE\0\0");
	set_bytes(&mut image, 0x84, &0x8664u16.to_le_bytes());
	set_bytes(&mut image, 0x86, &3u16.to_le_bytes());
	set_bytes(&mut image, 0x94, &240u16.to_le_bytes());
	set_bytes(&mut image, 0x98, &0x20bu16.to_le_bytes());
	set_bytes(&mut image, 0x98 + 24, &IMAGE_BASE.to_le_bytes());
	set_bytes(&mut image, 0x98 + 136, &FUNCTIONS_RVA.to_le_bytes());
	set_bytes(&mut image, 0x98 + 140, &((function_count * 12) as u32).to_le_bytes());
	set_section(&mut image, 0, ".text", TEXT_RVA, TEXT_OFFSET, 0x6000_0020);
	set_section(&mut image, 1, ".rdata", CONSTANTS_RVA, CONSTANTS_OFFSET, 0x4000_0040);
	set_section(&mut image, 2, ".pdata", FUNCTIONS_RVA, FUNCTIONS_OFFSET, 0x4000_0040);

	let constants: u64 = IMAGE_BASE + u64::from(CONSTANTS_RVA);
	set_bytes(&mut image, CONSTANTS_OFFSET + NAME_OFFSET, name.as_bytes());
	set_bytes(&mut image, CONSTANTS_OFFSET + DEFINITION_OFFSET, &(constants + 0x20).to_le_bytes());
	set_bytes(&mut image, CONSTANTS_OFFSET + DEFINITION_OFFSET + 8, &1u64.to_le_bytes());
	set_bytes(&mut image, CONSTANTS_OFFSET + DEFINITION_OFFSET + 16, &(constants + NAME_OFFSET as u64).to_le_bytes());
	set_bytes(&mut image, CONSTANTS_OFFSET + DEFINITION_OFFSET + 24, &(name.len() as u64).to_le_bytes());

	for index in 0..function_count
	{
		let start: u32 = TEXT_RVA + (index * FUNCTION_SIZE) as u32;
		let entry: usize = FUNCTIONS_OFFSET + index * 12;
		set_bytes(&mut image, entry, &start.to_le_bytes());
		set_bytes(&mut image, entry + 4, &(start + FUNCTION_SIZE as u32).to_le_bytes());
		set_bytes(&mut image, entry + 8, &(CONSTANTS_RVA + UNWIND_OFFSET as u32).to_le_bytes());
		set_bytes(&mut image, TEXT_OFFSET + index * FUNCTION_SIZE, &[0x55, 0x41, 0x57]);
	}

	set_bytes(&mut image, CONSTANTS_OFFSET + UNWIND_OFFSET, &[1]);

	for index in gates
	{
		let lea: usize = index * FUNCTION_SIZE + 0x10;
		let next: u32 = TEXT_RVA + lea as u32 + 7;
		let displacement: u32 = CONSTANTS_RVA + DEFINITION_OFFSET as u32 - next;
		set_bytes(&mut image, TEXT_OFFSET + lea, &[0x48, 0x8d, 0x0d]);
		set_bytes(&mut image, TEXT_OFFSET + lea + 3, &displacement.to_le_bytes());
	}

	image
}

fn make_manifest(url: &str, sha256: &str, size: u64) -> String
{
	format!(r#"{{"full":{{"host_version":[2,0,102043],"package_sha256":"{sha256}","package_size":{size},"url":"{url}"}},"deltas":[]}}"#)
}

fn make_package(path: &Path, entries: &[(&str, &[u8])])
{
	let mut tar: Vec<u8> = Vec::new();

	for (name, content) in entries
	{
		let mut header: tar::Header = tar::Header::new_gnu();
		header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
		header.set_size(content.len() as u64);
		header.set_mode(0o644);
		header.set_cksum();
		tar.extend_from_slice(header.as_bytes());
		tar.extend_from_slice(content);
		tar.resize(tar.len().next_multiple_of(512), 0);
	}

	tar.resize(tar.len() + 1024, 0);
	let mut writer = brotli::CompressorWriter::new(File::create(path).unwrap(), 4096, 5, 22);
	writer.write_all(&tar).unwrap();
}

fn make_install(directory: &Path, extra: &[u8]) -> installinfo
{
	let original: Vec<u8> = make_image("2026-12-phoenix-app-access", &[1], 3);
	let patches: Vec<patchinfo> = gate_patch::find_gates(&original).unwrap();
	let mut patched: Vec<u8> = original.clone();
	gate_patch::apply_patches(&mut patched, &patches).unwrap();
	fs::create_dir_all(directory.join(EXECUTABLE).parent().unwrap()).unwrap();
	fs::write(directory.join(EXECUTABLE), patched).unwrap();
	fs::write(directory.join("extra.dll"), extra).unwrap();
	let files: Vec<fileinfo> = vec![
		fileinfo { path: EXECUTABLE.to_owned(), sha256: hash::get_bytes_hash(&original) },
		fileinfo { path: "extra.dll".to_owned(), sha256: hash::get_bytes_hash(extra) },
	];
	let install: installinfo = installinfo {
		version: "1".to_owned(),
		package_sha256: HASH.to_owned(),
		files,
		patches,
		signed: Vec::new(),
		revision: PATCH_REVISION,
	};
	fs::write(directory.join(STATE_FILE), serde_json::to_vec(&install).unwrap()).unwrap();

	install
}

#[test]
fn patches_only_gate_functions()
{
	for name in ["2026-12-phoenix-app-access", "2027-05-phoenix-app-access-desktop"]
	{
		let original: Vec<u8> = make_image(name, &[1, 3], 5);
		let patches: Vec<patchinfo> = gate_patch::find_gates(&original).unwrap();
		let offsets: Vec<usize> = patches.iter().map(|patch| patch.offset).collect();
		assert_eq!(offsets, [TEXT_OFFSET + FUNCTION_SIZE, TEXT_OFFSET + 3 * FUNCTION_SIZE]);

		let mut patched: Vec<u8> = original.clone();
		gate_patch::apply_patches(&mut patched, &patches).unwrap();
		assert_eq!(patched.iter().zip(&original).filter(|(left, right)| left != right).count(), 6);

		gate_patch::rem_patches(&mut patched, &patches).unwrap();
		assert_eq!(patched, original);
	}
}

#[test]
fn refuses_unknown_builds()
{
	assert!(gate_patch::find_gates(&make_image("2026-12-phoenix-other-name", &[1], 3)).is_err());
	assert!(gate_patch::find_gates(&make_image("xxxx-12-phoenix-app-access", &[1], 3)).is_err());
	assert!(gate_patch::find_gates(&make_image("2026-12-phoenix-app-access", &[], 3)).is_err());
	assert!(gate_patch::find_gates(&make_image("2026-12-phoenix-app-access", &[0, 1, 2, 3, 4], 5)).is_err());
	assert!(gate_patch::find_gates(b"MZ").is_err());
	assert!(gate_patch::find_gates(&[0; 4096]).is_err());
}

#[test]
fn refuses_to_patch_twice()
{
	let mut image: Vec<u8> = make_image("2026-12-phoenix-app-access", &[1], 3);
	let patches: Vec<patchinfo> = gate_patch::find_gates(&image).unwrap();
	gate_patch::apply_patches(&mut image, &patches).unwrap();
	assert!(gate_patch::apply_patches(&mut image, &patches).is_err());
}

#[test]
fn accepts_only_discord_manifest()
{
	let url: String = settings::get_package_url("2.0.102043");
	assert!(url.starts_with("https://development.dl2.discordapp.net/distro/phoenix/development/"));
	assert!(settings::get_manifest_url().starts_with("https://updates.discord.com/distributions/phoenix/"));
	let package: packageinfo = download::read_manifest(&make_manifest(&url, HASH, 10)).unwrap();
	assert_eq!((package.version.as_str(), package.size), ("2.0.102043", 10));

	let foreign: [String; 5] = [
		url.replace("development.dl2.discordapp.net", "evil.example"),
		url.replace("https:", "http:"),
		url.replace("discordapp.net", "discordapp.net.evil.example"),
		url.replace("2.0.102043", "2.0.1"),
		url.replace(settings::ARCHITECTURE, "other"),
	];

	for address in foreign
	{
		assert!(download::read_manifest(&make_manifest(&address, HASH, 10)).is_err(), "{address}");
	}

	assert!(download::read_manifest(&make_manifest(&url, "abc", 10)).is_err());
	assert!(download::read_manifest(&make_manifest(&url, HASH, 0)).is_err());
	assert!(download::read_manifest(&make_manifest(&url, HASH, u64::MAX)).is_err());
	assert!(download::read_manifest("{}").is_err());
}

#[test]
fn rejects_changed_package()
{
	let sandbox: sandbox = sandbox::from_name("package");
	let path: PathBuf = sandbox.path.join("package");
	fs::write(&path, b"official").unwrap();
	let mut package: packageinfo =
		packageinfo { version: "1".to_owned(), url: String::new(), sha256: hash::get_bytes_hash(b"official"), size: 8 };
	assert!(download::is_package_valid(&package, &path));

	fs::write(&path, b"modified").unwrap();
	assert!(!download::is_package_valid(&package, &path));

	package.sha256 = hash::get_bytes_hash(b"modified");
	package.size = 9;
	assert!(!download::is_package_valid(&package, &path));
}

#[test]
fn rejects_unsafe_paths()
{
	assert_eq!(archive::get_safe_name("files/modules/a-0/b.dll").unwrap(), "modules/a-0/b.dll");
	assert_eq!(archive::get_safe_name("files/console.dll").unwrap(), "console.dll");

	let unsafe_paths: [&str; 12] = [
		"other/a", "files/", "files/../a", "files/a/../../b", "files//a", "files/./a", "files/C:/a", "files/a\\..\\b", "files/a:stream",
		"files/a.", "files/NUL.txt", "files/com1",
	];

	for path in unsafe_paths
	{
		assert!(archive::get_safe_name(path).is_err(), "{path}");
	}
}

#[test]
fn extracts_only_expected_files()
{
	let sandbox: sandbox = sandbox::from_name("archive");
	let package: PathBuf = sandbox.path.join("package");
	make_package(&package, &[("delta_manifest.json", b"{}"), ("files/a.txt", b"one"), ("files/modules/b.txt", b"two")]);
	let files: Vec<fileinfo> = archive::extract_package(&package, &sandbox.path.join("good")).unwrap();
	assert_eq!(files.len(), 2);
	assert_eq!(fs::read(sandbox.path.join("good/modules/b.txt")).unwrap(), b"two");
	assert_eq!(files[0].sha256, hash::get_bytes_hash(b"one"));

	make_package(&package, &[("files/../escaped.txt", b"bad")]);
	assert!(archive::extract_package(&package, &sandbox.path.join("escape")).is_err());
	assert!(!sandbox.path.join("escaped.txt").exists());

	make_package(&package, &[("files/a.txt", b"one"), ("files/A.TXT", b"two")]);
	assert!(archive::extract_package(&package, &sandbox.path.join("duplicate")).is_err());
}

#[test]
fn reads_state_of_older_versions()
{
	let json: String = format!(r#"{{"version":"1","package_sha256":"{HASH}","files":[],"patches":[]}}"#);
	let install: installinfo = serde_json::from_str(&json).unwrap();
	assert!(install.signed.is_empty());
	assert_eq!(install.revision, 0);
}

#[test]
fn reinstalls_after_patch_changes()
{
	let sandbox: sandbox = sandbox::from_name("revision");
	let mut install: installinfo = make_install(&sandbox.path, b"library");
	let mut package: packageinfo =
		packageinfo { version: "1".to_owned(), url: String::new(), sha256: HASH.to_owned(), size: 1 };
	assert!(verify::is_current(&install, &package));

	install.revision = 0;
	assert!(!verify::is_current(&install, &package));

	install.revision = PATCH_REVISION;
	package.sha256 = hash::get_bytes_hash(b"new package");
	assert!(!verify::is_current(&install, &package));
}

#[test]
fn expects_signed_content_after_signing()
{
	let sandbox: sandbox = sandbox::from_name("signed");
	let mut install: installinfo = make_install(&sandbox.path, b"library");
	install.signed = vec![
		fileinfo { path: EXECUTABLE.to_owned(), sha256: hash::get_bytes_hash(b"signed program") },
		fileinfo { path: "extra.dll".to_owned(), sha256: hash::get_bytes_hash(b"signed list") },
	];
	assert!(verify::check_install(&sandbox.path, &install).is_err());

	fs::write(sandbox.path.join(EXECUTABLE), b"signed program").unwrap();
	fs::write(sandbox.path.join("extra.dll"), b"signed list").unwrap();
	verify::check_install(&sandbox.path, &install).unwrap();

	fs::write(sandbox.path.join("extra.dll"), b"library").unwrap();
	assert!(verify::check_install(&sandbox.path, &install).is_err());
}

#[cfg(unix)]
#[test]
fn keeps_programs_executable()
{
	use std::os::unix::fs::PermissionsExt;

	let sandbox: sandbox = sandbox::from_name("mode");
	let path: PathBuf = sandbox.path.join("program");
	fs::write(&path, b"program").unwrap();
	fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
	phoenix_updater::platform::set_permissions(&path, 0o644).unwrap();
	assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o644);

	phoenix_updater::platform::set_permissions(&path, 0o100_755).unwrap();
	assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o755);
}

#[test]
fn detects_changed_installation()
{
	let sandbox: sandbox = sandbox::from_name("verify");
	let install: installinfo = make_install(&sandbox.path, b"library");
	assert_eq!(verify::read_install(&sandbox.path).unwrap(), install);
	verify::check_install(&sandbox.path, &install).unwrap();

	fs::write(sandbox.path.join("extra.dll"), b"infected").unwrap();
	assert!(verify::check_install(&sandbox.path, &install).is_err());

	fs::write(sandbox.path.join("extra.dll"), b"library").unwrap();
	let mut executable: Vec<u8> = fs::read(sandbox.path.join(EXECUTABLE)).unwrap();
	executable[TEXT_OFFSET + 0x30] ^= 1;
	fs::write(sandbox.path.join(EXECUTABLE), executable).unwrap();
	assert!(verify::check_install(&sandbox.path, &install).is_err());
}

#[test]
fn keeps_previous_version_on_update()
{
	let sandbox: sandbox = sandbox::from_name("swap");
	let staging: PathBuf = sandbox.path.join(STAGING_DIRECTORY);

	for content in [b"first", b"other", b"third"]
	{
		make_install(&staging, content);
		install::set_current(&sandbox.path, &staging).unwrap();
	}

	assert_eq!(fs::read(sandbox.path.join(APP_DIRECTORY).join("extra.dll")).unwrap(), b"third");
	assert_eq!(fs::read(sandbox.path.join(PREVIOUS_DIRECTORY).join("extra.dll")).unwrap(), b"other");
	assert!(install::set_current(&sandbox.path, &staging).is_err());
	assert_eq!(fs::read(sandbox.path.join(APP_DIRECTORY).join("extra.dll")).unwrap(), b"third");
}

#[test]
fn failed_update_keeps_installed_version()
{
	let sandbox: sandbox = sandbox::from_name("failed");
	let app: PathBuf = sandbox.path.join(APP_DIRECTORY);
	let installed: installinfo = make_install(&app, b"library");
	let path: PathBuf = sandbox.path.join("package");
	make_package(&path, &[(&format!("files/{EXECUTABLE}"), &make_image("2026-12-phoenix-other-name", &[1], 3))]);
	let package: packageinfo = packageinfo {
		version: "2".to_owned(),
		url: String::new(),
		sha256: hash::get_file_hash(&path).unwrap(),
		size: path.metadata().unwrap().len(),
	};
	let outcome: result<installinfo> = install::apply_update(&sandbox.path, &package, Some(&path));
	assert!(outcome.is_err());
	assert!(!sandbox.path.join(STAGING_DIRECTORY).exists());
	verify::check_install(&app, &installed).unwrap();
}

#[cfg(windows)]
#[test]
fn trusts_only_expected_signers()
{
	assert!(signature::is_signer_trusted(EXECUTABLE, "Discord Inc."));
	assert!(!signature::is_signer_trusted(EXECUTABLE, "Microsoft Corporation"));
	assert!(signature::is_signer_trusted("vcruntime140.dll", "Microsoft Corporation"));
	assert!(!signature::is_signer_trusted("a.dll", "Discord Inc. Fake"));
	assert!(signature::is_signed_type("modules/a.DLL"));
	assert!(!signature::is_signed_type("app.ico"));
	assert!(signature::get_signer(&std::env::current_exe().unwrap()).is_err());
}

#[cfg(windows)]
#[test]
fn reads_system_proxy_formats()
{
	assert_eq!(system_proxy::read_proxy_address("127.0.0.1:8080").unwrap(), "http://127.0.0.1:8080");
	assert_eq!(system_proxy::read_proxy_address("http=a:1;https=b:2").unwrap(), "http://b:2");
	assert_eq!(system_proxy::read_proxy_address("http://c:3").unwrap(), "http://c:3");
	assert_eq!(system_proxy::read_proxy_address("ftp=a:1"), None);
	assert_eq!(system_proxy::read_proxy_address(""), None);
}

#[test]
fn reports_system_errors_in_english()
{
	for code in [2, 3, 5, 32, 112]
	{
		let direct: failure = std::io::Error::from_raw_os_error(code).into();
		let network: failure = ureq::Error::Io(std::io::Error::from_raw_os_error(code)).into();
		let wrapped: failure = std::io::Error::other(ureq::Error::Io(std::io::Error::from_raw_os_error(code))).into();

		for error in [direct, network, wrapped]
		{
			assert!(error.message.is_ascii(), "{error}");
			assert!(error.message.ends_with(&format!("(os error {code})")), "{error}");
		}
	}

	let sandbox: sandbox = sandbox::from_name("missing");
	assert_eq!(verify::read_install(&sandbox.path).unwrap_err().message, "Discord Phoenix is not installed");
}
