use crate::contracts::result;
use crate::settings::BUFFER_SIZE;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::path::Path;

pub fn to_hex(bytes: &[u8]) -> String
{
	bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn get_bytes_hash(bytes: &[u8]) -> String
{
	to_hex(&Sha256::digest(bytes))
}

pub fn get_file_hash(path: &Path) -> result<String>
{
	let mut file: File = File::open(path)?;
	let mut hasher: Sha256 = Sha256::new();
	let mut buffer: Vec<u8> = vec![0; BUFFER_SIZE];

	loop
	{
		let count: usize = file.read(&mut buffer)?;

		if count == 0
		{
			break;
		}

		hasher.update(&buffer[..count]);
	}

	Ok(to_hex(&hasher.finalize()))
}
