# Créditos

O motor do WelcomeToVice é o núcleo do **LARP** (`github.com/larpcity/larp`, GPL-3.0-or-later), com as nossas
mudanças, sob a mesma licença (veja `LICENSE`). O LARP vem do **VIctory** (Marvisak e colaboradores) e do CNF, com partes do
**Darner**; a lista completa de quem fez o LARP está no README dele.

## O que é nosso

- o motor inteiro em `motor\d3d12_xs.dll`, uma das 11 DLLs do Xbox que o programa do jogo importa;
- as outras 10 DLLs do Xbox (`xmem`, `chad`, `xg_xs`, `XboxBvhBuilder`, `XCRDAPI`, `amd_fidelityfx_loader_xbox`,
  `libHttpClient.GDK`, `xapu`, `AcpHal`, `Bink2Scarlett`), cada uma com as suas funções;
- o jogo abre direto pelo próprio programa, copiado sem mudança como `motor\GTAVI.exe`;
- o caderno de bordo (F1), a pílula de desempenho (F3), o diário de desempenho, a aba Gráficos do jogo, o teleporte,
  o teclado e o mouse, o controle de PS e o launcher.

## O jogo

Os shaders de troca (`motor\shader-replace`) são do LARP e vêm da Release dele. Nenhum arquivo do jogo vem com o
WelcomeToVice: a cópia é a sua.
