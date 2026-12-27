use crate::contracts::{enumitem_architecture, failure, patchinfo, programimage, result};
use crate::program_image::{read_image, read_u32};
use memchr::memmem;
use std::collections::BTreeMap;
use std::ops::Range;

type finder = fn(&[u8], u32) -> Vec<usize>;
type reader = fn(&[u8], usize) -> Option<patchinfo>;

const WARNING_PERIOD: u32 = 7 * 24 * 60 * 60 * 1000;
const BUILD_LIFETIME: u32 = 2 * WARNING_PERIOD;
const SWITCH_DISTANCE: usize = 384;
const SWITCH_COUNT: usize = 2;
const SWITCH_FIELD: u8 = 0x11;

const COMPARE_OPCODE: u8 = 0x80;
const COMPARE_REGISTERS: Range<u8> = 0x78..0x80;
const COMPARE_LENGTH: usize = 4;
const JUMP_IF_EQUAL: u8 = 0x74;
const JUMP_IF_NOT_EQUAL: u8 = 0x75;
const JUMP_ALWAYS: u8 = 0xeb;
const X64_NOP: u8 = 0x90;

const INSTRUCTION_SIZE: usize = 4;
const REGISTER_MASK: u32 = 0x1f;
const MOVE_INSTRUCTION: u32 = 0x5280_0000;
const MOVE_HIGH_INSTRUCTION: u32 = 0x72a0_0000;
const LOAD_INSTRUCTION: u32 = 0x3940_0000 | (SWITCH_FIELD as u32) << 10;
const LOAD_INSTRUCTION_MASK: u32 = 0xffff_fc00;
const TEST_INSTRUCTION: u32 = 0x3600_0000;
const TEST_INSTRUCTION_MASK: u32 = 0xfff8_0000;
const ARM64_NOP: u32 = 0xd503_201f;

const RELEVANT_ARCHITECTURES: &[(enumitem_architecture, finder, reader)] = &[
	(enumitem_architecture::X64, find_x64_constants, read_x64_switch),
	(enumitem_architecture::Arm64, find_arm64_constants, read_arm64_switch),
];

fn find_x64_constants(bytes: &[u8], value: u32) -> Vec<usize>
{
	memmem::find_iter(bytes, &value.to_le_bytes()).collect()
}

fn find_arm64_constants(bytes: &[u8], value: u32) -> Vec<usize>
{
	let low: u32 = MOVE_INSTRUCTION | (value & 0xffff) << 5;
	let high: u32 = MOVE_HIGH_INSTRUCTION | (value >> 16) << 5;
	let instructions: &[[u8; INSTRUCTION_SIZE]] = bytes.as_chunks::<INSTRUCTION_SIZE>().0;

	instructions
		.array_windows()
		.enumerate()
		.filter(|(_, [first, second])| {
			let first: u32 = u32::from_le_bytes(*first);

			first & !REGISTER_MASK == low && u32::from_le_bytes(*second) == high | first & REGISTER_MASK
		})
		.map(|(index, _)| index * INSTRUCTION_SIZE)
		.collect()
}

fn read_x64_switch(bytes: &[u8], start: usize) -> Option<patchinfo>
{
	let [opcode, register, field, value, jump, distance] = *bytes.get(start..)?.first_chunk()?;

	if opcode != COMPARE_OPCODE || !COMPARE_REGISTERS.contains(&register) || field != SWITCH_FIELD || value != 0
	{
		return None;
	}

	let patched: [u8; 2] = match jump
	{
		JUMP_IF_EQUAL => [X64_NOP, X64_NOP],
		JUMP_IF_NOT_EQUAL => [JUMP_ALWAYS, distance],
		_ => return None,
	};

	Some(patchinfo { offset: start + COMPARE_LENGTH, original: vec![jump, distance], patched: patched.to_vec() })
}

fn read_arm64_switch(bytes: &[u8], start: usize) -> Option<patchinfo>
{
	if !start.is_multiple_of(INSTRUCTION_SIZE)
	{
		return None;
	}

	let offset: usize = start + INSTRUCTION_SIZE;
	let load: u32 = read_u32(bytes, start).ok()?;
	let test: u32 = read_u32(bytes, offset).ok()?;
	let is_switch: bool = load & LOAD_INSTRUCTION_MASK == LOAD_INSTRUCTION
		&& test & (TEST_INSTRUCTION_MASK | REGISTER_MASK) == TEST_INSTRUCTION | load & REGISTER_MASK;

	is_switch.then(|| patchinfo {
		offset,
		original: test.to_le_bytes().to_vec(),
		patched: ARM64_NOP.to_le_bytes().to_vec(),
	})
}

pub fn find_switches(bytes: &[u8]) -> result<Vec<patchinfo>>
{
	let image: programimage<'_> = read_image(bytes)?;
	let (_, find_constants, read_switch) = RELEVANT_ARCHITECTURES
		.iter()
		.find(|(name, _, _)| *name == image.architecture)
		.ok_or_else(|| failure::from_message("This processor is not supported"))?;
	let mut switches: BTreeMap<usize, patchinfo> = BTreeMap::new();

	for section in image.sections.iter().filter(|section| section.is_executable)
	{
		let code: &[u8] = &bytes[section.file_range.clone()];
		let warnings: Vec<usize> = find_constants(code, WARNING_PERIOD);

		for lifetime in find_constants(code, BUILD_LIFETIME)
		{
			let found = (lifetime.saturating_sub(SWITCH_DISTANCE)..lifetime)
				.filter(|start| warnings.iter().any(|warning| (lifetime..start + SWITCH_DISTANCE).contains(warning)))
				.filter_map(|start| read_switch(code, start))
				.map(|patch| patchinfo { offset: section.file_range.start + patch.offset, ..patch })
				.map(|patch| (patch.offset, patch));
			switches.extend(found);
		}
	}

	if switches.len() != SWITCH_COUNT
	{
		return Err(failure::from_message(format!("found {} timer switches, expected {SWITCH_COUNT}", switches.len())));
	}

	Ok(switches.into_values().collect())
}
