use crate::contracts::{failure, result};
use std::collections::HashSet;
use std::ops::Range;

const DOS_MAGIC: u16 = 0x5a4d;
const PE_MAGIC: u32 = 0x4550;
const PE32_PLUS_MAGIC: u16 = 0x20b;
const MACHINE_X64: u16 = 0x8664;
const EXECUTABLE_FLAG: u32 = 0x2000_0000;
const HEADER_OFFSET: usize = 0x3c;
const OPTIONAL_HEADER_OFFSET: usize = 24;
const EXCEPTION_DIRECTORY_OFFSET: usize = 112 + 3 * 8;
const SECTION_SIZE: usize = 40;
const FUNCTION_ENTRY_SIZE: usize = 12;
const CHAINED_UNWIND_FLAG: u8 = 4;

#[derive(Clone, Debug)]
pub struct sectioninfo
{
	pub name: String,
	pub address: u64,
	pub is_executable: bool,
	pub file_range: Range<usize>,
}

pub struct peimage<'a>
{
	pub bytes: &'a [u8],
	pub sections: Vec<sectioninfo>,
	image_base: u64,
	functions: Range<usize>,
}

fn read_array<const N: usize>(bytes: &[u8], offset: usize) -> result<[u8; N]>
{
	offset
		.checked_add(N)
		.and_then(|end| bytes.get(offset..end))
		.and_then(|slice| slice.try_into().ok())
		.ok_or_else(|| failure::from_message("The Discord executable is damaged: data is outside the file"))
}

pub fn read_u16(bytes: &[u8], offset: usize) -> result<u16>
{
	Ok(u16::from_le_bytes(read_array(bytes, offset)?))
}

pub fn read_u32(bytes: &[u8], offset: usize) -> result<u32>
{
	Ok(u32::from_le_bytes(read_array(bytes, offset)?))
}

pub fn read_u64(bytes: &[u8], offset: usize) -> result<u64>
{
	Ok(u64::from_le_bytes(read_array(bytes, offset)?))
}

fn read_section(bytes: &[u8], header: usize, image_base: u64) -> result<sectioninfo>
{
	let name: [u8; 8] = read_array(bytes, header)?;
	let virtual_size: u32 = read_u32(bytes, header + 8)?;
	let address: u64 = image_base + u64::from(read_u32(bytes, header + 12)?);
	let size: usize = virtual_size.min(read_u32(bytes, header + 16)?) as usize;
	let start: usize = read_u32(bytes, header + 20)? as usize;

	if start + size > bytes.len()
	{
		return Err(failure::from_message("The Discord executable is damaged: a section is outside the file"));
	}

	Ok(sectioninfo {
		name: String::from_utf8_lossy(&name).trim_end_matches('\0').to_owned(),
		address,
		is_executable: read_u32(bytes, header + 36)? & EXECUTABLE_FLAG != 0,
		file_range: start..start + size,
	})
}

impl<'a> peimage<'a>
{
	pub fn from_bytes(bytes: &'a [u8]) -> result<Self>
	{
		let header: usize = read_u32(bytes, HEADER_OFFSET)? as usize;
		let optional: usize = header + OPTIONAL_HEADER_OFFSET;
		let is_supported: bool = read_u16(bytes, 0)? == DOS_MAGIC
			&& read_u32(bytes, header)? == PE_MAGIC
			&& read_u16(bytes, header + 4)? == MACHINE_X64
			&& read_u16(bytes, optional)? == PE32_PLUS_MAGIC;

		if !is_supported
		{
			return Err(failure::from_message("This is not a 64-bit Windows executable"));
		}

		let image_base: u64 = read_u64(bytes, optional + 24)?;
		let section_table: usize = optional + read_u16(bytes, header + 20)? as usize;
		let sections: Vec<sectioninfo> = (0..read_u16(bytes, header + 6)? as usize)
			.map(|index| read_section(bytes, section_table + index * SECTION_SIZE, image_base))
			.collect::<result<Vec<sectioninfo>>>()?;
		let mut image: Self = Self { bytes, sections, image_base, functions: 0..0 };
		let table: u32 = read_u32(bytes, optional + EXCEPTION_DIRECTORY_OFFSET)?;
		let table_size: usize = read_u32(bytes, optional + EXCEPTION_DIRECTORY_OFFSET + 4)? as usize;
		let table_start: usize = image.get_file_offset(image_base + u64::from(table), table_size)?;
		image.functions = table_start..table_start + table_size;

		Ok(image)
	}

	pub fn get_section(&self, name: &str) -> result<&sectioninfo>
	{
		self.sections
			.iter()
			.find(|section| section.name == name && !section.file_range.is_empty())
			.ok_or_else(|| failure::from_message(format!("The Discord executable has no {name} section")))
	}

	pub fn get_file_offset(&self, address: u64, size: usize) -> result<usize>
	{
		self.sections
			.iter()
			.find_map(|section| {
				let delta: usize = usize::try_from(address.checked_sub(section.address)?).ok()?;

				(delta.checked_add(size)? <= section.file_range.len()).then_some(section.file_range.start + delta)
			})
			.ok_or_else(|| failure::from_message("An address points outside the Discord executable"))
	}

	fn get_function_entry(&self, index: usize) -> result<(u32, u32, u32)>
	{
		let offset: usize = self.functions.start + index * FUNCTION_ENTRY_SIZE;

		Ok((read_u32(self.bytes, offset)?, read_u32(self.bytes, offset + 4)?, read_u32(self.bytes, offset + 8)?))
	}

	pub fn get_function(&self, address: u64) -> result<Range<u64>>
	{
		let target: u32 = u32::try_from(address - self.image_base).map_err(|_| failure::from_message("The address is too large"))?;
		let mut low: usize = 0;
		let mut high: usize = self.functions.len() / FUNCTION_ENTRY_SIZE;

		while low < high
		{
			let middle: usize = (low + high) / 2;

			if self.get_function_entry(middle)?.0 <= target
			{
				low = middle + 1;
			}
			else
			{
				high = middle;
			}
		}

		let index: usize = low.checked_sub(1).ok_or_else(|| failure::from_message("Could not find the function boundaries"))?;
		let (mut begin, mut end, mut unwind) = self.get_function_entry(index)?;

		if target >= end
		{
			return Err(failure::from_message("Could not find the function boundaries"));
		}

		let mut visited: HashSet<u32> = HashSet::new();

		while visited.insert(unwind)
		{
			let info: usize = self.get_file_offset(self.image_base + u64::from(unwind), 4)?;

			if self.bytes[info] >> 3 != CHAINED_UNWIND_FLAG
			{
				return Ok(self.image_base + u64::from(begin)..self.image_base + u64::from(end));
			}

			let codes: usize = (self.bytes[info + 2] as usize).next_multiple_of(2) * 2;
			begin = read_u32(self.bytes, info + 4 + codes)?;
			end = read_u32(self.bytes, info + 8 + codes)?;
			unwind = read_u32(self.bytes, info + 12 + codes)?;
		}

		Err(failure::from_message("The function table contains a loop"))
	}
}
