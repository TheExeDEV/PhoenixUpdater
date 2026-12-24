use crate::contracts::{failure, packageinfo, result};
use crate::hash;
use crate::settings;
use crate::system_proxy;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{IsTerminal, Read, Write};
use std::path::Path;
use ureq::{Agent, Body, http::Response};

#[derive(Deserialize)]
struct manifestinfo
{
	full: manifestpackageinfo,
}

#[derive(Deserialize)]
struct manifestpackageinfo
{
	host_version: Vec<u32>,
	package_sha256: String,
	package_size: u64,
	url: String,
}

fn make_agent() -> Agent
{
	Agent::config_builder()
		.https_only(true)
		.max_redirects(0)
		.proxy(system_proxy::get_proxy())
		.timeout_connect(Some(settings::CONNECT_TIMEOUT))
		.timeout_recv_response(Some(settings::RESPONSE_TIMEOUT))
		.timeout_recv_body(Some(settings::BODY_TIMEOUT))
		.build()
		.new_agent()
}

fn get_response(url: &str) -> result<Response<Body>>
{
	let response: Response<Body> = make_agent().get(url).call()?;

	if response.status().as_u16() != 200
	{
		return Err(failure::from_message(format!("The Discord server returned status {}", response.status())));
	}

	Ok(response)
}

pub fn read_manifest(json: &str) -> result<packageinfo>
{
	let manifest: manifestinfo = serde_json::from_str(json)?;
	let package: manifestpackageinfo = manifest.full;
	let version: String = package.host_version.iter().map(u32::to_string).collect::<Vec<String>>().join(".");
	let expected_url: String = format!("{}{version}{}", settings::PACKAGE_URL_PREFIX, settings::PACKAGE_URL_SUFFIX);

	if version.is_empty() || package.url != expected_url
	{
		return Err(failure::from_message(format!("The manifest points to an unexpected address: {}", package.url)));
	}

	let is_hash_valid: bool = package.package_sha256.len() == 64
		&& package.package_sha256.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));

	if !is_hash_valid
	{
		return Err(failure::from_message("The manifest has no valid checksum"));
	}

	if package.package_size == 0 || package.package_size > settings::PACKAGE_SIZE_LIMIT
	{
		return Err(failure::from_message("The manifest has an invalid package size"));
	}

	Ok(packageinfo { version, url: package.url, sha256: package.package_sha256, size: package.package_size })
}

pub fn get_latest_package() -> result<packageinfo>
{
	let json: String =
		get_response(settings::MANIFEST_URL)?.body_mut().with_config().limit(settings::MANIFEST_SIZE_LIMIT).read_to_string()?;

	read_manifest(&json)
}

fn apply_progress(received: u64, total: u64, last_percent: &mut u64)
{
	let percent: u64 = received * 100 / total;

	if percent != *last_percent && std::io::stdout().is_terminal()
	{
		*last_percent = percent;
		print!("\rDownloading from Discord: {percent}%");
		let _ = std::io::stdout().flush();
	}
}

fn invoke_download(package: &packageinfo, destination: &Path) -> result<()>
{
	let mut reader = get_response(&package.url)?.into_body().into_reader().take(package.size + 1);
	let mut file: File = File::create(destination)?;
	let mut hasher: Sha256 = Sha256::new();
	let mut buffer: Vec<u8> = vec![0; settings::BUFFER_SIZE];
	let mut received: u64 = 0;
	let mut last_percent: u64 = u64::MAX;

	loop
	{
		let count: usize =
			reader.read(&mut buffer).map_err(|error| failure::from_io("The download was interrupted", &error))?;

		if count == 0
		{
			break;
		}

		hasher.update(&buffer[..count]);
		file.write_all(&buffer[..count])?;
		received += count as u64;
		apply_progress(received, package.size, &mut last_percent);
	}

	if std::io::stdout().is_terminal()
	{
		println!();
	}

	if received != package.size || hash::to_hex(&hasher.finalize()) != package.sha256
	{
		return Err(failure::from_message("The downloaded package does not match the checksum from Discord"));
	}

	Ok(())
}

pub fn is_package_valid(package: &packageinfo, path: &Path) -> bool
{
	let is_size_equal: bool = path.metadata().is_ok_and(|metadata| metadata.len() == package.size);

	is_size_equal && hash::get_file_hash(path).is_ok_and(|sha256| sha256 == package.sha256)
}

pub fn download_package(package: &packageinfo, destination: &Path) -> result<()>
{
	if is_package_valid(package, destination)
	{
		return Ok(());
	}

	let mut attempt: u32 = 1;

	loop
	{
		match invoke_download(package, destination)
		{
			Err(error) if attempt < settings::DOWNLOAD_ATTEMPTS =>
			{
				println!("{error}. Retrying");
				attempt += 1;
			}
			outcome => return outcome,
		}
	}
}
