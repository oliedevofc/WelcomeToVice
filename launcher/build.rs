//! Draws the program's icon and links it in, with the manifest. (Drawn here, since the repository holds text only.)

use std::path::PathBuf;

const SIZES: [usize; 8] = [16, 20, 24, 32, 40, 48, 64, 256];
const SLATE: [f32; 3] = [0x20 as f32, 0x20 as f32, 0x2c as f32];
const PAPER: [f32; 3] = [0xf1 as f32, 0xf1 as f32, 0xf0 as f32];
const AMBER: [f32; 3] = [0xec as f32, 0xca as f32, 0x64 as f32];

/// The colour at a point of the unit square (y down): a W whose second half, a V, is amber, on slate.
fn color(x: f32, y: f32) -> Option<[f32; 3]> {
    const ROUND: f32 = 0.17;
    let (dx, dy) = ((x - x.clamp(ROUND, 1.0 - ROUND)).abs(), (y - y.clamp(ROUND, 1.0 - ROUND)).abs());
    if dx * dx + dy * dy > ROUND * ROUND {
        return None;
    }
    let (top, bottom, half) = (0.21, 0.79, 0.076);
    let down = (y - top) / (bottom - top);
    if (0.0..=1.0).contains(&down) {
        // Four strokes between the tops and the feet of the W.
        for (a, b, ink) in [(0.20, 0.35, PAPER), (0.50, 0.35, PAPER), (0.50, 0.65, AMBER), (0.80, 0.65, AMBER)] {
            let middle: f32 = a + (b - a) * down;
            let mine = (ink == AMBER) == (x >= 0.5);
            if mine && (x - middle).abs() <= half {
                return Some(ink);
            }
        }
    }
    Some(SLATE)
}

/// One size as an icon holds it: a bitmap of twice the height (colours, then an empty mask), from the bottom up.
fn bitmap(size: usize) -> Vec<u8> {
    const FINE: usize = 8;
    let mut out = Vec::new();
    for v in [40, size as u32, 2 * size as u32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
        out.extend(v.to_le_bytes());
    }
    for y in (0..size).rev() {
        for x in 0..size {
            let (mut sum, mut full) = ([0.0f32; 3], 0.0f32);
            for n in 0..FINE * FINE {
                let at = |cell: usize, sub: usize| (cell as f32 + (sub as f32 + 0.5) / FINE as f32) / size as f32;
                if let Some(c) = color(at(x, n % FINE), at(y, n / FINE)) {
                    full += 1.0;
                    sum.iter_mut().zip(c).for_each(|(s, c)| *s += c);
                }
            }
            let mean = |v: f32| if full > 0.0 { (v / full).round() as u8 } else { 0 };
            let alpha = (full * 255.0 / (FINE * FINE) as f32).round() as u8;
            out.extend([mean(sum[2]), mean(sum[1]), mean(sum[0]), alpha]);
        }
    }
    out.resize(out.len() + size.div_ceil(32) * 4 * size, 0);
    out
}

/// What the program asks of Windows: the common controls of version 6 (the installer is Windows' own wizard, which
/// needs them), Windows 10 and 11 as they are, and no administrator.
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="WelcomeToVice.Launcher" version="0.6.0.0" processorArchitecture="amd64"/>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
        processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>
"#;

/// A resource as a compiled resource file holds it.
fn resource(to: &mut Vec<u8>, kind: u16, name: u16, data: &[u8]) {
    to.extend((data.len() as u32).to_le_bytes());
    to.extend(32u32.to_le_bytes());
    let flags = if kind == 0 { 0 } else { 0x1010 };
    for v in [0xFFFF, kind, 0xFFFF, name, 0, 0, flags, 0, 0, 0, 0, 0] {
        to.extend(v.to_le_bytes());
    }
    to.extend(data);
    to.resize(to.len().next_multiple_of(4), 0);
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    const ICON: u16 = 3;
    const GROUP: u16 = 14;
    let mut file = Vec::new();
    // (An empty one says that the file is of 32-bit resources.)
    resource(&mut file, 0, 0, &[]);
    let mut group: Vec<u8> = [0u16, 1, SIZES.len() as u16].iter().flat_map(|v| v.to_le_bytes()).collect();
    for (n, size) in SIZES.iter().enumerate() {
        let id = n as u16 + 1;
        let data = bitmap(*size);
        resource(&mut file, ICON, id, &data);
        // (256 is written as 0.)
        group.extend([*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]);
        group.extend((data.len() as u32).to_le_bytes());
        group.extend(id.to_le_bytes());
    }
    resource(&mut file, GROUP, 1, &group);
    const MANIFEST_KIND: u16 = 24;
    resource(&mut file, MANIFEST_KIND, 1, MANIFEST.as_bytes());
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR")).join("icon.res");
    std::fs::write(&out, file).expect("the icon is written");
    println!("cargo:rustc-link-arg-bins={}", out.display());
    // (The linker's own would be a second one.)
    println!("cargo:rustc-link-arg-bins=/MANIFEST:NO");
}
