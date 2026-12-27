use crate::platform;
use std::time::Duration;

pub const ARCHITECTURE: &str = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
pub const MANIFEST_SIZE_LIMIT: u64 = 1024 * 1024;
pub const PACKAGE_SIZE_LIMIT: u64 = 2 * 1024 * 1024 * 1024;
pub const UNPACKED_SIZE_LIMIT: u64 = 4 * 1024 * 1024 * 1024;

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
pub const RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);
pub const BODY_TIMEOUT: Duration = Duration::from_secs(60 * 60);
pub const DOWNLOAD_ATTEMPTS: u32 = 3;
pub const BUFFER_SIZE: usize = 1024 * 1024;

pub const PATCH_REVISION: u32 = 1;

pub const APP_DIRECTORY: &str = "DiscordPhoenix";
pub const STAGING_DIRECTORY: &str = "DiscordPhoenix.staging";
pub const PREVIOUS_DIRECTORY: &str = "DiscordPhoenix.previous";
pub const PACKAGE_FILE: &str = "DiscordPhoenix.package";
pub const LOCK_FILE: &str = "DiscordPhoenix.lock";
pub const STATE_FILE: &str = "phoenix-updater.json";

pub const DISCORD_ORGANIZATION: &str = "Discord Inc.";
pub const MICROSOFT_ORGANIZATION: &str = "Microsoft Corporation";

pub fn get_manifest_url() -> String
{
	format!(
		"https://updates.discord.com/distributions/phoenix/manifests/latest?platform={}&arch={ARCHITECTURE}&channel=development",
		platform::NAME
	)
}

pub fn get_package_url(version: &str) -> String
{
	format!(
		"https://development.dl2.discordapp.net/distro/phoenix/development/{}/{ARCHITECTURE}/{version}/full.distro",
		platform::NAME
	)
}
