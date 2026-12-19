@echo off
rem The project's settings, read by the launcher: only what the engine of 1.0 (LARP's core with ours) reads.
rem The picture (upscaler, DLSS, frame generation, preset) is chosen in the game's own Settings, which save it.
rem By hand: call scripts\ajustes.cmd before opening the game from the same window.
rem A line above a "set" is: rem <name> ~ <choices, with ;> ~ <what it does>. "rem == <group> ==" begins a group.
rem No paths here: those are victory.toml's and the launcher's.

rem == Menu no jogo ==
rem Menu F7 ~ 0;1 ~ O menu com vida, teleporte, hora, clima e cidade, aberto no jogo com F7 ou RB + baixo. Desligado: o jogo fica sem ele.
set WTV_F7=0

rem == Controles ==
rem Teclado e mouse nativos ~ 0;1 ~ Teclas de jogo de PC, uma tecla para cada coisa; o mouse fica solto nos menus e preso no jogo. 0: o teclado do larp.
set VICTORY_KEYS_NATIVE=1

rem == Abertura ==
rem Pular a abertura ~ 0;1 ~ O jogo vai direto ao menu, sem o primeiro vídeo. Os outros vídeos passam.
set LARP_SKIP_INTRO=0
