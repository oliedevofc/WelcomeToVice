# WelcomeToVice

<p align="center">
  <img src="https://raw.githubusercontent.com/oliedevofc/WelcomeToVice/imagens/readme/01_por_do_sol.jpg" alt="Jason on the balcony of his house at sunset" width="100%">
</p>

Runs an Xbox Series title on Windows. The engine is
[VODKA](https://github.com/skuza-oss/vodka), a fork of the core of
[LARP](https://github.com/larpcity/larp), with our changes, split into the
same DLLs the console has: the game starts from its own program, and each Xbox
DLL it asks for does its own job on the PC. A launcher in the style of the Xbox
home screen checks your PC, prepares everything and keeps a diary of how each
game session ran.

![GPU](https://img.shields.io/badge/GPU-RTX%205070-444?style=flat-square)
![CPU](https://img.shields.io/badge/CPU-Ryzen%207%207800X3D-444?style=flat-square)
![RAM](https://img.shields.io/badge/RAM-32%20GB-444?style=flat-square)
![License](https://img.shields.io/badge/license-GPL--3.0-444?style=flat-square)

> **No game files.** This repository has no file, code or asset of the game. You
> need your own copy, taken from your own console. We do not distribute or
> approve the unauthorized distribution of protected material. The project has
> no link to the game's developer or publisher.

**Version 1.0.6.** Download `WelcomeToVice-Instalador.exe` from
[Releases](https://github.com/oliedevofc/WelcomeToVice/releases): it installs
the launcher, and the launcher downloads the engine (`WelcomeToVice-Motor.zip`)
and checks every file it gets. The engine's and the launcher's code is in this
repository, under the tag of each version.

1.0.5 moves the engine to VODKA 0.7.6 (with our keyboard, menus and Graphics
tabs on top), splits the game's Graphics settings into two tabs, simple and
advanced, where the arrows change a value at once, adds a **Save settings**
row, and redraws the F1 menu.

1.0.5-1 adds the **F7 menu**: time and weather, teleport and the city's
people and traffic, in the game's own look.

1.0.6 fixes the launcher opening the game a second time when you close it,
gives the launcher a **Mods** tab with a page for each mod, and turns the F7
menu off by default (a switch in the launcher's Settings brings it back, now
with more pages).

## How it works

```mermaid
flowchart LR
    A["Your copy<br/>of the game"] --> B["The game's own program"]
    B --> C["11 Xbox DLLs<br/>(ours, on the PC)"]
    C --> D["Direct3D 12<br/>+ DLSS"]
    D --> E["Screen"]
```

- **The engine as DLLs.** `d3d12_xs.dll` is the engine (VODKA, from LARP's
  core, with our changes). The other ten (`xmem`, `chad`, `xg_xs`, `XboxBvhBuilder`, `XCRDAPI`,
  `amd_fidelityfx_loader_xbox`, `libHttpClient.GDK`, `xapu`, `AcpHal`,
  `Bink2Scarlett`) each carry their own functions. No host program of ours sits in
  between.
- **The game's own program**, copied unchanged from your copy, opens the game.
- **English by default**, with Brazilian Portuguese when Windows is in
  Portuguese: the launcher, the in-game menus and the game itself follow the
  system language.

## In the game

<table>
  <tr>
    <td width="58%" valign="top">
      <b>F1 menu</b>: a panel at the right of the screen with four pages.
      <ul>
        <li><b>Game</b>: first-person view and its field of view, people and traffic in the city.</li>
        <li><b>Controls</b> and <b>Keys</b>: mouse, aiming, driving, button prompts and each action's key.</li>
        <li><b>Pill</b>: the size of the performance pill and its alerts.</li>
      </ul>
      <b>F7 menu</b> (or RB + down on a controller): a panel at the left of the screen. Off by default since 1.0.6: turn it on in the launcher, <b>Settings</b>, <b>F7 menu</b>.
      <ul>
        <li><b>World</b>: the time of day (or a stopped clock) and the weather.</li>
        <li><b>Teleport</b>: the point marked on the map, known places and ten places of your own.</li>
        <li><b>City</b>: how many people and cars are on the streets.</li>
        <li><b>Player</b>: full health and invincibility; super jump and fast run are still experimental.</li>
        <li><b>Search</b>, <b>Favorites</b> and <b>Scripts</b>. The rows marked as coming soon do nothing yet.</li>
      </ul>
      <br>
      <img src="https://raw.githubusercontent.com/oliedevofc/WelcomeToVice/imagens/readme/25_pill.jpg" alt="The performance pill (F3)">
      <br>
      <b>Performance pill (F3)</b>: FPS, the worst 1% of the last minute and a line of the last frames. The bar turns amber when the game stutters. With frame generation it shows the FPS on screen too, and the bigger size adds RAM and VRAM.
    </td>
  </tr>
</table>

The pictures above are drawn by the engine's own tests, with example numbers.

**Native keyboard and mouse (new in 1.0.0).** The keys of a PC game, set in
the game's own controls menu, one key for one job. The mouse is locked to the
camera while you play and free in menus: pointing at a row picks it at once,
and a click opens it, as in a PC game, without stepping through rows like a
controller.

**Graphics, in two tabs (new in 1.0.5).** The game's own Settings get
**Graphics** (preset, upscaler and its quality, textures, sharpening, FPS limit,
frame generation, Reflex and brightness) and **Advanced graphics** (shadows,
reflections, light, detail, image effects, DLSS and HDR). Left and right change
a value at once, and **Save settings** at the end keeps them.

Also in the engine: DLSS in place of the game's upscaler (FSR on other cards),
frame generation, PlayStation controllers (DualShock 4 and DualSense) and
achievements kept on your PC.

## The launcher

<p align="center">
  <img src="https://raw.githubusercontent.com/oliedevofc/WelcomeToVice/imagens/readme/20_launcher_home.jpg" alt="Launcher: Home with the performance diary" width="100%">
  <br><sub>Home: Play, Prepare all and the performance diary (example numbers; the game's art is blurred here)</sub>
</p>

**Performance diary.** Every game session is saved on your PC. Home shows the
last ones side by side: average FPS, the worst 1%, stutters per minute and the
places you marked. Under the last session, **What changed** lists
what is different from the one before (engine, graphics driver, settings), so a
better or worse session has a reason next to it.

<p align="center">
  <img src="https://raw.githubusercontent.com/oliedevofc/WelcomeToVice/imagens/readme/21_launcher_to_play.jpg" alt="Launcher: To play" width="70%">
  <br><sub>To play: what is required and what is optional</sub>
</p>

- **To play** checks Windows, the graphics card, your copy, the engine, memory
  and disk space, and offers what is optional: DLSS (NVIDIA's Streamline SDK),
  a newer graphics driver, the MFG Unlocker and adding the game to Steam as a
  non-Steam game.
- **Image**: since 1.0, the picture (the upscaler, DLSS and its model, frame
  generation and the preset) is chosen in the game's own Settings, which keep
  it. The launcher's page says so and keeps the MFG Unlocker, which it puts
  beside the engine.
- **Graphics preset** (in the game's own Graphics tab): Low, Medium, High
  and Ultra each set the textures, the upscaler and 19 of the game's own
  settings (shadows, reflections, volumetrics, water, trees, grass and draw
  distances). The tab no longer lists what may stop the game here (the
  ray-traced shadows and the GPU queues).
- **Console**: the game always runs as an Xbox Series S, the console whose
  texture and memory settings fit a PC's graphics card. It is not an option.
- **Screen**: borderless full screen or a window, and the window's size.
- **Settings** has every engine option, with what each one does, and the few
  project settings this engine reads: the F7 menu, native keyboard and mouse,
  and skipping the opening.
- **Mods** (new in 1.0.6) lists the mods of
  [PortWatch](https://portwatch-vi.xyz/mods/) that work on VODKA and come with
  a ready DLL. Each has its logo and a page of its own, where you install,
  update or remove it.
- Works with a controller (Xbox or PlayStation), keyboard and mouse.
- The background art comes from your copy of the game, read on the spot.
  Nothing from the game is in the launcher.

### About mods

The mods are other people's programs, and we do not check what they do. The
launcher downloads each one from its author's GitHub and checks by SHA-256 that
it is the same file. A mod may have a virus, or your antivirus may give a false
positive, since mods change the game's memory: the launcher cannot tell which,
and says so before every installation. It never turns the antivirus off: if a
file is taken away, the installation stops. **Installing a mod is at your own
risk.**

## How to play

You need Windows 10 (version 2004 or later) or 11, 64-bit, a Direct3D 12
graphics card, about 30 GB free on a fast disk and your own copy of the game.

```mermaid
flowchart LR
    A["Folders:<br/>your copy"] --> B["To play:<br/>what is missing"]
    B --> C["Prepare all"]
    C --> D["First session"]
    D --> E["Play"]
```

1. In **Folders**, choose your copy of the game. The cache, the saves and your
   copy stay outside the project folder.
2. In **To play**, see what is missing. Nothing is installed without your OK.
3. On **Home**, click **Prepare all**. The launcher downloads VODKA's replacement
   shaders from VODKA's own Release (they do not ship with WelcomeToVice) and
   gets everything else ready.
4. Click **Play**. The first session is slow while the engine records the
   pipelines it meets; it prepares them by itself when the game opens again, so
   the next session stutters less.
5. In the game, **F1** opens the menu and **F3** shows the pill.

If something fails, open an
[issue](https://github.com/oliedevofc/WelcomeToVice/issues) with the text of the
**Log** page, without game files.

## Credits

<p align="center">
  <img src="https://raw.githubusercontent.com/oliedevofc/WelcomeToVice/imagens/readme/23_launcher_credits.jpg" alt="Launcher: Credits" width="80%">
</p>

WelcomeToVice is other people's work with ours on top.

| Project | Role |
|---|---|
| [VODKA](https://github.com/skuza-oss/vodka) (skuza-oss and contributors, `GPL-3.0-or-later`) | The engine, a fork of LARP's core |
| [LARP](https://github.com/larpcity/larp) (CNF and contributors, `GPL-3.0-or-later`) | The engine's core. The full list of the people behind it is in LARP's README, kept here as [docs/LARP-README.md](docs/LARP-README.md) |
| VIctory (Marvisak and contributors, `GPL-3.0-or-later`; its repository is no longer on GitHub) | The project LARP comes from |
| [Darner](https://github.com/tyr0nsur/Darner) (and contributors, `GPL-3.0-or-later`) | Parts inside LARP: DualSense, button prompts, `nv-profile`, HDR10 and the mouse camera |

DLSS and Streamline are NVIDIA's, and the SDK is not in this repository. Made
with [Claude Code](https://claude.com/claude-code).

## Building from source

The engine builds with the Rust version in `rust-toolchain.toml` and the MSVC
build tools: `cargo build --locked --release -p wtv-dll` makes
`target\release\d3d12_xs.dll`, and `dlls-xbox\compilar.cmd` the other ten
DLLs. `WelcomeToVice.cmd` builds and opens the launcher (`launcher\`, a
workspace of its own). `launcher\empacotar-motor.ps1` makes a version's
package. The replacement shaders are not in this repository: they are made
from the game's programs, and the launcher downloads them from VODKA's Release.

## License

GPL-3.0-or-later, like VODKA, LARP and VIctory. See [LICENSE](LICENSE).
