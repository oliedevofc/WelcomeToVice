//! As `apps/larp`'s: `d3d12.dll` (and a `winmm.dll` proxy) wait for their
//! first use, so `agility::choose` sets the version before Windows reads it.
//! The Xbox names of the DLL's three functions (`src/lib.rs`).

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-cdylib=/DELAYLOAD:winmm.dll");
        println!("cargo:rustc-link-arg-cdylib=/DELAYLOAD:d3d12.dll");
        println!("cargo:rustc-link-arg-cdylib=delayimp.lib");
        println!("cargo:rustc-link-arg-cdylib=/EXPORT:D3D12ConfigureVirtualMemoryX=nativo_d3d12_0");
        println!("cargo:rustc-link-arg-cdylib=/EXPORT:D3D12SerializeVersionedRootSignature=nativo_d3d12_1");
        println!("cargo:rustc-link-arg-cdylib=/EXPORT:D3D12XboxCreateDevice=nativo_d3d12_2");
    }
}
