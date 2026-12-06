param(
    [string]$Destination,
    [string]$Dxc = $env:DXC
)

$ErrorActionPreference = 'Stop'

function Invoke-Checked([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$(Split-Path -Leaf $Program) $($Arguments -join ' ') exited with code $LASTEXITCODE."
    }
}

function Get-ReleaseDxc([string]$Work) {
    $archive = Join-Path $Work 'dxc.zip'
    $release = 'https://github.com/microsoft/DirectXShaderCompiler/releases/download/v1.10.2611/dxc_2026_11_26.zip'
    $expectedHash = 'c3a3a2ae487b80907671eb2b141749a875fe316f50de228d1bf20eb96374f113'
    Write-Host 'Downloading Microsoft DXC 1.10.2611.19...'
    $ProgressPreference = 'SilentlyContinue'
    Invoke-WebRequest -UseBasicParsing -Uri $release -OutFile $archive
    if ((Get-FileHash -LiteralPath $archive).Hash -ne $expectedHash) {
        throw 'The DXC archive SHA-256 does not match the Microsoft release.'
    }

    $dxcDir = Join-Path $Work 'dxc'
    Expand-Archive -LiteralPath $archive -DestinationPath $dxcDir
    $bin = Join-Path $dxcDir 'bin\x64'
    foreach ($file in 'dxc.exe', 'dxcompiler.dll', 'dxil.dll') {
        $signature = Get-AuthenticodeSignature -LiteralPath (Join-Path $bin $file)
        if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch '(^|, )O=Microsoft Corporation(,|$)') {
            throw "Microsoft Authenticode verification failed for $file ($($signature.Status))."
        }
    }
    Join-Path $bin 'dxc.exe'
}

try {
    if (-not $PSBoundParameters.ContainsKey('Destination')) {
        $Destination = Read-Host 'Build destination [R:\]'
    }
    $Destination = $Destination.Trim().Trim('"')
    if (-not $Destination) { $Destination = 'R:\' }
    $buildRoot = Join-Path ($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Destination)) 'larp-build'
    $runName = '{0:yyyyMMdd-HHmmss}-{1}' -f (Get-Date), [guid]::NewGuid().ToString('N').Substring(0, 8)
    $run = Join-Path $buildRoot $runName
    $work = Join-Path $run 'work'
    $stage = Join-Path $work 'output'

    $env:TEMP = Join-Path $work 'tmp'
    $env:TMP = $env:TEMP
    $env:TMPDIR = $env:TEMP
    $env:CARGO_HOME = Join-Path $buildRoot 'cargo'
    $targetDir = Join-Path $work 'target'
    $env:CARGO_TARGET_DIR = $targetDir
    $env:CARGO_BUILD_BUILD_DIR = $targetDir
    $env:LARP_SHADER_REPLACE_DIR = Join-Path $stage 'shader-replace'
    [void][IO.Directory]::CreateDirectory($env:TEMP)
    Write-Host "Build directory $run"

    if ($Dxc) { $Dxc = (Get-Item -LiteralPath $Dxc).FullName }
    Set-Location -LiteralPath $PSScriptRoot
    $toolchainConfig = Get-Content -LiteralPath 'rust-toolchain.toml' -Raw
    if ($toolchainConfig -notmatch '(?m)^channel\s*=\s*"([^"]+)"') {
        throw 'No pinned Rust channel found in rust-toolchain.toml.'
    }
    $target = 'x86_64-pc-windows-msvc'
    $toolchain = "$($Matches[1])-$target"
    $rustup = (Get-Command rustup.exe -CommandType Application).Source
    $rustVersion = Invoke-Checked $rustup @('run', $toolchain, 'rustc', '--version')
    $cargoVersion = Invoke-Checked $rustup @('run', $toolchain, 'cargo', '--version')

    $revision = 'Git commit unavailable'
    $git = Get-Command git.exe -CommandType Application -ErrorAction SilentlyContinue
    if ($git -and (Test-Path -LiteralPath '.git')) {
        $revision = 'Git commit ' + (Invoke-Checked $git.Source @('rev-parse', 'HEAD'))
        if (Invoke-Checked $git.Source @('--no-optional-locks', 'status', '--porcelain', '--untracked-files=normal')) {
            $revision += ' (working tree has changes)'
        }
    }

    if ($Dxc) {
        $env:DXC = $Dxc
    } else {
        $env:DXC = Get-ReleaseDxc $work
    }
    $dxcVersion = Invoke-Checked $env:DXC @('--version')

    Invoke-Checked $rustup @('run', $toolchain, 'cargo', 'fetch', '--locked', '--target', $target)
    Invoke-Checked $rustup @('run', $toolchain, 'cargo', 'build', '--release', '--locked', '--offline',
        '-p', 'larp', '--target', $target, '--target-dir', $targetDir)

    $larp = Join-Path $targetDir "$target\release\larp.exe"
    $hashes = @(foreach ($source in Get-ChildItem -LiteralPath 'shaders\replace' -File | Sort-Object Name) {
        $name = $source.Name
        if ($source.Extension -eq '.hlsl') {
            $name = $source.BaseName + '.dxil'
        } elseif ($source.Extension -notin '.views', '.interface') {
            continue
        }
        $compiled = Get-Item -LiteralPath (Join-Path $env:LARP_SHADER_REPLACE_DIR $name)
        if ($compiled.Length -eq 0) { throw "Empty shader output $name." }
        $hash = (Get-FileHash -LiteralPath $compiled.FullName).Hash
        if ($source.Extension -ne '.hlsl' -and $hash -ne (Get-FileHash -LiteralPath $source.FullName).Hash) {
            throw "Shader sidecar $name differs from its source."
        }
        "$($hash.ToLowerInvariant())  shader-replace/$name"
    })
    $exeHash = (Get-FileHash -LiteralPath $larp).Hash.ToLowerInvariant()
    [IO.File]::Copy($larp, (Join-Path $stage 'larp.exe'))
    [IO.File]::WriteAllLines((Join-Path $stage 'SHA256SUMS.txt'), [string[]](@("$exeHash  larp.exe") + $hashes))
    [IO.File]::WriteAllLines((Join-Path $stage 'build-info.txt'), [string[]](@($revision, $rustVersion, $cargoVersion) + $dxcVersion))

    $output = Join-Path $run 'output'
    [IO.Directory]::Move($stage, $output)
    Write-Host "`nBuild complete. larp.exe and shader-replace are in $output"
} catch {
    [Console]::Error.WriteLine("Build failed. $($_.Exception.Message)")
    exit 1
}
