#[path = "Contracts.rs"]
pub mod contracts;

#[path = "Core/Settings.rs"]
pub mod settings;

#[path = "Core/Hash.rs"]
pub mod hash;

#[path = "Core/SystemProxy.rs"]
pub mod system_proxy;

#[path = "Core/Download.rs"]
pub mod download;

#[path = "Core/Archive.rs"]
pub mod archive;

#[path = "Core/Signature.rs"]
pub mod signature;

#[path = "Core/PeImage.rs"]
pub mod pe_image;

#[path = "Features/GatePatch.rs"]
pub mod gate_patch;

#[path = "Features/Verify.rs"]
pub mod verify;

#[path = "Features/Install.rs"]
pub mod install;

#[path = "Features/Launch.rs"]
pub mod launch;
