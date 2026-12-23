# The same small window in each language and look. Demo only. A capture checks that
# the app drew something; the headless layout tests check the actual control bounds.
param(
    [string]$Exe = (Join-Path $PSScriptRoot "..\dist\bolttorrent.exe"),
    [string]$Out = (Join-Path $PSScriptRoot "..\docs\screenshots\languages"),
    [ValidateRange(100, 125)][int]$TextSize = 125,
    [int]$DelayMs = 1000,
    # Only these languages ("hu", "pt-BR"); all of them without it.
    [string[]]$Lang = @(),
    [switch]$Quick
)
$ErrorActionPreference = "Stop"
$cases = [ordered]@{
    "checking" = "open=settings&section=advanced&settings-show=jump:set-num-MaxChecking"
    "downloads" = "open=settings&section=downloads"
    "gate" = "open=gate"
    "links" = "open=links"
    "startup" = "scenario=loading"
}
if (-not $Quick) {
    foreach ($s in "general", "appearance", "layout", "notifications", "speed", "connections",
        "network", "privacy", "search", "rss", "access", "advanced", "keys") {
        $cases["settings-$s"] = "open=settings&section=$s"
    }
    foreach ($d in "logs", "logpeers", "events", "lock", "confirm", "fixes", "updates", "rss",
        "search", "plugins", "create", "palette", "stats", "sessionstats", "achievements", "look",
        "exportsettings", "importsettings") {
        $cases["dialog-$d"] = "open=$d"
    }
    foreach ($d in "usefolder", "remove", "details", "health", "addpeers") {
        $cases["dialog-$d"] = "open=$d&pick=arch"
    }
    $cases["edit"] = "open=edit&bulk=3"
    $cases["source"] = "open=gate&src=none"
}

Add-Type -AssemblyName System.Drawing
$profileDir = Join-Path ([IO.Path]::GetTempPath()) ("bolt-shots-" + [guid]::NewGuid())
$savedAppData = $env:APPDATA
# English and Russian stand in the code, every other language is a file of languages\.
$langs = @("en", "ru") + @(Get-ChildItem (Join-Path $PSScriptRoot "..\languages") -Filter *.po | ForEach-Object { $_.BaseName })
if ($Lang) { $langs = $Lang }
try {
    $env:APPDATA = (New-Item -ItemType Directory -Path $profileDir).FullName
    foreach ($code in $langs) {
        $views = [ordered]@{}
        foreach ($look in "tablo", "classic") {
            foreach ($case in $cases.Keys) {
                $views["$look-$case"] = "look=$look&mode=intake&appearance={'text_size':$TextSize}&" + $cases[$case]
            }
        }
        $dest = Join-Path $Out $code
        & "$PSScriptRoot\gpui-shots.ps1" -Exe $Exe -Out $dest -Width 960 -Height 640 -Lang $code `
            -DelayMs $DelayMs -Extra $views -Only @($views.Keys)
        foreach ($name in $views.Keys) {
            $png = Join-Path $dest "$name.png"
            $bitmap = [Drawing.Bitmap]::new((Resolve-Path -LiteralPath $png).Path)
            try {
                # PrintWindow may return a blank bitmap if no GPU is available.
                $first = $bitmap.GetPixel(0, 0).ToArgb()
                $blank = $true
                for ($y = 12; $blank -and $y -lt $bitmap.Height; $y += 23) {
                    for ($x = 12; $x -lt $bitmap.Width; $x += 23) {
                        if ($bitmap.GetPixel($x, $y).ToArgb() -ne $first) { $blank = $false; break }
                    }
                }
                if ($blank) { throw "Blank capture in $png" }
            } finally { $bitmap.Dispose() }
        }
    }
} finally {
    $env:APPDATA = $savedAppData
    if ([IO.Directory]::Exists($profileDir) -and [IO.Directory]::GetFileSystemEntries($profileDir).Length -eq 0) {
        [IO.Directory]::Delete($profileDir)
    }
}
