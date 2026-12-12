# Credits

WelcomeToVice's engine is the core of **LARP** (`github.com/larpcity/larp`, GPL-3.0-or-later), with our changes,
under the same license (see `LICENSE`). LARP comes from **VIctory** (Marvisak and contributors) and CNF, with parts of
**Darner**; the full list of the people behind LARP is in its README.

## What is ours

- the whole engine in `motor\d3d12_xs.dll`, one of the 11 Xbox DLLs the game's program imports;
- the other 10 Xbox DLLs (`xmem`, `chad`, `xg_xs`, `XboxBvhBuilder`, `XCRDAPI`, `amd_fidelityfx_loader_xbox`,
  `libHttpClient.GDK`, `xapu`, `AcpHal`, `Bink2Scarlett`), each with its own functions;
- the game opens straight from its own program, copied unchanged as `motor\GTAVI.exe`;
- the logbook (F1), the performance pill (F3), the performance diary, the game's Graphics tab, teleport, keyboard and
  mouse, PlayStation controllers and the launcher.

## The game

The replacement shaders (`motor\shader-replace`) are LARP's and come from its Release. No game file ships with
WelcomeToVice: the copy is yours.
