use crate::contracts::{failure, patchinfo, result};
use crate::pe_image::{peimage, read_u32, read_u64, sectioninfo};
use memchr::{memchr_iter, memmem};
use std::collections::{BTreeSet, HashSet};
use std::ops::Range;

const EXPERIMENT_MARKER: &[u8] = b"-phoenix-app-access";
const DESKTOP_SUFFIX: &[u8] = b"-desktop";
const DATE_PATTERN: &[u8] = b"0000-00";
const POINTER_SIZE: usize = 8;
const SLICE_SIZE: usize = 16;
const MAX_TREATMENTS: u64 = 16;
const MAX_GATES: usize = 4;
const LEA_OPCODE: u8 = 0x8d;
const LEA_LENGTH: usize = 7;
const LEA_PREFIXES: [u8; 2] = [0x48, 0x4c];
const RETURN_TRUE: [u8; 3] = [0xb0, 0x01, 0xc3];

fn is_date(bytes: &[u8]) -> bool
{
	bytes.iter().zip(DATE_PATTERN).all(|(byte, pattern)| if *pattern == b'0' { byte.is_ascii_digit() } else { byte == pattern })
}

fn find_experiment_names(image: &peimage<'_>, constants: &sectioninfo) -> HashSet<(u64, u64)>
{
	let bytes: &[u8] = &image.bytes[constants.file_range.clone()];
	let mut names: HashSet<(u64, u64)> = HashSet::new();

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
		let address: u64 = constants.address + start as u64;
		names.insert((address, (end - start) as u64));

		if bytes[end..].starts_with(DESKTOP_SUFFIX)
		{
			names.insert((address, (end - start + DESKTOP_SUFFIX.len()) as u64));
		}
	}

	names
}

fn find_definitions(image: &peimage<'_>, constants: &sectioninfo, names: &HashSet<(u64, u64)>) -> result<HashSet<u64>>
{
	let mut definitions: HashSet<u64> = HashSet::new();
	let addresses: Range<u64> = constants.address..constants.address + constants.file_range.len() as u64;

	for offset in (constants.file_range.start + SLICE_SIZE..constants.file_range.end.saturating_sub(SLICE_SIZE - 1)).step_by(POINTER_SIZE)
	{
		let pointer: u64 = read_u64(image.bytes, offset)?;

		if !addresses.contains(&pointer) || !names.contains(&(pointer, read_u64(image.bytes, offset + POINTER_SIZE)?))
		{
			continue;
		}

		let start: usize = offset - SLICE_SIZE;
		let treatments: u64 = read_u64(image.bytes, start)?;
		let treatment_count: u64 = read_u64(image.bytes, start + POINTER_SIZE)?;

		if addresses.contains(&treatments) && (1..=MAX_TREATMENTS).contains(&treatment_count)
		{
			definitions.insert(constants.address + (start - constants.file_range.start) as u64);
		}
	}

	Ok(definitions)
}

fn find_references(image: &peimage<'_>, code: &sectioninfo, targets: &HashSet<u64>) -> result<Vec<u64>>
{
	let bytes: &[u8] = &image.bytes[code.file_range.clone()];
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

		let start: u64 = code.address + opcode as u64 - 1;
		let displacement: i64 = i64::from(read_u32(bytes, opcode + 2)?.cast_signed());

		if targets.contains(&(start + LEA_LENGTH as u64).wrapping_add_signed(displacement))
		{
			references.push(start);
		}
	}

	Ok(references)
}

pub fn find_gates(bytes: &[u8]) -> result<Vec<patchinfo>>
{
	let image: peimage<'_> = peimage::from_bytes(bytes)?;
	let constants: &sectioninfo = image.get_section(".rdata")?;
	let code: &sectioninfo = image.get_section(".text")?;
	let names: HashSet<(u64, u64)> = find_experiment_names(&image, constants);
	let definitions: HashSet<u64> = find_definitions(&image, constants, &names)?;
	let mut gates: BTreeSet<usize> = BTreeSet::new();

	for reference in find_references(&image, code, &definitions)?
	{
		let function: Range<u64> = image.get_function(reference)?;
		let offset: usize = image.get_file_offset(function.start, RETURN_TRUE.len())?;

		if !code.file_range.contains(&offset) || function.end - function.start < RETURN_TRUE.len() as u64
		{
			return Err(failure::from_message("The access check is in an unexpected place"));
		}

		gates.insert(offset);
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
			original: bytes[offset..offset + RETURN_TRUE.len()].to_vec(),
			patched: RETURN_TRUE.to_vec(),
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
