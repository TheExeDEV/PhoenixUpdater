use crate::contracts::{enumitem_architecture, failure, functioninfo, pointerinfo, programimage, result, sectioninfo};
use crate::program_image::{get_file_offset, get_section, make_section, read_name, read_u16, read_u32, read_u64};
use std::collections::HashSet;
use std::ops::Range;

const PE_MAGIC: u32 = 0x4550;
const PE32_PLUS_MAGIC: u16 = 0x20b;
const MACHINE_X64: u16 = 0x8664;
const EXECUTABLE_FLAG: u32 = 0x2000_0000;
const HEADER_OFFSET: usize = 0x3c;
const OPTIONAL_HEADER_OFFSET: usize = 24;
const EXCEPTION_DIRECTORY_OFFSET: usize = 112 + 3 * 8;
const SECTION_SIZE: usize = 40;
const SECTION_NAME_SIZE: usize = 8;
const FUNCTION_ENTRY_SIZE: usize = 12;
const CHAINED_UNWIND_FLAG: u8 = 4;
const POINTER_SIZE: usize = 8;
const CONSTANTS_SECTION: &str = ".rdata";

fn read_section(bytes: &[u8], header: usize, image_base: u64) -> result<sectioninfo>
{
	let size: u32 = read_u32(bytes, header + 8)?.min(read_u32(bytes, header + 16)?);

	make_section(
		bytes,
		read_name(&bytes[header..header + SECTION_NAME_SIZE]),
		image_base + u64::from(read_u32(bytes, header + 12)?),
		read_u32(bytes, header + 20)? as usize,
		size as usize,
		read_u32(bytes, header + 36)? & EXECUTABLE_FLAG != 0,
	)
}

fn read_pointers(bytes: &[u8], constants: &sectioninfo) -> result<Vec<pointerinfo>>
{
	let addresses: Range<u64> = constants.address..constants.address + constants.file_range.len() as u64;
	let mut pointers: Vec<pointerinfo> = Vec::new();

	for delta in (0..constants.file_range.len() / POINTER_SIZE * POINTER_SIZE).step_by(POINTER_SIZE)
	{
		let target: u64 = read_u64(bytes, constants.file_range.start + delta)?;

		if addresses.contains(&target)
		{
			pointers.push(pointerinfo { address: constants.address + delta as u64, target });
		}
	}

	Ok(pointers)
}

fn read_function(bytes: &[u8], sections: &[sectioninfo], image_base: u64, entry: usize) -> result<functioninfo>
{
	let range: Range<u32> = read_u32(bytes, entry)?..read_u32(bytes, entry + 4)?;
	let mut owner: Range<u32> = range.clone();
	let mut unwind: u32 = read_u32(bytes, entry + 8)?;
	let mut visited: HashSet<u32> = HashSet::new();

	while visited.insert(unwind)
	{
		let info: usize = get_file_offset(sections, image_base + u64::from(unwind), 4)?;

		if bytes[info] >> 3 != CHAINED_UNWIND_FLAG
		{
			return Ok(functioninfo {
				range: image_base + u64::from(range.start)..image_base + u64::from(range.end),
				owner: image_base + u64::from(owner.start)..image_base + u64::from(owner.end),
			});
		}

		let codes: usize = (bytes[info + 2] as usize).next_multiple_of(2) * 2;
		owner = read_u32(bytes, info + 4 + codes)?..read_u32(bytes, info + 8 + codes)?;
		unwind = read_u32(bytes, info + 12 + codes)?;
	}

	Err(failure::from_message("The function table contains a loop"))
}

pub fn read_image(bytes: &[u8]) -> result<programimage<'_>>
{
	let header: usize = read_u32(bytes, HEADER_OFFSET)? as usize;
	let optional: usize = header + OPTIONAL_HEADER_OFFSET;
	let is_supported: bool = read_u32(bytes, header)? == PE_MAGIC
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
	let table: u32 = read_u32(bytes, optional + EXCEPTION_DIRECTORY_OFFSET)?;
	let table_size: usize = read_u32(bytes, optional + EXCEPTION_DIRECTORY_OFFSET + 4)? as usize;
	let table_start: usize = get_file_offset(&sections, image_base + u64::from(table), table_size)?;
	let functions: Vec<functioninfo> = (0..table_size / FUNCTION_ENTRY_SIZE)
		.map(|index| read_function(bytes, &sections, image_base, table_start + index * FUNCTION_ENTRY_SIZE))
		.collect::<result<Vec<functioninfo>>>()?;
	let pointers: Vec<pointerinfo> = read_pointers(bytes, get_section(&sections, CONSTANTS_SECTION)?)?;

	Ok(programimage::from_parts(bytes, enumitem_architecture::X64, sections, pointers, functions))
}
