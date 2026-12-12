//! Welcome to Vice, the native start: `d3d12_xs.dll`.
//!
//! The title's own executable, byte for byte (the launcher copies it as
//! `GTAVI.exe` into `motor\`), is started by Windows from a folder with
//! the eleven Xbox DLLs it imports beside it, each with its own functions:
//! the other ten (`dlls-xbox/`) jump to what the engine binds the title to.
//! This one is the whole engine, the modules of `apps/larp` compiled here
//! as they are there. Its `DllMain` (`nativo`) turns the title's entry into
//! a jump to ours and empties the title's TLS callback list before Windows
//! calls it; our entry then runs the engine on the image Windows mapped
//! (`run::run_attached`). The launcher's tools (the options' list, NVIDIA's
//! shader heap) are `rundll32 d3d12_xs.dll,wtv_comando ...` (`comando`).

#![allow(dead_code)]

#[path = "../../larp/src/advisor.rs"]
mod advisor;
#[path = "../../larp/src/agility.rs"]
mod agility;
mod comando;
#[path = "../../larp/src/copyback.rs"]
mod copyback;
#[path = "../../larp/src/heap_events.rs"]
mod heap_events;
#[path = "../../larp/src/hooks.rs"]
mod hooks;
#[path = "../../larp/src/host_name.rs"]
mod host_name;
#[path = "../../larp/src/hud_virtual.rs"]
mod hud_virtual;
#[path = "../../larp/src/mips.rs"]
mod mips;
#[path = "../../larp/src/mods.rs"]
mod mods;
mod nativo;
#[path = "../../larp/src/nvprofile.rs"]
mod nvprofile;
#[path = "../../larp/src/pieces.rs"]
mod pieces;
#[path = "../../larp/src/run.rs"]
mod run;
#[path = "../../larp/src/subrender.rs"]
mod subrender;
#[path = "../../larp/src/welcome.rs"]
mod welcome;

/// As `larp run --unimplemented`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Unimplemented {
    Trap,
    Zero,
}

/// As `larp run --console`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Console {
    SeriesX,
    SeriesS,
}

const MAX_BUDGET_MB: u64 = 1_048_576;

/// As `apps/larp`'s: a budget in MB, 1 to 1 TiB.
fn parse_budget_mb(value: &str) -> Result<u64, String> {
    let mb = value
        .parse::<u64>()
        .map_err(|_| format!("budget must be a positive integer in MB (1..={MAX_BUDGET_MB})"))?;
    if (1..=MAX_BUDGET_MB).contains(&mb) {
        Ok(mb)
    } else {
        Err(format!("budget must be a positive integer in MB (1..={MAX_BUDGET_MB})"))
    }
}

// The three functions the title imports from the console's `d3d12_xs.dll`,
// exported under the console's names by `build.rs` (`/EXPORT:name=ours`: a
// Rust function of the same name would also take the engine's own calls to
// Windows' `d3d12.dll` function of that name). Each jumps through a slot
// of `SLOTS`, which the engine fills, once it has bound the title, with
// what it bound the title's imports to (`run::fill_xbox_dlls`, through
// `nativo_tabela`): the engine's own `D3D12XboxCreateDevice` and the rest.
// Until then a slot holds `not_ready`, which says so and stops.
fn not_ready(name: &str) -> ! {
    eprintln!("d3d12_xs       {name} called before the engine filled the DLL's table");
    std::process::abort()
}
extern "system" fn not_ready_0() -> i32 {
    not_ready("D3D12ConfigureVirtualMemoryX")
}
extern "system" fn not_ready_1() -> i32 {
    not_ready("D3D12SerializeVersionedRootSignature")
}
extern "system" fn not_ready_2() -> i32 {
    not_ready("D3D12XboxCreateDevice")
}

/// The slots `nativo_d3d12_0..2` jump through (the layout of `usize`s).
#[unsafe(no_mangle)]
static mut NATIVO_SLOTS: [extern "system" fn() -> i32; 3] = [not_ready_0, not_ready_1, not_ready_2];

core::arch::global_asm!(
    ".globl nativo_d3d12_0",
    "nativo_d3d12_0:",
    "jmp qword ptr [rip + {slots}]",
    ".globl nativo_d3d12_1",
    "nativo_d3d12_1:",
    "jmp qword ptr [rip + {slots} + 8]",
    ".globl nativo_d3d12_2",
    "nativo_d3d12_2:",
    "jmp qword ptr [rip + {slots} + 16]",
    slots = sym NATIVO_SLOTS,
);

struct Names([*const core::ffi::c_char; 3]);
// SAFETY: pointers to string constants, never written.
unsafe impl Sync for Names {}
static NAMES: Names = Names([
    c"D3D12ConfigureVirtualMemoryX".as_ptr(),
    c"D3D12SerializeVersionedRootSignature".as_ptr(),
    c"D3D12XboxCreateDevice".as_ptr(),
]);

/// The DLL's table, as every Xbox DLL of the native start gives it: how
/// many functions, their names, and the slots their exports jump through.
///
/// # Safety
/// Three places to write to.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nativo_tabela(n: *mut u32, names: *mut *const *const core::ffi::c_char, slots: *mut *mut usize) {
    // SAFETY: the caller's places; our statics.
    unsafe {
        n.write(3);
        names.write(NAMES.0.as_ptr());
        slots.write(std::ptr::addr_of_mut!(NATIVO_SLOTS).cast());
    }
}
