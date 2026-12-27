#[path = "Contracts.rs"]
pub mod contracts;

#[path = "Core/Settings.rs"]
pub mod settings;

#[path = "Core/Hash.rs"]
pub mod hash;

#[cfg(unix)]
#[path = "Platforms/Unix.rs"]
pub mod unix;

#[cfg_attr(windows, path = "Platforms/Windows.rs")]
#[cfg_attr(target_os = "linux", path = "Platforms/Linux.rs")]
#[cfg_attr(target_os = "macos", path = "Platforms/Macos.rs")]
pub mod platform;

#[cfg(windows)]
#[path = "Core/SystemProxy.rs"]
pub mod system_proxy;

#[path = "Core/Download.rs"]
pub mod download;

#[path = "Core/Archive.rs"]
pub mod archive;

#[cfg(windows)]
#[path = "Core/Signature.rs"]
pub mod signature;

#[path = "Core/ProgramImage.rs"]
pub mod program_image;

#[path = "Core/PeImage.rs"]
pub mod pe_image;

#[path = "Core/ElfImage.rs"]
pub mod elf_image;

#[path = "Core/MachImage.rs"]
pub mod mach_image;

#[path = "Features/GatePatch.rs"]
pub mod gate_patch;

#[path = "Features/BuildTimer.rs"]
pub mod build_timer;

#[path = "Features/Verify.rs"]
pub mod verify;

#[path = "Features/Install.rs"]
pub mod install;

#[path = "Features/Launch.rs"]
pub mod launch;
