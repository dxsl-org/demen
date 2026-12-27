param(
    [string]$Version = "",
    [switch]$SkipBuild,
    [switch]$SkipInstaller,
    [switch]$RequireInstaller
)

$ErrorActionPreference = 'Stop'

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$cargoTomlPath = Join-Path $repoRoot "Cargo.toml"

if ([string]::IsNullOrWhiteSpace($Version)) {
    $cargoContent = Get-Content -Path $cargoTomlPath -Raw -Encoding UTF8
    if ($cargoContent -match '(?m)^version\s*=\s*"([^"]+)"') {
        $Version = $Matches[1]
    } else {
        throw "Could not extract workspace version from $cargoTomlPath"
    }
}

Write-Host "Packaging Demen v$Version for Windows (x86_64)..."

if (-not $SkipBuild) {
    Push-Location $repoRoot
    try {
        Write-Host "Building release binary (dw-ui)..."
        & cargo build --release --locked -p dw-ui --bin demen
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release failed with exit code $LASTEXITCODE"
        }
    } finally {
        Pop-Location
    }
}

$exePath = Join-Path $repoRoot "target\release\demen.exe"
if (-not (Test-Path $exePath)) {
    throw "Release binary not found at $exePath"
}

$distDir = Join-Path $repoRoot "dist"
if (Test-Path $distDir) {
    Remove-Item -Path $distDir -Recurse -Force
}
New-Item -Path $distDir -ItemType Directory | Out-Null

# 1. Portable ZIP package
$portableName = "Demen-Portable-$Version-windows-x86_64"
$stageDir = Join-Path $distDir $portableName
$zipPath = Join-Path $distDir "$portableName.zip"

New-Item -Path $stageDir -ItemType Directory | Out-Null
Copy-Item -Path $exePath -Destination (Join-Path $stageDir "demen.exe")
Set-Content -Path (Join-Path $stageDir "portable.flag") -Value "portable`n" -NoNewline -Encoding UTF8
Copy-Item -Path (Join-Path $PSScriptRoot "README-portable.txt") -Destination (Join-Path $stageDir "README.txt")
Copy-Item -Path (Join-Path $PSScriptRoot "mau-bao-cao.demen") -Destination (Join-Path $stageDir "mau-bao-cao.demen")
Copy-Item -Path (Join-Path $repoRoot "LICENSE-MIT") -Destination (Join-Path $stageDir "LICENSE-MIT")
Copy-Item -Path (Join-Path $repoRoot "THIRD_PARTY_NOTICES.md") -Destination (Join-Path $stageDir "THIRD_PARTY_NOTICES.md")

Write-Host "Creating portable archive: $zipPath"
Compress-Archive -Path $stageDir -DestinationPath $zipPath -CompressionLevel Optimal -Force
Remove-Item -Path $stageDir -Recurse -Force

if (-not (Test-Path $zipPath)) {
    throw "Failed to create portable archive at $zipPath"
}

# 2. Inno Setup Installer (.exe)
if (-not $SkipInstaller) {
    $iscc = $null
    $isccCmd = Get-Command "iscc" -ErrorAction SilentlyContinue
    if ($isccCmd) {
        $iscc = $isccCmd.Source
    } else {
        $candidates = @(
            "C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
            "C:\Program Files\Inno Setup 6\ISCC.exe",
            (Join-Path $env:LOCALAPPDATA "Programs\Inno Setup 6\ISCC.exe")
        )
        foreach ($candidate in $candidates) {
            if ($candidate -and (Test-Path $candidate)) {
                $iscc = $candidate
                break
            }
        }
    }

    if ($iscc) {
        $issPath = Join-Path $PSScriptRoot "demen.iss"
        Write-Host "Building installer with ISCC ($iscc)..."
        & $iscc "/DAppVersion=$Version" "/DExePath=$exePath" "/DOutputDir=$distDir" $issPath
        if ($LASTEXITCODE -ne 0) {
            throw "ISCC failed with exit code $LASTEXITCODE"
        }
        $setupPath = Join-Path $distDir "Demen-Setup-$Version-windows-x86_64.exe"
        if (-not (Test-Path $setupPath)) {
            throw "Expected installer not found at $setupPath"
        }
        Write-Host "Created installer: $setupPath"
    } elseif ($RequireInstaller) {
        throw "Inno Setup 6 compiler (ISCC.exe) not found and -RequireInstaller was specified."
    } else {
        Write-Warning "Inno Setup 6 compiler (ISCC.exe) not found locally; skipping .exe installer build."
    }
}

# 3. SHA256SUMS.txt
$artifacts = Get-ChildItem -Path $distDir -File |
    Where-Object { $_.Extension -in ".exe", ".zip" } |
    Sort-Object Name

$sumLines = foreach ($item in $artifacts) {
    $hash = (Get-FileHash -Path $item.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $($item.Name)"
}

$sumsPath = Join-Path $distDir "SHA256SUMS.txt"
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllLines($sumsPath, $sumLines, $utf8NoBom)

Write-Host "Generated checksums at $sumsPath"
Get-ChildItem -Path $distDir | Select-Object Name, Length
