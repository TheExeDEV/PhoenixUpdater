use crate::contracts::{enumitem_architecture, failure, functioninfo, pointerinfo, programimage, result, sectioninfo};
use crate::program_image::{get_file_offset, get_section, make_section, read_name, read_offset, read_u16, read_u32, read_u64};
use std::ops::Range;

const CLASS_64_LITTLE_ENDIAN: u16 = 0x0102;
const MACHINE_X64: u16 = 62;
const SECTION_SIZE: usize = 64;
const EMPTY_SECTION_TYPE: u32 = 8;
const ALLOCATED_FLAG: u64 = 2;
const EXECUTABLE_FLAG: u64 = 4;
const RELOCATIONS_SECTION: &str = ".rela.dyn";
const RELOCATION_SIZE: usize = 24;
const RELATIVE_RELOCATION: u64 = 8;
const FUNCTIONS_SECTION: &str = ".eh_frame_hdr";
const FUNCTIONS_FORMAT: u32 = 0x3b03_1b01;
const FUNCTIONS_HEADER_SIZE: usize = 12;
const FUNCTION_ENTRY_SIZE: usize = 8;
const FRAME_SIZE: usize = 16;
const FRAME_LENGTH_OFFSET: usize = 12;

fn read_section(bytes: &[u8], header: usize, names: usize) -> result<Option<sectioninfo>>
{
	let flags: u64 = read_u64(bytes, header + 8)?;

	if flags & ALLOCATED_FLAG == 0 || read_u32(bytes, header + 4)? == EMPTY_SECTION_TYPE
	{
		return Ok(None);
	}

	let name: &[u8] = bytes.get(names + read_u32(bytes, header)? as usize..).unwrap_or_default();

	make_section(
		bytes,
		read_name(name),
		read_u64(bytes, header + 16)?,
		read_offset(bytes, header + 24)?,
		read_offset(bytes, header + 32)?,
		flags & EXECUTABLE_FLAG != 0,
	)
	.map(Some)
}

fn read_pointers(bytes: &[u8], relocations: &sectioninfo) -> result<Vec<pointerinfo>>
{
	let mut pointers: Vec<pointerinfo> = Vec::new();

	for index in 0..relocations.file_range.len() / RELOCATION_SIZE
	{
		let entry: usize = relocations.file_range.start + index * RELOCATION_SIZE;

		if read_u64(bytes, entry + 8)? == RELATIVE_RELOCATION
		{
			pointers.push(pointerinfo { address: read_u64(bytes, entry)?, target: read_u64(bytes, entry + 16)? });
		}
	}

	Ok(pointers)
}

fn read_functions(bytes: &[u8], sections: &[sectioninfo]) -> result<Vec<functioninfo>>
{
	let table: &sectioninfo = get_section(sections, FUNCTIONS_SECTION)?;
	let start: usize = table.file_range.start;

	if read_u32(bytes, start)? != FUNCTIONS_FORMAT
	{
		return Err(failure::from_message("The function table has an unknown format"));
	}

	(0..read_u32(bytes, start + 8)? as usize)
		.map(|index| {
			let entry: usize = start + FUNCTIONS_HEADER_SIZE + index * FUNCTION_ENTRY_SIZE;
			let address: u64 = table.address.wrapping_add_signed(i64::from(read_u32(bytes, entry)?.cast_signed()));
			let frame: u64 = table.address.wrapping_add_signed(i64::from(read_u32(bytes, entry + 4)?.cast_signed()));
			let frame_offset: usize = get_file_offset(sections, frame, FRAME_SIZE)?;
			let length: u64 = u64::from(read_u32(bytes, frame_offset + FRAME_LENGTH_OFFSET)?);
			let range: Range<u64> = address..address.saturating_add(length);

			Ok(functioninfo { range: range.clone(), owner: range })
		})
		.collect()
}

pub fn read_image(bytes: &[u8]) -> result<programimage<'_>>
{
	if read_u16(bytes, 4)? != CLASS_64_LITTLE_ENDIAN || read_u16(bytes, 18)? != MACHINE_X64
	{
		return Err(failure::from_message("This is not a 64-bit Linux executable for x64"));
	}

	let table: usize = read_offset(bytes, 40)?;
	let names: usize = read_offset(bytes, table + read_u16(bytes, 62)? as usize * SECTION_SIZE + 24)?;
	let sections: Vec<sectioninfo> = (0..read_u16(bytes, 60)? as usize)
		.filter_map(|index| read_section(bytes, table + index * SECTION_SIZE, names).transpose())
		.collect::<result<Vec<sectioninfo>>>()?;
	let pointers: Vec<pointerinfo> = read_pointers(bytes, get_section(&sections, RELOCATIONS_SECTION)?)?;
	let functions: Vec<functioninfo> = read_functions(bytes, &sections)?;

	Ok(programimage::from_parts(bytes, enumitem_architecture::X64, sections, pointers, functions))
}
