param(
    [Parameter(Mandatory)][string]$KeroseneSource,
    [Parameter(Mandatory)][string]$ViceHookSource,
    [Parameter(Mandatory)][string]$MinHookSource,
    [Parameter(Mandatory)][string]$WorkDirectory
)

$ErrorActionPreference = 'Stop'

function Invoke-Checked([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$Program exited with code $LASTEXITCODE."
    }
}

function Confirm-Source([string]$Source, [string]$Patch) {
    $commit = Invoke-Checked git @('-C', $Source, 'rev-parse', 'HEAD')
    $diff = @(Invoke-Checked git @('-C', $Source, 'diff', '--no-ext-diff', '--no-textconv', 'HEAD', '--')) -replace '^ $', ''
    $extra = @(Invoke-Checked git @('-C', $Source, 'ls-files', '--others', '--'))
    $expected = if ($Patch) { (Get-Content -LiteralPath $Patch) -join "`n" } else { '' }
    if (($diff -join "`n") -cne $expected -or $extra.Count) {
        throw "Unexpected source changes or extra files in $Source."
    }
    $commit
}

if ($env:VSCMD_ARG_TGT_ARCH -ne 'x64') {
    throw 'Run this from the x64 MSVC developer environment.'
}
$compiler = (Get-Command cl.exe -CommandType Application).Source
$KeroseneSource = (Get-Item -LiteralPath $KeroseneSource).FullName
$ViceHookSource = (Get-Item -LiteralPath $ViceHookSource).FullName
$MinHookSource = (Get-Item -LiteralPath $MinHookSource).FullName
$kerosenePatch = Join-Path $PSScriptRoot 'kerosene-larp.patch'
$viceHookPatch = Join-Path $PSScriptRoot 'vicehook-larp.patch'
$keroseneCommit = Confirm-Source $KeroseneSource $kerosenePatch
$viceHookCommit = Confirm-Source $ViceHookSource $viceHookPatch
$minHookCommit = Confirm-Source $MinHookSource

$work = (New-Item -ItemType Directory -Path $WorkDirectory).FullName
$env:TEMP = $work
$env:TMP = $work
$env:TMPDIR = $work
$stage = (New-Item -ItemType Directory -Path (Join-Path $work 'output')).FullName
$obj = (New-Item -ItemType Directory -Path (Join-Path $work 'obj')).FullName

Push-Location -LiteralPath $obj
try {
    $common = @('/nologo', '/O2', '/MT', '/utf-8', '/W3')
    $cxx = $common + @('/std:c++17', '/Gy')
    $minHookFiles = @('buffer.c', 'hook.c', 'trampoline.c', 'hde/hde64.c') | ForEach-Object {
        Join-Path $MinHookSource "src/$_"
    }
    Invoke-Checked $compiler ($common + @('/c') + $minHookFiles)

    $viceHookFiles = @('audio.cpp', 'core.cpp', 'input.cpp', 'overlay.cpp', 'patterns.cpp', 'spawn.cpp', 'ttpf.cpp', 'vehparts.cpp') | ForEach-Object {
        Join-Path $ViceHookSource "src/$_"
    }
    Invoke-Checked $compiler ($cxx + @('/EHa', '/LD', '/DNOMINMAX', '/DWIN32_LEAN_AND_MEAN', "/I$MinHookSource\include") + $viceHookFiles + @(
        'buffer.obj', 'hook.obj', 'trampoline.obj', 'hde64.obj', 'user32.lib', 'gdi32.lib', 'ole32.lib',
        '/link', '/MACHINE:X64', "/IMPLIB:$obj\larp_kerosene_hook.lib", "/OUT:$stage\larp_kerosene_hook.dll"
    ))

    $keroseneFiles = Get-ChildItem -LiteralPath (Join-Path $KeroseneSource 'src') -File -Filter '*.cpp' |
        Where-Object { $_.Name -notin 'lab.cpp', 'selftest.cpp' } | Sort-Object Name |
        Select-Object -ExpandProperty FullName
    Invoke-Checked $compiler ($cxx + @('/EHsc', '/LD', '/DKEROSENE_LARP', '/D_CRT_SECURE_NO_WARNINGS',
        "/I$KeroseneSource\sdk\vicehook\inc") + $keroseneFiles + @(
        'larp_kerosene_hook.lib', 'user32.lib', 'gdi32.lib', '/link', '/MACHINE:X64', "/OUT:$stage\Kerosene.asi"
    ))
} finally {
    Pop-Location
}

Copy-Item -LiteralPath (Join-Path $KeroseneSource 'data') -Destination (Join-Path $stage 'Kerosene') -Recurse
$licenses = (New-Item -ItemType Directory -Path (Join-Path $stage 'licenses')).FullName
Copy-Item -LiteralPath (Join-Path $KeroseneSource 'LICENSE') -Destination (Join-Path $licenses 'Kerosene-LICENSE.txt')
Copy-Item -LiteralPath (Join-Path $KeroseneSource 'release/THIRD-PARTY.txt') -Destination $licenses
Copy-Item -LiteralPath (Join-Path $ViceHookSource 'LICENSE') -Destination (Join-Path $licenses 'ViceHook-LICENSE.txt')
Copy-Item -LiteralPath (Join-Path $ViceHookSource 'NOTICE.md') -Destination (Join-Path $licenses 'ViceHook-NOTICE.md')
Copy-Item -LiteralPath (Join-Path $MinHookSource 'LICENSE.txt') -Destination (Join-Path $licenses 'MinHook-LICENSE.txt')

$assetRoot = Join-Path $KeroseneSource 'data'
foreach ($file in Get-ChildItem -LiteralPath $assetRoot -Recurse -File) {
    $copy = Join-Path (Join-Path $stage 'Kerosene') $file.FullName.Substring($assetRoot.Length + 1)
    if ((Get-FileHash -LiteralPath $file.FullName).Hash -ne (Get-FileHash -LiteralPath $copy).Hash) {
        throw "Staged asset differs from its source: $copy"
    }
}

@(
    "Kerosene $keroseneCommit"
    "ViceHook $viceHookCommit"
    "MinHook $minHookCommit"
    "MSVC $((Get-Item -LiteralPath $compiler).VersionInfo.FileVersion)"
    "Windows SDK $env:WindowsSDKVersion"
    "kerosene-larp.patch SHA-256 $((Get-FileHash -LiteralPath $kerosenePatch).Hash)"
    "vicehook-larp.patch SHA-256 $((Get-FileHash -LiteralPath $viceHookPatch).Hash)"
) | Set-Content -LiteralPath (Join-Path $stage 'build-info.txt') -Encoding Ascii

$hashes = @(Get-ChildItem -LiteralPath $stage -Recurse -File | Sort-Object FullName | ForEach-Object {
    $relative = $_.FullName.Substring($stage.Length + 1).Replace('\', '/')
    "$((Get-FileHash -LiteralPath $_.FullName).Hash.ToLowerInvariant())  $relative"
})
$hashes | Set-Content -LiteralPath (Join-Path $stage 'SHA256SUMS.txt') -Encoding Ascii
Write-Host "Kerosene build complete: $stage"
