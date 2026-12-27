use phoenix_updater::contracts::patchinfo;
use phoenix_updater::{build_timer, gate_patch};

const NAME: &str = "2026-12-phoenix-app-access-desktop";
const FUNCTION_SIZE: usize = 0x40;
const TEXT_OFFSET: usize = 0x1000;
const CONSTANTS_OFFSET: usize = 0x2000;
const DATA_OFFSET: usize = 0x3000;
const TABLES_OFFSET: usize = 0x4000;
const FRAMES_OFFSET: usize = 0x4800;
const NAMES_OFFSET: usize = 0x5000;
const HEADERS_OFFSET: usize = 0x5100;
const IMAGE_SIZE: usize = 0x5800;
const REGION_SIZE: usize = 0x400;
const DEFINITION_OFFSET: usize = 0x40;
const TREATMENTS_OFFSET: usize = 0x80;

const ELF_BASE: u64 = 0x1_0000;
const ELF_SECTIONS: &[(&str, usize, u64)] = &[
	(".text", TEXT_OFFSET, 6),
	(".rodata", CONSTANTS_OFFSET, 2),
	(".data.rel.ro", DATA_OFFSET, 3),
	(".rela.dyn", TABLES_OFFSET, 2),
	(".eh_frame_hdr", TABLES_OFFSET + REGION_SIZE, 2),
	(".eh_frame", FRAMES_OFFSET, 2),
	(".shstrtab", NAMES_OFFSET, 0),
];

const MACH_BASE: u64 = 0x1_0000_0000;
const MACH_X64: u32 = 0x0100_0007;
const MACH_ARM64: u32 = 0x0100_000c;

const X64_RETURN_TRUE: &[u8] = &[0xb0, 0x01, 0xc3];
const ARM64_RETURN_TRUE: &[u8] = &[0x20, 0x00, 0x80, 0x52, 0xc0, 0x03, 0x5f, 0xd6];

fn set_bytes(image: &mut [u8], offset: usize, bytes: &[u8])
{
	image[offset..offset + bytes.len()].copy_from_slice(bytes);
}

fn set_u32(image: &mut [u8], offset: usize, value: u32)
{
	set_bytes(image, offset, &value.to_le_bytes());
}

fn set_u64(image: &mut [u8], offset: usize, value: u64)
{
	set_bytes(image, offset, &value.to_le_bytes());
}

fn set_code(image: &mut [u8], gates: &[usize], function_count: usize, is_arm64: bool)
{
	let definition: usize = DATA_OFFSET + DEFINITION_OFFSET;

	for index in 0..function_count
	{
		set_bytes(image, TEXT_OFFSET + index * FUNCTION_SIZE, &[0xff, 0x03, 0x07, 0xd1, 0xf8, 0x5f, 0x18, 0xa9]);
	}

	for index in gates
	{
		let start: usize = TEXT_OFFSET + index * FUNCTION_SIZE + 0x10;

		if is_arm64
		{
			let pages: u32 = ((definition >> 12) - (start >> 12)) as u32;
			set_u32(image, start, 0x9000_0000 | (pages & 3) << 29 | (pages >> 2) << 5 | 8);
			set_u32(image, start + 8, 0x9100_0000 | ((definition & 0xfff) as u32) << 10 | 8 << 5 | 1);
		}
		else
		{
			set_bytes(image, start, &[0x48, 0x8d, 0x35]);
			set_u32(image, start + 3, (definition - start - 7) as u32);
		}
	}
}

fn make_elf(name: &str, gates: &[usize], function_count: usize) -> Vec<u8>
{
	let mut image: Vec<u8> = vec![0; IMAGE_SIZE];
	set_bytes(&mut image, 0, b"\x7fELF\x02\x01\x01");
	set_bytes(&mut image, 18, &62u16.to_le_bytes());
	set_u64(&mut image, 40, HEADERS_OFFSET as u64);
	set_bytes(&mut image, 60, &(ELF_SECTIONS.len() as u16).to_le_bytes());
	set_bytes(&mut image, 62, &(ELF_SECTIONS.len() as u16 - 1).to_le_bytes());
	let mut name_offset: usize = 0;

	for (index, (section, offset, flags)) in ELF_SECTIONS.iter().enumerate()
	{
		let header: usize = HEADERS_OFFSET + index * 64;
		set_bytes(&mut image, NAMES_OFFSET + name_offset, section.as_bytes());
		set_u32(&mut image, header, name_offset as u32);
		set_u32(&mut image, header + 4, 1);
		set_u64(&mut image, header + 8, *flags);
		set_u64(&mut image, header + 16, ELF_BASE + *offset as u64);
		set_u64(&mut image, header + 24, *offset as u64);
		set_u64(&mut image, header + 32, REGION_SIZE as u64);
		name_offset += section.len() + 1;
	}

	set_code(&mut image, gates, function_count, false);
	set_bytes(&mut image, CONSTANTS_OFFSET, name.as_bytes());
	set_u64(&mut image, DATA_OFFSET + DEFINITION_OFFSET + 8, 2);
	set_u64(&mut image, DATA_OFFSET + DEFINITION_OFFSET + 24, name.len() as u64);

	for (index, (place, target)) in
		[(DEFINITION_OFFSET + 16, CONSTANTS_OFFSET), (DEFINITION_OFFSET, DATA_OFFSET + TREATMENTS_OFFSET)].iter().enumerate()
	{
		let entry: usize = TABLES_OFFSET + index * 24;
		set_u64(&mut image, entry, ELF_BASE + (DATA_OFFSET + place) as u64);
		set_u64(&mut image, entry + 8, 8);
		set_u64(&mut image, entry + 16, ELF_BASE + *target as u64);
	}

	let table: usize = TABLES_OFFSET + REGION_SIZE;
	set_u32(&mut image, table, 0x3b03_1b01);
	set_u32(&mut image, table + 8, function_count as u32);

	for index in 0..function_count
	{
		let start: usize = TEXT_OFFSET + index * FUNCTION_SIZE;
		let frame: usize = FRAMES_OFFSET + index * 0x20;
		set_u32(&mut image, table + 12 + index * 8, (start as i32 - table as i32).cast_unsigned());
		set_u32(&mut image, table + 16 + index * 8, (frame - table) as u32);
		set_u32(&mut image, frame + 12, FUNCTION_SIZE as u32);
	}

	image
}

fn set_mach_section(image: &mut [u8], header: usize, name: &str, offset: usize, flags: u32)
{
	set_bytes(image, header, name.as_bytes());
	set_u64(image, header + 32, MACH_BASE + offset as u64);
	set_u64(image, header + 40, REGION_SIZE as u64);
	set_u32(image, header + 48, offset as u32);
	set_u32(image, header + 64, flags);
}

fn set_mach_segment(image: &mut [u8], command: usize, name: &str, offset: usize, section_count: usize) -> usize
{
	let size: usize = 72 + section_count * 80;
	set_u32(image, command, 0x19);
	set_u32(image, command + 4, size as u32);
	set_bytes(image, command + 8, name.as_bytes());
	set_u64(image, command + 24, MACH_BASE + offset as u64);
	set_u32(image, command + 64, section_count as u32);

	command + size
}

fn set_mach_table(image: &mut [u8], command: usize, kind: u32, offset: usize) -> usize
{
	set_u32(image, command, kind);
	set_u32(image, command + 4, 16);
	set_u32(image, command + 8, offset as u32);
	set_u32(image, command + 12, REGION_SIZE as u32);

	command + 16
}

fn make_mach(name: &str, gates: &[usize], function_count: usize, machine: u32, pointer_format: u16) -> Vec<u8>
{
	let mut image: Vec<u8> = vec![0; IMAGE_SIZE];
	let starts: usize = TABLES_OFFSET + REGION_SIZE;
	set_bytes(&mut image, 0, &[0xcf, 0xfa, 0xed, 0xfe]);
	set_u32(&mut image, 4, machine);
	set_u32(&mut image, 16, 4);
	let data: usize = set_mach_segment(&mut image, 32, "__TEXT", 0, 2);
	set_mach_section(&mut image, 32 + 72, "__text", TEXT_OFFSET, 0x8000_0400);
	set_mach_section(&mut image, 32 + 72 + 80, "__const", CONSTANTS_OFFSET, 0);
	let fixups: usize = set_mach_segment(&mut image, data, "__DATA_CONST", DATA_OFFSET, 1);
	set_mach_section(&mut image, data + 72, "__const", DATA_OFFSET, 0);
	let functions: usize = set_mach_table(&mut image, fixups, 0x8000_0034, TABLES_OFFSET);
	set_mach_table(&mut image, functions, 0x26, starts);

	set_code(&mut image, gates, function_count, machine == MACH_ARM64);
	set_bytes(&mut image, CONSTANTS_OFFSET, name.as_bytes());

	let target_base: u64 = if pointer_format == 2 { MACH_BASE } else { 0 };
	let definition: usize = DATA_OFFSET + DEFINITION_OFFSET;
	set_u64(&mut image, definition, (4 << 51) | (target_base + (DATA_OFFSET + TREATMENTS_OFFSET) as u64));
	set_u64(&mut image, definition + 8, 2);
	set_u64(&mut image, definition + 16, target_base + CONSTANTS_OFFSET as u64);
	set_u64(&mut image, definition + 24, name.len() as u64);

	set_u32(&mut image, TABLES_OFFSET + 4, 0x20);
	set_u32(&mut image, TABLES_OFFSET + 0x20, 2);
	set_u32(&mut image, TABLES_OFFSET + 0x28, 0x10);
	let segment: usize = TABLES_OFFSET + 0x30;
	set_bytes(&mut image, segment + 4, &0x1000u16.to_le_bytes());
	set_bytes(&mut image, segment + 6, &pointer_format.to_le_bytes());
	set_u64(&mut image, segment + 8, DATA_OFFSET as u64);
	set_bytes(&mut image, segment + 20, &2u16.to_le_bytes());
	set_bytes(&mut image, segment + 22, &(DEFINITION_OFFSET as u16).to_le_bytes());
	set_bytes(&mut image, segment + 24, &0xffffu16.to_le_bytes());

	set_bytes(&mut image, starts, &[0x80, 0x20]);

	for index in 1..function_count
	{
		image[starts + 1 + index] = FUNCTION_SIZE as u8;
	}

	image
}

fn check_gates(image: &[u8], functions: &[usize], return_true: &[u8])
{
	let patches: Vec<patchinfo> = gate_patch::find_gates(image).unwrap();
	let offsets: Vec<usize> = patches.iter().map(|patch| patch.offset).collect();
	let expected: Vec<usize> = functions.iter().map(|index| TEXT_OFFSET + index * FUNCTION_SIZE).collect();
	assert_eq!(offsets, expected);
	assert!(patches.iter().all(|patch| patch.patched == return_true));

	let mut patched: Vec<u8> = image.to_vec();
	gate_patch::apply_patches(&mut patched, &patches).unwrap();
	assert_ne!(patched, image);

	gate_patch::rem_patches(&mut patched, &patches).unwrap();
	assert_eq!(patched, image);
}

fn check_refusals(make_image: impl Fn(&str, &[usize], usize) -> Vec<u8>)
{
	assert!(gate_patch::find_gates(&make_image("2026-12-phoenix-other-name", &[1], 3)).is_err());
	assert!(gate_patch::find_gates(&make_image("xxxx-12-phoenix-app-access", &[1], 3)).is_err());
	assert!(gate_patch::find_gates(&make_image(NAME, &[], 3)).is_err());
	assert!(gate_patch::find_gates(&make_image(NAME, &[0, 1, 2, 3, 4], 5)).is_err());
	let image: Vec<u8> = make_image(NAME, &[1], 3);

	for size in (0..image.len()).step_by(61)
	{
		let _ = gate_patch::find_gates(&image[..size]);
	}

	assert!(gate_patch::find_gates(&image[..TABLES_OFFSET]).is_err());
}

#[test]
fn finds_gates_in_linux_programs()
{
	check_gates(&make_elf(NAME, &[1, 3], 5), &[1, 3], X64_RETURN_TRUE);
	check_refusals(make_elf);
}

#[test]
fn finds_gates_in_mac_programs()
{
	for (machine, return_true) in [(MACH_X64, X64_RETURN_TRUE), (MACH_ARM64, ARM64_RETURN_TRUE)]
	{
		for pointer_format in [2, 6]
		{
			check_gates(&make_mach(NAME, &[1, 3], 5, machine, pointer_format), &[1, 3], return_true);
			check_refusals(|name, gates, function_count| make_mach(name, gates, function_count, machine, pointer_format));
		}
	}

	assert!(gate_patch::find_gates(&make_mach(NAME, &[1], 3, MACH_ARM64, 1)).is_err());
	assert!(gate_patch::find_gates(&make_mach(NAME, &[1], 3, 7, 6)).is_err());
}

fn set_x64_timer(image: &mut [u8], start: usize, jump: u8)
{
	set_bytes(image, start, &[0x80, 0x7e, 0x11, 0x00, jump, 0x1d]);
	set_bytes(image, start + 0x20, &[0x48, 0x05, 0x00, 0x08, 0x19, 0x48]);
	set_bytes(image, start + 0x60, &[0x48, 0x3d, 0x00, 0x84, 0x0c, 0x24]);
}

fn set_arm64_timer(image: &mut [u8], start: usize, test: u32)
{
	let instructions: [(usize, u32); 6] =
		[(0, 0x3940_4409), (4, test), (0x20, 0x5281_0009), (0x24, 0x72a9_0329), (0x60, 0x5290_800a), (0x64, 0x72a4_818a)];

	for (offset, instruction) in instructions
	{
		set_u32(image, start + offset, instruction);
	}
}

fn check_switches(image: &[u8], expected: &[(usize, &[u8])])
{
	let switches: Vec<patchinfo> = build_timer::find_switches(image).unwrap();
	let found: Vec<(usize, &[u8])> = switches.iter().map(|patch| (patch.offset, patch.patched.as_slice())).collect();
	assert_eq!(found, expected);

	let mut patches: Vec<patchinfo> = gate_patch::find_gates(image).unwrap();
	patches.extend(switches);
	let mut patched: Vec<u8> = image.to_vec();
	gate_patch::apply_patches(&mut patched, &patches).unwrap();
	assert!(build_timer::find_switches(&patched).is_err());

	gate_patch::rem_patches(&mut patched, &patches).unwrap();
	assert_eq!(patched, image);
}

#[test]
fn finds_timer_switches()
{
	let first: usize = TEXT_OFFSET + 0x100;
	let second: usize = TEXT_OFFSET + 0x300;

	for original in [make_elf(NAME, &[1], 3), make_mach(NAME, &[1], 3, MACH_X64, 6)]
	{
		let mut image: Vec<u8> = original;
		assert!(build_timer::find_switches(&image).is_err());

		set_x64_timer(&mut image, first, 0x74);
		assert!(build_timer::find_switches(&image).is_err());

		set_x64_timer(&mut image, second, 0x75);
		check_switches(&image, &[(first + 4, &[0x90, 0x90]), (second + 4, &[0xeb, 0x1d])]);

		set_x64_timer(&mut image, second, 0x7f);
		assert!(build_timer::find_switches(&image).is_err());
	}

	let mut image: Vec<u8> = make_mach(NAME, &[1], 3, MACH_ARM64, 6);
	set_arm64_timer(&mut image, first, 0x3600_0069);
	set_arm64_timer(&mut image, second, 0x3600_0089);
	check_switches(&image, &[(first + 4, &[0x1f, 0x20, 0x03, 0xd5]), (second + 4, &[0x1f, 0x20, 0x03, 0xd5])]);

	set_arm64_timer(&mut image, second, 0x3600_0088);
	assert!(build_timer::find_switches(&image).is_err());
}

#[test]
fn refuses_other_formats()
{
	for bytes in [&b""[..], b"MZ", b"\x7fELF", &[0xcf, 0xfa, 0xed, 0xfe], b"#!/bin/sh\n"]
	{
		assert!(gate_patch::find_gates(bytes).is_err());
	}
}
