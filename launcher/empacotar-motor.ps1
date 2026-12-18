# Monta o pacote de uma versao (WelcomeToVice-Motor.zip): o motor pronto (d3d12_xs.dll e as outras 10 DLLs do Xbox), os
# ajustes do projeto, a licenca e os creditos. Nada do jogo entra.
#
# O motor sai da compilacao da arvore (base CNF/LARP):
#   cargo build --locked --release -p wtv-dll      (target\release\d3d12_xs.dll, o motor)
#   dlls-xbox\compilar.cmd                         (target\dlls-xbox, as outras 10 DLLs do Xbox)
# O jogo abre pelo proprio programa, que o launcher copia como motor\GTAVI.exe no PC de cada jogador.
#
# Os shaders de troca (shader-replace) NAO entram: sao do larp e feitos a partir de programas do jogo. O motor.txt do
# pacote diz de que Release do larp o launcher de cada jogador os baixa (-LarpUrl, o tamanho e o SHA-256 que o GitHub
# da do arquivo, a pasta dentro dele) e a soma do conjunto dos arquivos, tirada da pasta -Shaders com que o motor foi
# testado: o launcher so aceita a pasta do larp se ela for igual.
#
# Duas coisas sao tiradas das copias que entram no pacote (o codigo fica igual, byte a byte):
# - os recursos do exe menos a versao: o icone de assets\icon.ico e de quem compila e pode vir da arte do jogo;
# - o nome da conta do Windows de quem compilou, nos caminhos C:\Users\<nome>\ que as bibliotecas deixam nas
#   mensagens de erro (trocado por x do mesmo tamanho).
#
# A pasta -Saida fica no formato do WTV_TESTE_PACOTE (versao.txt, notas.txt e os arquivos), para testar um launcher
# de debug sem o GitHub. As linhas das notas saem prontas: a do launcher ANTES da do motor.
#
# Exemplo:
#   powershell -NoProfile -ExecutionPolicy Bypass -File launcher\empacotar-motor.ps1 -Versao v0.7.0 -Saida <pasta> -Launcher <WelcomeToVice.exe>
param(
    [string]$Arvore = (Split-Path -Parent $PSScriptRoot),
    [string]$Dll = '',
    [string]$Xbox = '',
    [string]$Shaders = '',
    [Parameter(Mandatory = $true)][string]$Versao,
    [string]$Ajustes = '',
    [string]$Leiame = '',
    [string]$Launcher = '',
    [Parameter(Mandatory = $true)][string]$Saida,
    [Parameter(Mandatory = $true)][string]$LarpUrl,
    [Parameter(Mandatory = $true)][long]$LarpTamanho,
    [Parameter(Mandatory = $true)][string]$LarpSha256,
    [string]$LarpPasta = 'Larp/bin/shader-replace'
)
$ErrorActionPreference = 'Stop'
if (-not $Dll) { $Dll = Join-Path $Arvore 'target\release\d3d12_xs.dll' }
if (-not $Xbox) { $Xbox = Join-Path $Arvore 'target\dlls-xbox' }
$xbox_dlls = @('xmem', 'chad', 'xg_xs', 'XboxBvhBuilder', 'XCRDAPI', 'amd_fidelityfx_loader_xbox', 'libHttpClient.GDK', 'xapu', 'AcpHal', 'Bink2Scarlett') |
    ForEach-Object { Join-Path $Xbox "$_.dll" }
if (-not $Shaders) { $Shaders = Join-Path $Arvore 'target\shader-replace' }
if (-not $Ajustes) { $Ajustes = Join-Path $Arvore 'scripts\ajustes.cmd' }
if (-not $Leiame) { $Leiame = Join-Path $Arvore 'README.md' }
foreach ($f in @($Dll) + $xbox_dlls + @($Ajustes, $Leiame, (Join-Path $Arvore 'LICENSE'))) {
    if (-not (Test-Path -LiteralPath $f -PathType Leaf)) { throw "Falta $f" }
}
if (-not (Test-Path -LiteralPath $Shaders -PathType Container)) { throw "Falta $Shaders" }
if ($Versao -notmatch '^v\d+\.\d+\.\d+') { throw 'A versao vai no formato v0.7.0.' }
if ($Launcher -and -not (Test-Path -LiteralPath $Launcher -PathType Leaf)) { throw "Falta $Launcher" }
if ($LarpUrl -notmatch '^https://github\.com/(larpcity/larp|skuza-oss/vodka)/releases/download/[^/]+/[^/]+\.zip$') { throw 'O -LarpUrl tem de ser um .zip das Releases do larpcity/larp ou do skuza-oss/vodka.' }
if ($LarpSha256 -notmatch '^[0-9a-fA-F]{64}$' -or $LarpTamanho -le 0) { throw 'Falta o tamanho ou o SHA-256 do arquivo do larp.' }

# A soma do conjunto dos shaders, como o launcher a faz (steps.rs folder_set): "caminho sha256" por arquivo, em ordem.
$base = (Resolve-Path -LiteralPath $Shaders).Path.TrimEnd('\') + '\'
$linhas_sh = Get-ChildItem -LiteralPath $Shaders -Recurse -File | ForEach-Object {
    $_.FullName.Substring($base.Length).Replace('\', '/') + ' ' + (Get-FileHash -Algorithm SHA256 -LiteralPath $_.FullName).Hash.ToLower()
}
$linhas_sh = [string[]]$linhas_sh
[Array]::Sort($linhas_sh, [StringComparer]::Ordinal)
$texto_sh = ($linhas_sh | ForEach-Object { "$_`n" }) -join ''
$sha = [Security.Cryptography.SHA256]::Create()
$conjunto = -join ($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($texto_sh)) | ForEach-Object { $_.ToString('x2') })
$n_shaders = $linhas_sh.Count

Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class WtvRecursos {
    delegate bool EnumLang(IntPtr h, IntPtr type, IntPtr name, ushort lang, IntPtr p);
    [DllImport("kernel32", SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr LoadLibraryExW(string f, IntPtr h, uint flags);
    [DllImport("kernel32")] static extern bool FreeLibrary(IntPtr h);
    [DllImport("kernel32", SetLastError = true)] static extern bool EnumResourceLanguagesW(IntPtr h, IntPtr type, IntPtr name, EnumLang f, IntPtr p);
    [DllImport("kernel32", SetLastError = true)] static extern IntPtr FindResourceExW(IntPtr h, IntPtr type, IntPtr name, ushort lang);
    [DllImport("kernel32", SetLastError = true)] static extern IntPtr LoadResource(IntPtr h, IntPtr r);
    [DllImport("kernel32", SetLastError = true)] static extern IntPtr LockResource(IntPtr r);
    [DllImport("kernel32", SetLastError = true)] static extern uint SizeofResource(IntPtr h, IntPtr r);
    [DllImport("kernel32", SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr BeginUpdateResourceW(string f, bool deleteAll);
    [DllImport("kernel32", SetLastError = true)] static extern bool UpdateResourceW(IntPtr h, IntPtr type, IntPtr name, ushort lang, byte[] data, uint size);
    [DllImport("kernel32", SetLastError = true)] static extern bool EndUpdateResourceW(IntPtr h, bool discard);

    // Tira todos os recursos de `file`, menos a versao (tipo 16, nome 1).
    public static void SoVersao(string file) {
        IntPtr m = LoadLibraryExW(file, IntPtr.Zero, 0x2 /* LOAD_LIBRARY_AS_DATAFILE */);
        if (m == IntPtr.Zero) throw new Exception("LoadLibraryEx " + Marshal.GetLastWin32Error());
        var langs = new List<ushort>();
        byte[] data;
        try {
            EnumLang add = (h, t, n, l, p) => { langs.Add(l); return true; };
            EnumResourceLanguagesW(m, (IntPtr)16, (IntPtr)1, add, IntPtr.Zero);
            GC.KeepAlive(add);
            if (langs.Count != 1) throw new Exception("esperava uma versao, achei " + langs.Count);
            IntPtr r = FindResourceExW(m, (IntPtr)16, (IntPtr)1, langs[0]);
            uint size = SizeofResource(m, r);
            data = new byte[size];
            Marshal.Copy(LockResource(LoadResource(m, r)), data, 0, (int)size);
        } finally { FreeLibrary(m); }
        IntPtr u = BeginUpdateResourceW(file, true);
        if (u == IntPtr.Zero) throw new Exception("BeginUpdateResource " + Marshal.GetLastWin32Error());
        if (!UpdateResourceW(u, (IntPtr)16, (IntPtr)1, langs[0], data, (uint)data.Length)) throw new Exception("UpdateResource " + Marshal.GetLastWin32Error());
        if (!EndUpdateResourceW(u, false)) throw new Exception("EndUpdateResource " + Marshal.GetLastWin32Error());
    }
}
'@

$latin1 = [Text.Encoding]::GetEncoding(28591)
function Remove-Conta([string]$arquivo) {
    $nome = $env:USERNAME
    if (-not $nome) { return 0 }
    $antes = [IO.File]::ReadAllBytes($arquivo)
    $texto = $latin1.GetString($antes)
    $padrao = '(?i)(c:[\\/]users[\\/])' + [regex]::Escape($nome) + '(?=[\\/])'
    $troca = 'x' * $nome.Length
    $n = ([regex]::Matches($texto, $padrao)).Count
    $novo = [regex]::Replace($texto, $padrao, { param($m) $m.Groups[1].Value + $troca })
    $depois = $latin1.GetBytes($novo)
    if ($depois.Length -ne $antes.Length) { throw "o tamanho de $arquivo mudou" }
    if ($novo -match ('(?i)' + [regex]::Escape($nome))) { throw "ainda ha o nome da conta em $arquivo" }
    [IO.File]::WriteAllBytes($arquivo, $depois)
    return $n
}

# Os creditos: a secao do README.
$readme = [IO.File]::ReadAllLines($Leiame, [Text.Encoding]::UTF8)
$creditos = New-Object System.Collections.Generic.List[string]
$dentro = $false
foreach ($l in $readme) {
    if ($l -match '^## ') { $dentro = $l -match '^## Cr.ditos' }
    if ($dentro) { $creditos.Add($l) }
}
if ($creditos.Count -lt 3) { throw 'Nao achei a secao de creditos no README.' }

$sem_bom = New-Object System.Text.UTF8Encoding($false)
$stage = Join-Path $env:TEMP ('wtv-pacote-' + [guid]::NewGuid().ToString('N'))
try {
    New-Item -ItemType Directory -Force (Join-Path $stage 'motor'), (Join-Path $stage 'scripts') | Out-Null
    $dll_p = Join-Path $stage 'motor\d3d12_xs.dll'
    Copy-Item -LiteralPath $Dll $dll_p
    $n_dll = Remove-Conta $dll_p
    $n_exe = 0
    foreach ($x in $xbox_dlls) {
        $p = Join-Path $stage ('motor\' + (Split-Path -Leaf $x))
        Copy-Item -LiteralPath $x $p
        $n_exe += Remove-Conta $p
    }
    Copy-Item -LiteralPath $Ajustes (Join-Path $stage 'scripts\ajustes.cmd')
    Copy-Item -LiteralPath (Join-Path $Arvore 'LICENSE') (Join-Path $stage 'LICENSE')
    $marca = Join-Path $Arvore '.victory-root'
    if (Test-Path -LiteralPath $marca -PathType Leaf) {
        Copy-Item -LiteralPath $marca (Join-Path $stage '.victory-root')
    } else {
        [IO.File]::WriteAllText((Join-Path $stage '.victory-root'), "This marker file identifies the root of a WelcomeToVice folder.`r`n", $sem_bom)
    }
    $cabeca = "# WelcomeToVice $Versao`r`n`r`nO motor e o VODKA (fork do larp, do CNF), com as mudancas do projeto (licenca " +
        "GPL-3.0-or-later, em LICENSE). O codigo de cada versao esta no GitHub, na tag da versao.`r`n" +
        "Nada do jogo vem neste pacote: cada um usa a propria copia.`r`n`r`n"
    [IO.File]::WriteAllText((Join-Path $stage 'CREDITOS.md'), $cabeca + ($creditos -join "`r`n") + "`r`n", $sem_bom)
    $sha_exe = (Get-FileHash -Algorithm SHA256 -LiteralPath $dll_p).Hash.ToLower()
    $nota = @(
        '# O que o launcher precisa saber do motor deste pacote.',
        "versao=$Versao",
        'tela=1',
        'motor=d3d12_xs.dll',
        "dll_sha256=$sha_exe",
        $(if ($LarpUrl -match 'skuza-oss/vodka') { '# Os shaders de troca: do VODKA (fork do larp), baixados pelo launcher da Release do proprio VODKA e conferidos.' } else { '# Os shaders de troca: do larp, baixados pelo launcher da Release do proprio larp e conferidos.' }),
        "shaders_url=$LarpUrl",
        "shaders_tamanho=$LarpTamanho",
        "shaders_sha256=$($LarpSha256.ToLower())",
        "shaders_pasta=$LarpPasta",
        "shaders_conjunto=$conjunto"
    )
    [IO.File]::WriteAllText((Join-Path $stage 'motor\motor.txt'), ($nota -join "`r`n") + "`r`n", $sem_bom)

    New-Item -ItemType Directory -Force $Saida | Out-Null
    $zip = Join-Path $Saida 'WelcomeToVice-Motor.zip'
    if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
    & (Join-Path $env:SystemRoot 'System32\tar.exe') -a -c -f $zip -C $stage .victory-root motor scripts LICENSE CREDITOS.md
    if ($LASTEXITCODE -ne 0) { throw "O tar falhou ($LASTEXITCODE)." }
    $arquivos = (Get-ChildItem -LiteralPath $stage -Recurse -File -Force).Count
} finally {
    Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
}

$linhas = New-Object System.Collections.Generic.List[string]
if ($Launcher) {
    $dest = Join-Path $Saida 'WelcomeToVice-Instalador.exe'
    Copy-Item -LiteralPath $Launcher $dest -Force
    $sha_l = (Get-FileHash -Algorithm SHA256 -LiteralPath $dest).Hash.ToLower()
    $linhas.Add("- WelcomeToVice-Instalador.exe: o launcher e instalador (SHA-256 $sha_l)")
}
$sha_zip = (Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash.ToLower()
$linhas.Add("- WelcomeToVice-Motor.zip: o motor pronto e os ajustes do projeto (SHA-256 $sha_zip)")
[IO.File]::WriteAllText((Join-Path $Saida 'versao.txt'), "$Versao`r`n", $sem_bom)
[IO.File]::WriteAllText((Join-Path $Saida 'notas.txt'), ("## Arquivos`r`n" + ($linhas -join "`r`n") + "`r`n"), $sem_bom)

$mb = [math]::Round((Get-Item -LiteralPath $zip).Length / 1MB, 1)
Write-Output "Pacote: $zip ($mb MB, $arquivos arquivos)"
Write-Output "Nome da conta tirado de $n_dll caminhos da d3d12_xs.dll e $n_exe das DLLs do Xbox; motor do pacote $($sha_exe.Substring(0, 12))"
Write-Output "Shaders: $n_shaders arquivos de $Shaders, conjunto $($conjunto.Substring(0, 12)); o launcher baixa de $LarpUrl"
Write-Output 'Linhas para as notas da versao (nesta ordem):'
$linhas | ForEach-Object { Write-Output "  $_" }
Write-Output 'Nada foi publicado.'
