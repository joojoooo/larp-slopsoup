param(
    [string]$Destination,
    [string]$Dxc = $env:DXC,
    [string]$UpdateRuntime,
    [switch]$SkipRuntime,
    [switch]$BuildRuntime,
    [switch]$SkipCyboman,
    [switch]$Help
)

$ErrorActionPreference = 'Stop'

if ($Help) {
    Write-Host @'
Double-click build-larp.cmd to choose a destination and whether to create a runtime folder.

  build-larp.cmd -SkipRuntime     Build Larp and shaders with no prompts.
  build-larp.cmd -BuildRuntime    Build Larp and assemble the runtime with no prompts.
  -UpdateRuntime <path>           Update bin\larp.exe, bin\shader-replace, and SDK/Cyboman DLLs in an existing runtime (keeps data, settings, caches).
  -SkipCyboman                    Omit Cyboman FSR 4 DLLs when assembling or updating a runtime.
  -Destination <path>             Use this folder for larp-build (default R:\).
  -Dxc <path>                     Use a verified local x64 dxc.exe (or set DXC).
  -Help                           Show these instructions.

Passing -Destination on its own builds Larp and shaders only.
Build prerequisites are the x64 MSVC Rust toolchain pinned in rust-toolchain.toml,
Visual Studio C++ Build Tools, and a Windows SDK. The build downloads and verifies
Microsoft DXC unless a local compiler is supplied. Keep its companion DLLs with it.

Each run saves larp.exe, shader-replace, build-info.txt, and SHA256SUMS.txt under
<destination>\larp-build\<run>\output. A runtime build also creates a fresh Larp
folder beside output. Choose a destination outside the source checkout for it.

Larp contains start.cmd, bin\larp.exe, and bin\shader-replace from the same build,
plus the pinned x64 Agility SDK, SDL3, AMD FidelityFX, and Intel XeSS
redistributables downloaded from their publishers. At its root, build-info.txt and
SHA256SUMS.txt record the build and runtime files. The Windows installation running
Larp needs the Microsoft Visual C++ x64 Redistributable (https://aka.ms/vc14/vc_redist.x64.exe).
WorldSmith and Kerosene can be built separately using their guides in docs.

Double-click the staged start.cmd and select your unpacked game folder and console.
Larp writes these choices to settings.ini on first launch.
'@
    exit 0
}

function Invoke-Checked([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$(Split-Path -Leaf $Program) $($Arguments -join ' ') exited with code $LASTEXITCODE."
    }
}

function Get-VerifiedDownload([string]$Uri, [string]$Path, [string]$Sha256) {
    $ProgressPreference = 'SilentlyContinue'
    Invoke-WebRequest -UseBasicParsing -Uri $Uri -OutFile $Path
    if ((Get-FileHash -LiteralPath $Path).Hash -ne $Sha256) {
        throw "SHA-256 verification failed for $Uri."
    }
}

function Assert-VendorSignature([string]$Path, [string]$Organization) {
    $signature = Get-AuthenticodeSignature -LiteralPath $Path
    $subject = '(^|, )O=' + [regex]::Escape($Organization) + '(,|$)'
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch $subject) {
        throw "$Organization Authenticode verification failed for $(Split-Path -Leaf $Path) ($($signature.Status))."
    }
}

function Get-ReleaseDxc([string]$Work) {
    $archive = Join-Path $Work 'dxc.zip'
    $release = 'https://github.com/microsoft/DirectXShaderCompiler/releases/download/v1.10.2611/dxc_2026_11_26.zip'
    $expectedHash = 'c3a3a2ae487b80907671eb2b141749a875fe316f50de228d1bf20eb96374f113'
    Write-Host 'Downloading Microsoft DXC 1.10.2611.19...'
    Get-VerifiedDownload $release $archive $expectedHash

    $dxcDir = Join-Path $Work 'dxc'
    Expand-Archive -LiteralPath $archive -DestinationPath $dxcDir
    $bin = Join-Path $dxcDir 'bin\x64'
    foreach ($file in 'dxc.exe', 'dxcompiler.dll', 'dxil.dll') {
        Assert-VendorSignature (Join-Path $bin $file) 'Microsoft Corporation'
    }
    Join-Path $bin 'dxc.exe'
}

function Add-RuntimeDlls([string]$Bin, [string]$Work) {
    # Keep the redistributable in step with the SDK version exported by larp.exe.
    $agilitySource = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'apps\larp\src\agility.rs') -Raw
    if ($agilitySource -notmatch '(?m)^pub static D3D12SDKVersion: u32 = 620;\r?$') {
        throw 'Update the pinned runtime Agility SDK package to match apps/larp/src/agility.rs.'
    }

    $archives = @(
        @{
            Name = 'Agility SDK 1.620.2'
            Uri = 'https://api.nuget.org/v3-flatcontainer/microsoft.direct3d.d3d12/1.620.2/microsoft.direct3d.d3d12.1.620.2.nupkg'
            Sha256 = '70489669c2bbeaf318b62d72b0ac3e753d521387bfc848c9763791c4e920bfcc'
            Source = 'build\native\bin\x64'
            Folder = 'D3D12'
            Publisher = 'Microsoft Corporation'
            Files = 'D3D12Core.dll', 'd3d12SDKLayers.dll'
        }, @{
            Name = 'SDL 3.4.20'
            Uri = 'https://github.com/libsdl-org/SDL/releases/download/release-3.4.20/SDL3-3.4.20-win32-x64.zip'
            Sha256 = '368bed8b24e44ad9ea372990814f2343fcfb9e468abb7f8f4a3bc146c7304752'
            Source = '.'
            Folder = '.'
            Files = 'SDL3.dll'
        }, @{
            Name = 'XeSS SDK 3.0.2'
            Uri = 'https://github.com/intel/xess/releases/download/v3.0.2/XeSS_SDK_3.0.2.zip'
            Sha256 = '88b8a373f30e33f3558a77a93e634f11b8132fc3047ea1a8edeead32b8471990'
            Source = 'bin'
            Folder = 'xess'
            Publisher = 'Intel Corporation'
            Files = 'libxess.dll', 'libxess_fg.dll', 'libxell.dll'
        }
    )
    foreach ($sdk in $archives) {
        Write-Host "Downloading $($sdk.Name)..."
        $archive = Join-Path $Work "$($sdk.Name).zip"
        $extract = Join-Path $Work $sdk.Name
        Get-VerifiedDownload $sdk.Uri $archive $sdk.Sha256
        Expand-Archive -LiteralPath $archive -DestinationPath $extract
        $folder = Join-Path $Bin $sdk.Folder
        [void][IO.Directory]::CreateDirectory($folder)
        foreach ($file in $sdk.Files) {
            $source = Join-Path (Join-Path $extract $sdk.Source) $file
            if ($sdk.Publisher) { Assert-VendorSignature $source $sdk.Publisher }
            [IO.File]::Copy($source, (Join-Path $folder $file))
        }
    }

    # AMD publishes the DLLs in its SDK release commit.
    $fidelityFxName = 'FidelityFX SDK 2.4.0'
    $fidelityFxUri = 'https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/7539ae8b6568ad29ed78a753404351daf3b5cca7/Kits/FidelityFX/signedbin'
    $fidelityFxFiles = [ordered]@{
        'amd_fidelityfx_loader_dx12.dll' = 'e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb'
        'amd_fidelityfx_upscaler_dx12.dll' = 'aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace'
        'amd_fidelityfx_framegeneration_dx12.dll' = 'e6843252f58b0341a0d80f6a20bc0d840643ee95bc48c22cac08745344577bb6'
    }
    Write-Host "Downloading $fidelityFxName..."
    $folder = Join-Path $Bin 'fsr'
    [void][IO.Directory]::CreateDirectory($folder)
    foreach ($file in $fidelityFxFiles.Keys) {
        $path = Join-Path $folder $file
        Get-VerifiedDownload "$fidelityFxUri/$file" $path $fidelityFxFiles[$file]
        Assert-VendorSignature $path 'Advanced Micro Devices'
    }

    $notes = @($archives.Name) + $fidelityFxName

    if (-not $SkipCyboman) {
        # Release dll-2026-11-22 (RX 7000): Exact and Lite Exact only (lossy builds omitted).
        # Lite Exact uses unreleased local tools and both strip AMD's signature,
        # so the archive and each extracted DLL are pinned and verified by SHA-256.
        $cybomanName = 'Cyboman FSR 4 dll-2026-11-22 (RX 7000 Exact + Lite Exact, SHA-256 verified, unsigned)'
        $cybomanUri = 'https://github.com/zgauthier2000/fsr4-shader-performance-overrides/releases/download/dll-2026-11-22/fsr4.1.2-cyboman-rx7000-2026-11-22.zip'
        $cybomanZipHash = '734ad03724776cd79e324e97bee8b55bd645a79f8f79e57b580d6a5bb3f8e826'
        $cybomanFiles = [ordered]@{
            'exact\amd_fidelityfx_upscaler_dx12.dll'        = @{ Dest = 'amd_fidelityfx_upscaler_cyboman_exact.dll';      Sha256 = 'bc0d8dafcebc44f89b98febcd45442f02231f9a5d68f3265b364a04efb96b067' }
            '4.1.2l-exact\amd_fidelityfx_upscaler_dx12.dll' = @{ Dest = 'amd_fidelityfx_upscaler_cyboman_lite_exact.dll'; Sha256 = '07e549564506b74026ca5230b0af70fc33e49e6e2caed2d812a4eb8d1210affc' }
        }
        Write-Host 'Downloading Cyboman FSR 4 overrides (dll-2026-11-22, RX 7000 Exact & Lite Exact)...'
        $cybomanZip = Join-Path $Work 'cyboman-rx7000.zip'
        $cybomanExtract = Join-Path $Work 'cyboman-rx7000'
        Get-VerifiedDownload $cybomanUri $cybomanZip $cybomanZipHash
        Expand-Archive -LiteralPath $cybomanZip -DestinationPath $cybomanExtract
        foreach ($rel in $cybomanFiles.Keys) {
            $entry = $cybomanFiles[$rel]
            $src = Join-Path $cybomanExtract $rel
            $actualHash = (Get-FileHash -LiteralPath $src).Hash.ToLowerInvariant()
            if ($actualHash -ne $entry.Sha256) {
                throw "SHA-256 verification failed for Cyboman $rel."
            }
            [IO.File]::Copy($src, (Join-Path $folder $entry.Dest), $true)
        }
        $notice = Join-Path $cybomanExtract 'NOTICE.md'
        if (Test-Path -LiteralPath $notice -PathType Leaf) {
            [IO.File]::Copy($notice, (Join-Path $folder 'CYBOMAN-NOTICE.md'), $true)
        }
        Remove-Item -LiteralPath $cybomanExtract -Recurse -Force
        $notes += $cybomanName
    }

    $notes
}

function Assert-OutsideRepo([string]$Path, [string]$Message) {
    for ($parent = [IO.DirectoryInfo]::new($Path); $parent; $parent = $parent.Parent) {
        if (Test-Path -LiteralPath (Join-Path $parent.FullName '.larp-root') -PathType Leaf) {
            throw $Message
        }
    }
}

function Sync-LarpRuntime([string]$Stage, [string]$Target) {
    $targetFull = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Target)
    Assert-OutsideRepo $targetFull 'Choose a runtime update target outside the source checkout.'
    $targetBin = Join-Path $targetFull 'bin'
    [void][IO.Directory]::CreateDirectory($targetBin)

    $stageBin = Join-Path $Stage 'bin'
    [IO.File]::Copy((Join-Path $stageBin 'larp.exe'), (Join-Path $targetBin 'larp.exe'), $true)
    $targetShaders = Join-Path $targetBin 'shader-replace'
    if (Test-Path -LiteralPath $targetShaders) {
        Remove-Item -LiteralPath $targetShaders -Recurse -Force
    }
    Copy-Item -LiteralPath (Join-Path $stageBin 'shader-replace') -Destination $targetShaders -Recurse

    foreach ($file in Get-ChildItem -LiteralPath $stageBin -Recurse -File) {
        $rel = $file.FullName.Substring($stageBin.Length + 1)
        if ($rel -eq 'larp.exe' -or $rel.StartsWith('shader-replace\')) { continue }
        $dest = Join-Path $targetBin $rel
        [void][IO.Directory]::CreateDirectory((Split-Path -Parent $dest))
        [IO.File]::Copy($file.FullName, $dest, $true)
    }
    foreach ($obsolete in 'amd_fidelityfx_upscaler_cyboman_lossy.dll', 'amd_fidelityfx_upscaler_cyboman_lite_lossy.dll') {
        $obsoletePath = Join-Path (Join-Path $targetBin 'fsr') $obsolete
        if (Test-Path -LiteralPath $obsoletePath -PathType Leaf) {
            Remove-Item -LiteralPath $obsoletePath -Force
        }
    }
    $targetStart = Join-Path $targetFull 'start.cmd'
    if (-not (Test-Path -LiteralPath $targetStart -PathType Leaf)) {
        [IO.File]::Copy((Join-Path $Stage 'start.cmd'), $targetStart, $false)
    }
    [IO.File]::Copy((Join-Path $Stage 'build-info.txt'), (Join-Path $targetFull 'build-info.txt'), $true)
    [IO.File]::Copy((Join-Path $Stage 'SHA256SUMS.txt'), (Join-Path $targetFull 'SHA256SUMS.txt'), $true)
    Write-Host "Updated existing runtime in $targetFull (preserved data, settings, and caches)."
}

function New-LarpRuntime([string]$Output, [string]$Work, [string]$Run) {
    $stage = Join-Path $Work 'Larp'
    $bin = Join-Path $stage 'bin'
    [void][IO.Directory]::CreateDirectory($bin)
    Copy-Item -LiteralPath (Join-Path $Output 'larp.exe'), (Join-Path $Output 'shader-replace') -Destination $bin -Recurse
    [IO.File]::Copy((Join-Path $PSScriptRoot 'runtime\start.cmd'), (Join-Path $stage 'start.cmd'))

    $sdks = Add-RuntimeDlls $bin $Work
    $buildInfo = @(Get-Content -LiteralPath (Join-Path $Output 'build-info.txt'))
    [IO.File]::WriteAllLines((Join-Path $stage 'build-info.txt'), [string[]]($buildInfo + $sdks))
    $hashes = @(foreach ($file in Get-ChildItem -LiteralPath $stage -Recurse -File | Sort-Object FullName) {
        $relative = $file.FullName.Substring($stage.Length + 1).Replace('\', '/')
        $hash = (Get-FileHash -LiteralPath $file.FullName).Hash.ToLowerInvariant()
        "$hash  $relative"
    })
    [IO.File]::WriteAllLines((Join-Path $stage 'SHA256SUMS.txt'), [string[]]$hashes)

    $runtimePath = Join-Path $Run 'Larp'
    [IO.Directory]::Move($stage, $runtimePath)
    Write-Host "Runtime ready. Open $(Join-Path $runtimePath 'start.cmd') to play."
    if ($UpdateRuntime) {
        Sync-LarpRuntime $runtimePath $UpdateRuntime
    }
}

try {
    if ($BuildRuntime -and $SkipRuntime) { throw 'Choose either -BuildRuntime or -SkipRuntime.' }
    if ($UpdateRuntime -and $SkipRuntime) { throw 'Cannot combine -UpdateRuntime with -SkipRuntime.' }
    if ($UpdateRuntime) { $BuildRuntime = $true }
    if (-not ($PSBoundParameters.ContainsKey('Destination') -or $BuildRuntime -or $SkipRuntime)) {
        $Destination = Read-Host 'Build destination [R:\]'
        $answer = [string](Read-Host 'Create a fresh Larp runtime folder and download the runtime SDKs? [y/N]')
        $BuildRuntime = $answer.Trim() -match '^(y|yes)$'
    }
    $Destination = $Destination.Trim().Trim('"')
    if (-not $Destination) { $Destination = 'R:\' }
    $buildRoot = Join-Path ($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Destination)) 'larp-build'
    if ($BuildRuntime) {
        Assert-OutsideRepo $buildRoot 'Choose a destination outside the source checkout to create a runtime folder.'
    }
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
    if ($BuildRuntime) {
        try {
            New-LarpRuntime $output $work $run
        } catch {
            [Console]::Error.WriteLine("Runtime assembly failed. $($_.Exception.Message)")
            exit 1
        }
    }
} catch {
    [Console]::Error.WriteLine("Build failed. $($_.Exception.Message)")
    exit 1
}
