use crate::contracts::{enumitem_architecture, failure, functioninfo, patchinfo, programimage, result, sectioninfo};
use crate::program_image::{get_file_offset, read_image, read_u32, read_u64};
use memchr::{memchr_iter, memmem};
use std::collections::{BTreeSet, HashSet};

type finder = fn(&[u8], u64, &HashSet<u64>) -> result<Vec<u64>>;

const EXPERIMENT_MARKER: &[u8] = b"-phoenix-app-access";
const DESKTOP_SUFFIX: &[u8] = b"-desktop";
const DATE_PATTERN: &[u8] = b"0000-00";
const POINTER_SIZE: u64 = 8;
const SLICE_SIZE: u64 = 16;
const MAX_TREATMENTS: u64 = 16;
const MAX_GATES: usize = 4;

const LEA_OPCODE: u8 = 0x8d;
const LEA_LENGTH: usize = 7;
const LEA_PREFIXES: [u8; 2] = [0x48, 0x4c];

const INSTRUCTION_SIZE: usize = 4;
const PAGE_MASK: u64 = !0xfff;
const PAGE_INSTRUCTION: u32 = 0x9000_0000;
const PAGE_INSTRUCTION_MASK: u32 = 0x9f00_0000;
const ADD_INSTRUCTION: u32 = 0x9100_0000;
const ADD_INSTRUCTION_MASK: u32 = 0xffc0_0000;
const REGISTER_MASK: u32 = 0x1f;
const ADD_DISTANCE: usize = 16;

const RELEVANT_ARCHITECTURES: &[(enumitem_architecture, finder, &[u8])] = &[
	(enumitem_architecture::X64, find_x64_references, &[0xb0, 0x01, 0xc3]),
	(enumitem_architecture::Arm64, find_arm64_references, &[0x20, 0x00, 0x80, 0x52, 0xc0, 0x03, 0x5f, 0xd6]),
];

fn is_date(bytes: &[u8]) -> bool
{
	bytes.iter().zip(DATE_PATTERN).all(|(byte, pattern)| if *pattern == b'0' { byte.is_ascii_digit() } else { byte == pattern })
}

fn find_section_names(bytes: &[u8], section_address: u64, names: &mut HashSet<(u64, u64)>)
{
	for marker in memmem::find_iter(bytes, EXPERIMENT_MARKER)
	{
		let Some(start) = marker.checked_sub(DATE_PATTERN.len())
		else
		{
			continue;
		};

		if !is_date(&bytes[start..marker])
		{
			continue;
		}

		let end: usize = marker + EXPERIMENT_MARKER.len();
		let address: u64 = section_address + start as u64;
		names.insert((address, (end - start) as u64));

		if bytes[end..].starts_with(DESKTOP_SUFFIX)
		{
			names.insert((address, (end - start + DESKTOP_SUFFIX.len()) as u64));
		}
	}
}

fn find_experiment_names(image: &programimage<'_>) -> HashSet<(u64, u64)>
{
	let mut names: HashSet<(u64, u64)> = HashSet::new();

	for section in image.sections.iter().filter(|section| !section.is_executable)
	{
		find_section_names(&image.bytes[section.file_range.clone()], section.address, &mut names);
	}

	names
}

fn read_length(image: &programimage<'_>, pointer: u64) -> Option<u64>
{
	let offset: usize = get_file_offset(&image.sections, pointer + POINTER_SIZE, POINTER_SIZE as usize).ok()?;

	read_u64(image.bytes, offset).ok()
}

fn find_definitions(image: &programimage<'_>, names: &HashSet<(u64, u64)>) -> HashSet<u64>
{
	let addresses: HashSet<u64> = names.iter().map(|(address, _)| *address).collect();

	image
		.pointers
		.iter()
		.filter(|pointer| addresses.contains(&pointer.target))
		.filter(|pointer| read_length(image, pointer.address).is_some_and(|length| names.contains(&(pointer.target, length))))
		.filter_map(|pointer| pointer.address.checked_sub(SLICE_SIZE))
		.filter(|start| image.get_pointer(*start).is_some())
		.filter(|start| read_length(image, *start).is_some_and(|count| (1..=MAX_TREATMENTS).contains(&count)))
		.collect()
}

fn find_x64_references(bytes: &[u8], address: u64, targets: &HashSet<u64>) -> result<Vec<u64>>
{
	let mut references: Vec<u64> = Vec::new();

	for opcode in memchr_iter(LEA_OPCODE, bytes)
	{
		if opcode == 0 || opcode + LEA_LENGTH - 1 > bytes.len()
		{
			continue;
		}

		if !LEA_PREFIXES.contains(&bytes[opcode - 1]) || bytes[opcode + 1] & 0xc7 != 5
		{
			continue;
		}

		let start: u64 = address + opcode as u64 - 1;
		let displacement: i64 = i64::from(read_u32(bytes, opcode + 2)?.cast_signed());

		if targets.contains(&(start + LEA_LENGTH as u64).wrapping_add_signed(displacement))
		{
			references.push(start);
		}
	}

	Ok(references)
}

fn get_page(instruction: u32, address: u64) -> Option<u64>
{
	if instruction & PAGE_INSTRUCTION_MASK != PAGE_INSTRUCTION
	{
		return None;
	}

	let pages: u32 = (instruction >> 5 & 0x7_ffff) << 2 | instruction >> 29 & 3;
	let displacement: i64 = i64::from((pages << 11).cast_signed() >> 11) << 12;

	Some((address & PAGE_MASK).wrapping_add_signed(displacement))
}

fn find_arm64_references(bytes: &[u8], address: u64, targets: &HashSet<u64>) -> result<Vec<u64>>
{
	let pages: HashSet<u64> = targets.iter().map(|target| target & PAGE_MASK).collect();
	let instructions: Vec<u32> =
		bytes.as_chunks::<INSTRUCTION_SIZE>().0.iter().map(|chunk| u32::from_le_bytes(*chunk)).collect();
	let mut references: Vec<u64> = Vec::new();

	for (index, instruction) in instructions.iter().enumerate()
	{
		let start: u64 = address + (index * INSTRUCTION_SIZE) as u64;
		let Some(page) = get_page(*instruction, start).filter(|page| pages.contains(page))
		else
		{
			continue;
		};
		let is_reference: bool = instructions[index + 1..].iter().take(ADD_DISTANCE).any(|add| {
			add & ADD_INSTRUCTION_MASK == ADD_INSTRUCTION
				&& add >> 5 & REGISTER_MASK == instruction & REGISTER_MASK
				&& targets.contains(&(page + u64::from(add >> 10 & 0xfff)))
		});

		if is_reference
		{
			references.push(start);
		}
	}

	Ok(references)
}

pub fn find_gates(bytes: &[u8]) -> result<Vec<patchinfo>>
{
	let image: programimage<'_> = read_image(bytes)?;
	let (_, find_references, return_true) = RELEVANT_ARCHITECTURES
		.iter()
		.find(|(name, _, _)| *name == image.architecture)
		.ok_or_else(|| failure::from_message("This processor is not supported"))?;
	let definitions: HashSet<u64> = find_definitions(&image, &find_experiment_names(&image));
	let code: Vec<&sectioninfo> = image.sections.iter().filter(|section| section.is_executable).collect();
	let mut gates: BTreeSet<usize> = BTreeSet::new();

	for section in &code
	{
		for reference in find_references(&bytes[section.file_range.clone()], section.address, &definitions)?
		{
			let function: &functioninfo = image.get_function(reference)?;
			let offset: usize = get_file_offset(&image.sections, function.owner.start, return_true.len())?;
			let is_code: bool = code.iter().any(|section| section.file_range.contains(&offset));

			if !is_code || function.owner.end - function.owner.start < return_true.len() as u64
			{
				return Err(failure::from_message("The access check is in an unexpected place"));
			}

			gates.insert(offset);
		}
	}

	if gates.is_empty() || gates.len() > MAX_GATES
	{
		return Err(failure::from_message(format!(
			"This Discord build is not supported: found {} access checks, expected 1 to {MAX_GATES}",
			gates.len()
		)));
	}

	Ok(gates
		.into_iter()
		.map(|offset| patchinfo {
			offset,
			original: bytes[offset..offset + return_true.len()].to_vec(),
			patched: return_true.to_vec(),
		})
		.collect())
}

fn apply_bytes(bytes: &mut [u8], offset: usize, expected: &[u8], replacement: &[u8]) -> result<()>
{
	let target: &mut [u8] = offset
		.checked_add(expected.len())
		.and_then(|end| bytes.get_mut(offset..end))
		.filter(|target| *target == expected && expected.len() == replacement.len())
		.ok_or_else(|| failure::from_message("The file contents are not what was expected"))?;
	target.copy_from_slice(replacement);

	Ok(())
}

pub fn apply_patches(bytes: &mut [u8], patches: &[patchinfo]) -> result<()>
{
	patches.iter().try_for_each(|patch| apply_bytes(bytes, patch.offset, &patch.original, &patch.patched))
}

pub fn rem_patches(bytes: &mut [u8], patches: &[patchinfo]) -> result<()>
{
	patches.iter().try_for_each(|patch| apply_bytes(bytes, patch.offset, &patch.patched, &patch.original))
}
