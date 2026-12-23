# Builds dist\bolttorrent-setup.exe: the installer with BoltTorrent's exes and licence files inside.
# It installs nothing and touches nothing outside the build folder and dist\.
#
#   tools\make-setup.ps1                  # build the app and the setup (release), pack, check
#   tools\make-setup.ps1 -NoBuild         # pack what is already built
#   tools\make-setup.ps1 -Out D:\x.exe    # another place than dist\bolttorrent-setup.exe
#
# A build machine (.github\workflows\release.yml) sets BOLTTORRENT_RELEASE_DIR (the folder with the
# built bolttorrent.exe and bolttorrent-classic.exe) and BOLTTORRENT_VERSION (2.1.0); -ReleaseDir and
# -Version win over them. Without them: CARGO_TARGET_DIR (default C:\sb-target) and
# 2.1.0+<commit>[-dirty].
# Never asks anything; a failure ends it with exit code 1.
#
# How it goes: bolttorrent-setup.exe is built like any program, with a profile of its own (setup in Cargo.toml:
# half the size it has with release), then bolttorrent-pack appends the
# payload (zstd, a SHA-256 checksum in a footer) to a copy of it, so there is no build-order
# cycle. The result is opened once with --verify (it reads only its own file).
param(
    [string]$ReleaseDir = $env:BOLTTORRENT_RELEASE_DIR,
    [string]$Version = $env:BOLTTORRENT_VERSION,
    [string]$Out,
    [switch]$NoBuild,
    [int]$Level = 19
)
$ErrorActionPreference = "Stop"

# Text files that go next to the exes, by their name (bolttorrent_setup's state::DOCS); the ones
# missing in this checkout are skipped. The «with icons» licence covers the icons inside the setup's
# own window (its copy stays in the install folder).
$docs = @("LICENSE", "NOTICE", "THIRD-PARTY-NOTICES.md", "crates\bolttorrent_setup\assets\LICENSE-with-icons.txt")

function Invoke-Step([string]$what, [scriptblock]$run) {
    Write-Host "== $what"
    # cargo reports progress on stderr; only the exit code says whether a step failed
    $prev = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try { & $run } finally { $ErrorActionPreference = $prev }
    if ($LASTEXITCODE) { throw "$what failed (exit code $LASTEXITCODE)" }
}

try {
    $root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
    if (-not $env:CARGO_TARGET_DIR) {
        # a long path to target\ breaks the MSVC linker (LNK1104); a build machine's release
        # folder is <target>\release
        $env:CARGO_TARGET_DIR = if ($ReleaseDir) { Split-Path $ReleaseDir -Parent } else { "C:\sb-target" }
    }
    $built = Join-Path $env:CARGO_TARGET_DIR "release"
    if (-not $ReleaseDir) { $ReleaseDir = $built }

    if (-not $NoBuild) {
        # with BOLTTORRENT_RELEASE_DIR the app is built already: only the setup is left
        $builds = @(, @("--profile", "setup", "-p", "bolttorrent-setup"))
        if (-not $env:BOLTTORRENT_RELEASE_DIR) { $builds += , @("--release", "-p", "bolttorrent-desktop", "-p", "bolttorrent") }
        $locked = @(if ($env:GITHUB_ACTIONS) { "--locked" })   # @() around it: a lone string would be splatted by its letters
        Push-Location $root
        try {
            foreach ($asked in $builds) { Invoke-Step "cargo build $($asked -join ' ')" { cargo build @locked @asked } }
        } finally { Pop-Location }
    }

    $setup = Join-Path $env:CARGO_TARGET_DIR "setup\bolttorrent-setup.exe"
    $pack = Join-Path $env:CARGO_TARGET_DIR "setup\bolttorrent-pack.exe"
    $files = @("bolttorrent.exe", "bolttorrent-classic.exe") | ForEach-Object { Join-Path $ReleaseDir $_ }
    foreach ($f in @($setup, $pack) + $files) { if (-not (Test-Path $f)) { throw "not built: $f" } }
    foreach ($d in $docs) {
        $p = Join-Path $root $d
        if (Test-Path $p) { $files += $p } else { Write-Host "== (no $d in this checkout)" }
    }

    if (-not $Version) {
        $Version = "0"
        $m = Select-String -Path (Join-Path $root "crates\bolttorrent_desktop\Cargo.toml") -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
        if ($m) { $Version = $m.Matches[0].Groups[1].Value }
        $sha = (& git -C $root rev-parse --short HEAD 2>$null) | Select-Object -First 1
        $dirty = (& git -C $root status --porcelain --untracked-files=no 2>$null) | Select-Object -First 1
        if ($sha) { $Version += "+$sha" + $(if ($dirty) { "-dirty" } else { "" }) }
    }
    # the commit's time orders two builds of one version (a rebuild is not taken for a downgrade)
    $when = @()
    $ct = (& git -C $root log -1 --format=%ct 2>$null) | Select-Object -First 1
    if ($ct -match '^\d+$') { $when = @("--built", $ct) }

    if (-not $Out) { $Out = Join-Path $root "dist\bolttorrent-setup.exe" }
    New-Item -ItemType Directory -Force (Split-Path $Out -Parent) | Out-Null
    Invoke-Step "packing $Version into $Out" {
        & $pack --setup $setup --out $Out --version $Version @when --level $Level @files
    }

    # a windowed program: Start-Process -Wait for its exit code; --verify reads only its own file
    $check = Start-Process -FilePath $Out -ArgumentList "--verify" -WindowStyle Hidden -Wait -PassThru
    if ($check.ExitCode) { throw "$Out --verify failed (exit code $($check.ExitCode))" }
    $mb = [math]::Round((Get-Item $Out).Length / 1MB, 1)
    Write-Host "== $Out ($mb MB), $Version, checked"
    exit 0
} catch {
    Write-Host "make-setup: $($_.Exception.Message)" -ForegroundColor Red
    exit 1
}
