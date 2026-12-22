# The text of a release's page on GitHub: the story of the version (docs\releases\<version>.md) with its pictures, the
# changes in short from CHANGELOG.md, and what to download. The Release workflow calls it; by hand it shows the page
# before there is one:
#
#   tools\release-notes.ps1 -Version 2.5.0 -Out notes.md
#
# -Ref: where the pictures and links point, the tag unless said otherwise. A version whose pictures were made after its
# tag takes the commit that has them.
param(
    [Parameter(Mandatory = $true)][string]$Version,
    [Parameter(Mandatory = $true)][string]$Out,
    [string]$Repo = "https://github.com/Piwqust/BoltTorrent",
    [string]$Ref
)
$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$utf8 = New-Object Text.UTF8Encoding $false
if (-not $Ref) { $Ref = "v$Version" }

$file = Join-Path $root "docs\releases\$Version.md"
if (-not (Test-Path $file)) { throw "no docs\releases\$Version.md: every version tells its story with pictures (docs\RELEASING.md)" }
$story = [IO.File]::ReadAllText($file, $utf8).Replace("`r`n", "`n")
$story = [regex]::Replace($story, '(?s)<!-- only here -->.*?<!-- /only here -->\n*', '')   # for a reader of the file itself
$story = [regex]::Replace($story, '\A# [^\n]*\n+', '')                                    # the page has a title

foreach ($m in [regex]::Matches($story, '(?:\]\(|src=")\.\./(media/[^)"]+)')) {
    $picture = $m.Groups[1].Value
    if (-not (Test-Path (Join-Path $root "docs\$picture"))) { throw "$Version.md shows docs/$picture, which is not there" }
}
if ($story -notmatch '\.\./media/releases/') { throw "$Version.md has no picture of its own (docs\media\releases\$Version)" }
$story = $story.Replace("](../media/", "]($Repo/raw/$Ref/docs/media/").Replace('src="../media/', "src=`"$Repo/raw/$Ref/docs/media/")
$story = $story.Replace("](../../", "]($Repo/blob/$Ref/")
$story = [regex]::Replace($story, '\]\((?=[\w.]+\.md\))', "]($Repo/blob/$Ref/docs/releases/")

$log = [IO.File]::ReadAllText((Join-Path $root "CHANGELOG.md"), $utf8).Replace("`r`n", "`n")
$part = [regex]::Match($log, "(?ms)^## $([regex]::Escape($Version)) [^\n]*\n(.*?)(?=^## |\z)")
if (-not $part.Success) { throw "CHANGELOG.md says nothing about $Version" }
$first = [regex]::Match($part.Groups[1].Value, '(?m)^(###|- )')                           # its cover and the link to the story stay out
$short = $part.Groups[1].Value.Substring($first.Index).Trim()

# A release's page, unlike a file, breaks the line at every line end: wrapped paragraphs and items become one line each.
function Join-Wrapped([string]$text) {
    $lines = New-Object Collections.Generic.List[string]
    foreach ($l in $text.Split("`n")) {
        $starts = $l -match '^\s*$|^(#|- |\* |\d+\. |\||!\[|<|```)'
        $before = if ($lines.Count) { $lines[$lines.Count - 1] } else { "" }
        if (-not $starts -and $before -notmatch '^\s*$|^(#|\||!\[|<|```)') { $lines[$lines.Count - 1] = "$before $($l.Trim())" }
        else { $lines.Add($l) }
    }
    $lines -join "`n"
}

$install = @'
## Install

| File | For |
| --- | --- |
| **bolttorrent-setup.exe** | The installer: for your user only, no administrator rights, with a Start menu shortcut and an entry in Settings → Apps. It updates itself from here |
| **bolttorrent-{VERSION}-windows-x64.zip** | The portable copy: unpack it anywhere and run `bolttorrent.exe`. It tells you about new versions, you replace the files |
| **bolttorrent-macos-arm64.dmg** | Mac with Apple silicon (M-series chip) |
| **bolttorrent-macos-x86_64.dmg** | Mac with an Intel processor |
| **bolttorrent-macos-universal.dmg** | Either Mac: both in one app, twice the size |

Already have BoltTorrent 2.1 or later? It finds this version by itself: **Settings → General → Updates**.

Windows 10 or 11, 64-bit. Your list and settings live in `%APPDATA%\bolttorrent` and survive updates.
The files have no Windows code signature yet, so SmartScreen may ask before the first start: **More info → Run anyway**.

macOS 13 or later. Check **Apple menu → About This Mac** to pick the right file. Open the disk image and drag
BoltTorrent into **Applications**. The app tells you about new versions and you replace it yourself.
The list and the settings live in `~/Library/Application Support/BoltTorrent`.
The app is not notarized by Apple, so macOS stops its first start: open **System Settings → Privacy & Security** and press **Open Anyway**.

<details>
<summary>Check what you downloaded</summary>

Checksums are in `SHA256SUMS.txt`. To see that a file was built by this repository:

```
gh attestation verify bolttorrent-setup.exe --repo {OWNER}
```

`bolttorrent-update.json` is for the app: the version, the installer's checksum and the changes, signed with BoltTorrent's key.

</details>
'@
$install = $install.Replace("`r`n", "`n").Replace("{VERSION}", $Version).Replace("{OWNER}", ($Repo -replace '^https://[^/]+/', ''))

$page = @(
    (Join-Wrapped $story).Trim()
    "<details>`n<summary>All changes</summary>`n`n$(Join-Wrapped $short)`n`n[All versions]($Repo/blob/$Ref/CHANGELOG.md)`n`n</details>"
    $install.Trim()
) -join "`n`n"
[IO.File]::WriteAllText([IO.Path]::GetFullPath([IO.Path]::Combine($PWD.Path, $Out)), "$page`n", $utf8)
Write-Host "$Out`: $($page.Length) characters, $([regex]::Matches($page, '!\[|<img ').Count) pictures"
