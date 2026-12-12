@echo off
rem Compiles the ten Xbox DLLs besides d3d12_xs.dll into ..\target\dlls-xbox.
call "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul
cd /d %~dp0
python -I gerar.py importacoes.json ..\target\dlls-xbox\gerado || exit /b 1
cd ..\target\dlls-xbox\gerado
for %%B in (xmem chad xg_xs XboxBvhBuilder XCRDAPI amd_fidelityfx_loader_xbox libHttpClient.GDK xapu AcpHal Bink2Scarlett) do call :uma %%B || exit /b 1
echo OK
exit /b 0
:uma
ml64 /nologo /c /Fo%1_saltos.obj %1.asm >%1.log 2>&1
if errorlevel 1 (echo FALHOU %1 & type %1.log & exit /b 1)
cl /nologo /O1 /MT /LD /W3 /DNOME_DLL="\"%1.dll\"" /DGERADO="\"%1.gerado.h\"" /I. %~dp0dll.c %1_saltos.obj /Fo%1.obj /Fe..\%1.dll /link /DEF:%1.def /NOIMPLIB /NOEXP >>%1.log 2>&1
if errorlevel 1 (echo FALHOU %1 & type %1.log & exit /b 1)
exit /b 0
