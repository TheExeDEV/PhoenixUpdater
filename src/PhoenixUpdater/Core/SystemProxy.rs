use std::ptr;
use windows_sys::Win32::Foundation::GlobalFree;
use windows_sys::Win32::Networking::WinHttp::{WINHTTP_CURRENT_USER_IE_PROXY_CONFIG, WinHttpGetIEProxyConfigForCurrentUser};

const SECURE_PREFIX: &str = "https=";
const DEFAULT_SCHEME: &str = "http://";

pub fn read_proxy_address(setting: &str) -> Option<String>
{
	let entries: Vec<&str> = setting.split([';', ' ']).filter(|entry| !entry.is_empty()).collect();
	let address: &str = entries
		.iter()
		.find_map(|entry| entry.strip_prefix(SECURE_PREFIX))
		.or_else(|| entries.iter().copied().find(|entry| !entry.contains('=')))?;

	Some(if address.contains("://") { address.to_owned() } else { format!("{DEFAULT_SCHEME}{address}") })
}

unsafe fn read_wide(text: *mut u16) -> Option<String>
{
	if text.is_null()
	{
		return None;
	}

	unsafe {
		let length: usize = (0..).take_while(|index| *text.add(*index) != 0).count();
		let value: String = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
		GlobalFree(text.cast());

		Some(value)
	}
}

pub fn get_system_setting() -> Option<String>
{
	let mut config: WINHTTP_CURRENT_USER_IE_PROXY_CONFIG = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG {
		fAutoDetect: 0,
		lpszAutoConfigUrl: ptr::null_mut(),
		lpszProxy: ptr::null_mut(),
		lpszProxyBypass: ptr::null_mut(),
	};

	unsafe {
		if WinHttpGetIEProxyConfigForCurrentUser(&mut config) == 0
		{
			return None;
		}

		read_wide(config.lpszAutoConfigUrl);
		read_wide(config.lpszProxyBypass);

		read_wide(config.lpszProxy)
	}
}
