use crate::contracts::{enumitem_architecture, failure, functioninfo, pointerinfo, programimage, result, sectioninfo};
use crate::program_image::{get_file_offset, make_section, read_name, read_offset, read_u16, read_u32, read_u64};
use std::ops::Range;

const HEADER_SIZE: usize = 32;
const COMMAND_SEGMENT: u32 = 0x19;
const COMMAND_FUNCTION_STARTS: u32 = 0x26;
const COMMAND_CHAINED_FIXUPS: u32 = 0x8000_0034;
const SEGMENT_HEADER_SIZE: usize = 72;
const SECTION_SIZE: usize = 80;
const NAME_SIZE: usize = 16;
const TEXT_SEGMENT: &str = "__TEXT";
const SECTION_TYPE_MASK: u32 = 0xff;
const INSTRUCTIONS_FLAG: u32 = 0x8000_0000;
const CHAIN_HEADER_SIZE: usize = 22;
const EMPTY_PAGE: u16 = 0xffff;
const ADDRESS_FORMAT: u16 = 2;
const OFFSET_FORMAT: u16 = 6;
const TARGET_MASK: u64 = 0xf_ffff_ffff;
const NEXT_SHIFT: u32 = 51;
const NEXT_MASK: u64 = 0xfff;
const NEXT_STRIDE: usize = 4;
const BIND_FLAG: u64 = 1 << 63;

const RELEVANT_EMPTY_SECTIONS: &[u32] = &[0x1, 0xc, 0x12];
const RELEVANT_ARCHITECTURES: &[(u32, enumitem_architecture)] =
	&[(0x0100_0007, enumitem_architecture::X64), (0x0100_000c, enumitem_architecture::Arm64)];

struct layoutinfo
{
	base: u64,
	sections: Vec<sectioninfo>,
	fixups: Range<usize>,
	function_starts: Range<usize>,
}

fn read_sections(bytes: &[u8], command: usize, sections: &mut Vec<sectioninfo>) -> result<()>
{
	for index in 0..read_u32(bytes, command + 64)? as usize
	{
		let header: usize = command + SEGMENT_HEADER_SIZE + index * SECTION_SIZE;
		let flags: u32 = read_u32(bytes, header + 64)?;

		if RELEVANT_EMPTY_SECTIONS.contains(&(flags & SECTION_TYPE_MASK))
		{
			continue;
		}

		sections.push(make_section(
			bytes,
			read_name(&bytes[header..header + NAME_SIZE]),
			read_u64(bytes, header + 32)?,
			read_u32(bytes, header + 48)? as usize,
			read_offset(bytes, header + 40)?,
			flags & INSTRUCTIONS_FLAG != 0,
		)?);
	}

	Ok(())
}

fn read_data_range(bytes: &[u8], command: usize) -> result<Range<usize>>
{
	let start: usize = read_u32(bytes, command + 8)? as usize;
	let end: usize = start + read_u32(bytes, command + 12)? as usize;

	if end > bytes.len()
	{
		return Err(failure::from_message("The Discord executable is damaged: a table is outside the file"));
	}

	Ok(start..end)
}

fn read_layout(bytes: &[u8]) -> result<layoutinfo>
{
	let mut layout: layoutinfo = layoutinfo { base: 0, sections: Vec::new(), fixups: 0..0, function_starts: 0..0 };
	let mut command: usize = HEADER_SIZE;

	for _ in 0..read_u32(bytes, 16)?
	{
		match read_u32(bytes, command)?
		{
			COMMAND_SEGMENT =>
			{
				let address: u64 = read_u64(bytes, command + 24)?;

				if read_name(&bytes[command + 8..command + 8 + NAME_SIZE]) == TEXT_SEGMENT
				{
					layout.base = address;
				}

				read_sections(bytes, command, &mut layout.sections)?;
			}
			COMMAND_CHAINED_FIXUPS => layout.fixups = read_data_range(bytes, command)?,
			COMMAND_FUNCTION_STARTS => layout.function_starts = read_data_range(bytes, command)?,
			_ => (),
		}

		command += read_u32(bytes, command + 4)? as usize;
	}

	if layout.fixups.is_empty() || layout.function_starts.is_empty()
	{
		return Err(failure::from_message("The Discord executable has no pointer or function table"));
	}

	Ok(layout)
}

fn read_chain(bytes: &[u8], layout: &layoutinfo, start: u64, target_base: u64, pointers: &mut Vec<pointerinfo>) -> result<()>
{
	let mut address: u64 = start;

	loop
	{
		let value: u64 = read_u64(bytes, get_file_offset(&layout.sections, address, size_of::<u64>())?)?;
		let next: u64 = (value >> NEXT_SHIFT & NEXT_MASK) * NEXT_STRIDE as u64;

		if value & BIND_FLAG == 0
		{
			pointers.push(pointerinfo { address, target: target_base + (value & TARGET_MASK) });
		}

		if next == 0
		{
			return Ok(());
		}

		address += next;
	}
}

fn read_pointers(bytes: &[u8], layout: &layoutinfo) -> result<Vec<pointerinfo>>
{
	let image: usize = layout.fixups.start + read_u32(bytes, layout.fixups.start + 4)? as usize;
	let mut pointers: Vec<pointerinfo> = Vec::new();

	for index in 0..read_u32(bytes, image)? as usize
	{
		let offset: usize = read_u32(bytes, image + 4 + index * 4)? as usize;

		if offset == 0
		{
			continue;
		}

		let segment: usize = image + offset;
		let relevant_bases: [(u16, u64); 2] = [(ADDRESS_FORMAT, 0), (OFFSET_FORMAT, layout.base)];
		let format: u16 = read_u16(bytes, segment + 6)?;
		let (_, target_base) = relevant_bases
			.into_iter()
			.find(|(name, _)| *name == format)
			.ok_or_else(|| failure::from_message(format!("The pointer table has an unknown format: {format}")))?;
		let page_size: u64 = u64::from(read_u16(bytes, segment + 4)?);
		let segment_address: u64 = layout.base + read_u64(bytes, segment + 8)?;

		for page in 0..read_u16(bytes, segment + 20)? as usize
		{
			let start: u16 = read_u16(bytes, segment + CHAIN_HEADER_SIZE + page * 2)?;

			if start != EMPTY_PAGE
			{
				let address: u64 = segment_address + page as u64 * page_size + u64::from(start);
				read_chain(bytes, layout, address, target_base, &mut pointers)?;
			}
		}
	}

	Ok(pointers)
}

fn read_functions(bytes: &[u8], layout: &layoutinfo) -> result<Vec<functioninfo>>
{
	let mut starts: Vec<u64> = Vec::new();
	let mut address: u64 = layout.base;
	let mut delta: u64 = 0;
	let mut shift: u32 = 0;

	for byte in &bytes[layout.function_starts.clone()]
	{
		delta |= u64::from(byte & 0x7f)
			.checked_shl(shift)
			.ok_or_else(|| failure::from_message("The function table is damaged"))?;
		shift += 7;

		if byte & 0x80 != 0
		{
			continue;
		}

		if delta == 0
		{
			break;
		}

		address = address.wrapping_add(delta);
		starts.push(address);
		delta = 0;
		shift = 0;
	}

	starts.sort_unstable();
	let last: Option<u64> = layout
		.sections
		.iter()
		.filter(|section| section.is_executable)
		.map(|section| section.address + section.file_range.len() as u64)
		.max();
	let ends: Vec<u64> = starts.iter().skip(1).copied().chain(last).collect();

	Ok(starts.into_iter().zip(ends).map(|(start, end)| functioninfo { range: start..end, owner: start..end }).collect())
}

pub fn read_image(bytes: &[u8]) -> result<programimage<'_>>
{
	let machine: u32 = read_u32(bytes, 4)?;
	let (_, architecture) = RELEVANT_ARCHITECTURES
		.iter()
		.find(|(name, _)| *name == machine)
		.ok_or_else(|| failure::from_message("This is not a macOS executable for Intel or Apple Silicon"))?;
	let layout: layoutinfo = read_layout(bytes)?;
	let pointers: Vec<pointerinfo> = read_pointers(bytes, &layout)?;
	let functions: Vec<functioninfo> = read_functions(bytes, &layout)?;

	Ok(programimage::from_parts(bytes, *architecture, layout.sections, pointers, functions))
}
