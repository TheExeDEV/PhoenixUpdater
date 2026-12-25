use crate::contracts::{failure, result};
use crate::platform::EXECUTABLE;
use crate::settings::{DISCORD_ORGANIZATION, MICROSOFT_ORGANIZATION};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr;
use windows_sys::Win32::Security::Cryptography::{CERT_CONTEXT, CERT_NAME_ATTR_TYPE, CertGetNameStringW, szOID_ORGANIZATION_NAME};
use windows_sys::Win32::Security::WinTrust::{
	CRYPT_PROVIDER_CERT, CRYPT_PROVIDER_DATA, CRYPT_PROVIDER_SGNR, WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0,
	WINTRUST_FILE_INFO, WTD_CACHE_ONLY_URL_RETRIEVAL, WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY,
	WTD_UI_NONE, WTHelperGetProvCertFromChain, WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrust,
};
use windows_sys::core::GUID;

const SIGNED_EXTENSIONS: &[&str] = &["exe", "dll", "node"];

unsafe fn read_organization(certificate: *const CERT_CONTEXT) -> String
{
	let mut buffer: [u16; 256] = [0; 256];
	let length: u32 = unsafe {
		CertGetNameStringW(
			certificate,
			CERT_NAME_ATTR_TYPE,
			0,
			szOID_ORGANIZATION_NAME.cast(),
			buffer.as_mut_ptr(),
			buffer.len() as u32,
		)
	};

	String::from_utf16_lossy(&buffer[..length.saturating_sub(1) as usize])
}

unsafe fn read_signer(state: windows_sys::Win32::Foundation::HANDLE) -> Option<String>
{
	unsafe {
		let provider: *mut CRYPT_PROVIDER_DATA = WTHelperProvDataFromStateData(state);

		if provider.is_null()
		{
			return None;
		}

		let signer: *mut CRYPT_PROVIDER_SGNR = WTHelperGetProvSignerFromChain(provider, 0, 0, 0);

		if signer.is_null()
		{
			return None;
		}

		let certificate: *mut CRYPT_PROVIDER_CERT = WTHelperGetProvCertFromChain(signer, 0);

		(!certificate.is_null()).then(|| read_organization((*certificate).pCert))
	}
}

pub fn get_signer(path: &Path) -> result<String>
{
	let wide_path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
	let mut file: WINTRUST_FILE_INFO = WINTRUST_FILE_INFO {
		cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
		pcwszFilePath: wide_path.as_ptr(),
		hFile: ptr::null_mut(),
		pgKnownSubject: ptr::null_mut(),
	};
	let mut data: WINTRUST_DATA = WINTRUST_DATA {
		cbStruct: size_of::<WINTRUST_DATA>() as u32,
		dwUIChoice: WTD_UI_NONE,
		fdwRevocationChecks: WTD_REVOKE_NONE,
		dwUnionChoice: WTD_CHOICE_FILE,
		Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
		dwStateAction: WTD_STATEACTION_VERIFY,
		dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL,
		..Default::default()
	};
	let mut action: GUID = WINTRUST_ACTION_GENERIC_VERIFY_V2;

	let (status, signer): (i32, Option<String>) = unsafe {
		let status: i32 = WinVerifyTrust(ptr::null_mut(), &mut action, ptr::from_mut(&mut data).cast());
		let signer: Option<String> = read_signer(data.hWVTStateData);
		data.dwStateAction = WTD_STATEACTION_CLOSE;
		WinVerifyTrust(ptr::null_mut(), &mut action, ptr::from_mut(&mut data).cast());

		(status, signer)
	};

	signer
		.filter(|_| status == 0)
		.ok_or_else(|| failure::from_message(format!("No valid signature: {} (code {status:#010x})", path.display())))
}

pub fn is_signed_type(name: &str) -> bool
{
	Path::new(name)
		.extension()
		.and_then(|extension| extension.to_str())
		.is_some_and(|extension| SIGNED_EXTENSIONS.contains(&extension.to_lowercase().as_str()))
}

pub fn is_signer_trusted(name: &str, signer: &str) -> bool
{
	signer == DISCORD_ORGANIZATION || (signer == MICROSOFT_ORGANIZATION && name != EXECUTABLE)
}

pub fn check_signature(directory: &Path, name: &str) -> result<()>
{
	let signer: String = get_signer(&directory.join(name))?;

	if !is_signer_trusted(name, &signer)
	{
		return Err(failure::from_message(format!("{name} is signed by an unexpected publisher: {signer:?}")));
	}

	Ok(())
}
