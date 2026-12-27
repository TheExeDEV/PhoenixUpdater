use serde::{Deserialize, Serialize};
use std::fmt::{Display, Formatter};
use std::ops::Range;

#[derive(Debug)]
pub struct failure
{
	pub message: String,
}

pub type result<T> = Result<T, failure>;

#[derive(Clone, Debug)]
pub struct packageinfo
{
	pub version: String,
	pub url: String,
	pub sha256: String,
	pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct patchinfo
{
	pub offset: usize,
	pub original: Vec<u8>,
	pub patched: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct fileinfo
{
	pub path: String,
	pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct installinfo
{
	pub version: String,
	pub package_sha256: String,
	pub files: Vec<fileinfo>,
	pub patches: Vec<patchinfo>,
	#[serde(default)]
	pub signed: Vec<fileinfo>,
	#[serde(default)]
	pub revision: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum enumitem_architecture
{
	X64,
	Arm64,
}

#[derive(Clone, Debug)]
pub struct sectioninfo
{
	pub name: String,
	pub address: u64,
	pub is_executable: bool,
	pub file_range: Range<usize>,
}

#[derive(Clone, Copy, Debug)]
pub struct pointerinfo
{
	pub address: u64,
	pub target: u64,
}

#[derive(Clone, Debug)]
pub struct functioninfo
{
	pub range: Range<u64>,
	pub owner: Range<u64>,
}

pub struct programimage<'a>
{
	pub bytes: &'a [u8],
	pub architecture: enumitem_architecture,
	pub sections: Vec<sectioninfo>,
	pub pointers: Vec<pointerinfo>,
	pub functions: Vec<functioninfo>,
}

impl failure
{
	pub fn from_message(message: impl Into<String>) -> Self
	{
		Self { message: message.into() }
	}

	pub fn from_io(context: &str, error: &std::io::Error) -> Self
	{
		Self::from_message(format!("{context}: {}", get_io_message(error)))
	}
}

fn get_io_message(error: &std::io::Error) -> String
{
	if let Some(code) = error.raw_os_error()
	{
		return format!("{} (os error {code})", error.kind());
	}

	match error.get_ref().and_then(|inner| inner.downcast_ref::<ureq::Error>())
	{
		Some(ureq::Error::Io(inner)) => get_io_message(inner),
		_ => error.to_string(),
	}
}

impl Display for failure
{
	fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result
	{
		formatter.write_str(&self.message)
	}
}

impl std::error::Error for failure {}

impl From<std::io::Error> for failure
{
	fn from(error: std::io::Error) -> Self
	{
		Self::from_io("File or disk error", &error)
	}
}

impl From<serde_json::Error> for failure
{
	fn from(error: serde_json::Error) -> Self
	{
		Self::from_message(format!("Unexpected data format: {error}"))
	}
}

impl From<ureq::Error> for failure
{
	fn from(error: ureq::Error) -> Self
	{
		const CONTEXT: &str = "Could not reach the Discord server";

		match error
		{
			ureq::Error::Io(inner) => Self::from_io(CONTEXT, &inner),
			other => Self::from_message(format!("{CONTEXT}: {other}")),
		}
	}
}
