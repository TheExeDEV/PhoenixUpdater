use crate::contracts::{enumitem_architecture, failure, functioninfo, pointerinfo, programimage, result, sectioninfo};
use crate::{elf_image, mach_image, pe_image};

type reader = for<'a> fn(&'a [u8]) -> result<programimage<'a>>;

const RELEVANT_FORMATS: &[(&[u8], reader)] = &[
	(b"MZ", pe_image::read_image),
	(b"\x7fELF", elf_image::read_image),
	(&[0xcf, 0xfa, 0xed, 0xfe], mach_image::read_image),
];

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

pub fn read_offset(bytes: &[u8], offset: usize) -> result<usize>
{
	usize::try_from(read_u64(bytes, offset)?)
		.map_err(|_| failure::from_message("The Discord executable is damaged: an offset is too large"))
}

pub fn read_name(bytes: &[u8]) -> String
{
	String::from_utf8_lossy(bytes.split(|byte| *byte == 0).next().unwrap_or_default()).into_owned()
}

pub fn make_section(bytes: &[u8], name: String, address: u64, start: usize, size: usize, is_executable: bool) -> result<sectioninfo>
{
	let end: usize = start
		.checked_add(size)
		.filter(|end| *end <= bytes.len() && address.checked_add(size as u64).is_some())
		.ok_or_else(|| failure::from_message("The Discord executable is damaged: a section is outside the file"))?;

	Ok(sectioninfo { name, address, is_executable, file_range: start..end })
}

pub fn get_section<'a>(sections: &'a [sectioninfo], name: &str) -> result<&'a sectioninfo>
{
	sections
		.iter()
		.find(|section| section.name == name && !section.file_range.is_empty())
		.ok_or_else(|| failure::from_message(format!("The Discord executable has no {name} section")))
}

pub fn get_file_offset(sections: &[sectioninfo], address: u64, size: usize) -> result<usize>
{
	sections
		.iter()
		.find_map(|section| {
			let delta: usize = usize::try_from(address.checked_sub(section.address)?).ok()?;

			(delta.checked_add(size)? <= section.file_range.len()).then_some(section.file_range.start + delta)
		})
		.ok_or_else(|| failure::from_message("An address points outside the Discord executable"))
}

pub fn read_image(bytes: &[u8]) -> result<programimage<'_>>
{
	let (_, read) = RELEVANT_FORMATS
		.iter()
		.find(|(magic, _)| bytes.starts_with(magic))
		.ok_or_else(|| failure::from_message("The Discord executable has an unknown format"))?;

	read(bytes)
}

impl<'a> programimage<'a>
{
	pub fn from_parts(
		bytes: &'a [u8],
		architecture: enumitem_architecture,
		sections: Vec<sectioninfo>,
		mut pointers: Vec<pointerinfo>,
		mut functions: Vec<functioninfo>,
	) -> Self
	{
		pointers.sort_unstable_by_key(|pointer| pointer.address);
		functions.sort_unstable_by_key(|function| function.range.start);

		Self { bytes, architecture, sections, pointers, functions }
	}

	pub fn get_pointer(&self, address: u64) -> Option<u64>
	{
		let index: usize = self.pointers.binary_search_by_key(&address, |pointer| pointer.address).ok()?;

		Some(self.pointers[index].target)
	}

	pub fn get_function(&self, address: u64) -> result<&functioninfo>
	{
		self.functions[..self.functions.partition_point(|function| function.range.start <= address)]
			.last()
			.filter(|function| function.range.contains(&address))
			.ok_or_else(|| failure::from_message("Could not find the function boundaries"))
	}
}
