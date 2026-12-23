# Screenshots of the GPUI window (bolttorrent.exe) on the demo engine, covering all views.
# Each picture is taken by the program itself: it runs with --offscreen (window parked off
# screen, transparent, no focus, no taskbar button) and --shot <png> (PrintWindow after a delay,
# then exit). Every process is started hidden and waited for; one that hangs is stopped by its
# own PID.
#
#   tools\gpui-shots.ps1                          # all views into docs\screenshots\gpui
#   tools\gpui-shots.ps1 -Only air,intake         # some of them
#   tools\gpui-shots.ps1 -Lang ru -Out docs\screenshots\gpui-ru
#   tools\gpui-shots.ps1 -ViewsFile my.txt -Out ...  # only the caller's own, one "name|a=b&c=d" per line
#
# Several pictures are taken at once (-Jobs). A view may name its own size and language
# ("size=960x640", "lang=en"); the rest have -Width, -Height and -Lang.
param(
    [string]$Exe = (Join-Path $PSScriptRoot "..\dist\bolttorrent.exe"),
    [string]$Out = (Join-Path $PSScriptRoot "..\docs\screenshots\gpui"),
    [string[]]$Only = @(),
    [int]$Width = 1200,
    [int]$Height = 820,
    # One of the window's languages (`Lang` in i18n.rs); it says itself when it has no such one.
    [string]$Lang = "en",
    [int]$DelayMs = 1500,
    [int]$TimeoutSec = 40,
    # Views of the caller's own, added to the table below: name -> "a=b&c=d", as there
    # (tools\release-media.ps1 passes a release's).
    [System.Collections.IDictionary]$Extra = $null,
    # A text file of the caller's own views, "name|a=b&c=d" per line (# starts a comment): only
    # these are taken.
    [string]$ViewsFile = "",
    # How many windows are photographed at once.
    [ValidateRange(1, 16)][int]$Jobs = 6
)
$ErrorActionPreference = "Stop"

# The address options of the React demo; each a=b becomes the flag --a b.
$views = [ordered]@{
    "air"            = "mode=air"
    "air-brush"      = "brush=10-6"
    "air-details"    = "open=details&pick=blender"
    "air-files"      = "open=details&pick=blender&tab=2"
    "air-trackers"   = "open=details&pick=mit&tab=4"
    "air-gate"       = "open=gate"
    "air-lost"       = "scenario=lost"
    "air-light"      = "theme=light"
    "air-empty"      = "scenario=empty"
    "intake"         = "mode=intake"
    "intake-brush"   = "mode=intake&brush=12-7"
    "intake-details" = "mode=intake&open=details&pick=arch"
    "intake-files"   = "mode=intake&open=details&pick=kdenlive&tab=2"
    # Issue #42: what a check of chosen files found, file by file, and such a check under way.
    "chosen-files"         = "mode=intake&scenario=chosen&open=details&pick=1080p&tab=2"
    "chosen-files-classic" = "look=classic&mode=intake&scenario=chosen&open=details&pick=1080p&tab=2"
    "chosen-reading"         = "mode=intake&scenario=chosen&open=details&pick=2024&tab=2"
    "chosen-reading-classic" = "look=classic&mode=intake&scenario=chosen&open=details&pick=2024&tab=2"
    "chosen-files-large"   = "mode=intake&scenario=chosen&open=details&pick=1080p&tab=2&appearance={'text_size':125}"
    "intake-gate"    = "mode=intake&open=gate"
    "intake-source"  = "mode=intake&open=gate&src=none"
    # Several torrents in the add dialog, one that is in the list already, a disk too small.
    "intake-several" = "mode=intake&open=several"
    "intake-twin"    = "mode=intake&open=gate&src=C:\Users\you\Downloads\Arch Linux 2026.12.01.torrent"
    "intake-full"    = "mode=intake&scenario=troubles&open=gate"
    # «Создать .torrent»: a folder shared by link.
    "intake-share"   = "mode=intake&open=share"
    "intake-remove"  = "mode=intake&open=remove&pick=sintel"
    # The dialogs, Statistics and Awards at the biggest text; meant for -Width 960 -Height 640.
    "gate-large"          = "mode=intake&open=gate&appearance={'text_size':125}"
    "source-large"        = "mode=intake&open=gate&src=none&appearance={'text_size':125}"
    "create-large"        = "open=create&appearance={'text_size':125}"
    "links-large"         = "mode=intake&open=links&appearance={'text_size':125}"
    "edit-large"          = "mode=intake&open=edit&bulk=3&appearance={'text_size':125}"
    "logs-large"          = "open=logs&appearance={'text_size':125}"
    "events-large"        = "open=events&theme=light&appearance={'text_size':125}"
    "achievements-large"  = "open=achievements&theme=dark&appearance={'text_size':125}"
    "session-stats-large" = "mode=intake&open=sessionstats&theme=dark&appearance={'text_size':125}"
    # Issue #60: the speeds of the menus, and one that is typed once.
    "speeds"              = "mode=intake&open=speeds&theme=dark"
    "speeds-large"        = "look=classic&mode=intake&open=speeds&theme=light&appearance={'text_size':125}"
    "speed-once"          = "look=classic&mode=intake&open=speed&theme=light"
    "speed-once-torrent"  = "mode=intake&open=speed&pick=arch&theme=dark"
    "addpeers-large"      = "mode=intake&open=addpeers&pick=arch&appearance={'text_size':125}"
    "remove-large"        = "mode=intake&open=remove&pick=sintel&appearance={'text_size':125}"
    "stats-large"         = "open=stats&appearance={'text_size':125}"
    "lock-large"          = "look=classic&mode=intake&open=lock&appearance={'text_size':125}"
    "classic-gate"        = "look=classic&mode=intake&open=gate&theme=light"
    "classic-source"      = "look=classic&mode=intake&open=gate&src=none&theme=dark"
    # An address that gives a page, not a torrent.
    "gate-page"           = "mode=intake&open=gate&src=https://bt.example.org/forum/topic/7"
    # A disk with no room left, and another one that has it.
    "space-full"          = "look=classic&mode=intake&scenario=full&open=space"
    "classic-create"      = "look=classic&open=create&theme=light"
    "classic-addpeers"    = "look=classic&mode=intake&open=addpeers&pick=arch&theme=dark"
    "classic-remove"      = "look=classic&mode=intake&open=remove&pick=sintel&theme=light"
    "classic-logs"        = "look=classic&open=logs&theme=light"
    # A newer version (--update): the pill in the bar, the window of its news, what it says when
    # it needs the person, Settings' group.
    "update-coming"       = "scenario=plain&update=downloading"
    "update-ready"        = "scenario=plain&update=ready"
    "update-image"        = "scenario=plain&update=image&open=news"
    "update-stuck"        = "look=classic&update=image-stuck&open=news&theme=light"
    "update-no-right"     = "scenario=plain&update=no-right"
    "update-refused"      = "update=refused"
    "update-updated"      = "scenario=plain&update=updated"
    "update-classic"      = "look=classic&update=ready&theme=light"
    "update-classic-out"  = "look=classic&update=portable&theme=dark"
    "news"                = "scenario=plain&update=ready&open=news"
    "news-coming"         = "scenario=plain&update=downloading&open=news"
    "news-found"          = "scenario=plain&update=found&open=news"
    "news-installing"     = "scenario=plain&update=installing&open=news"
    "news-plain"          = "scenario=plain&update=plain&open=news"
    "news-failed"         = "scenario=plain&update=failed&open=news"
    "news-refused"        = "scenario=plain&update=refused&open=news"
    "news-no-right"       = "scenario=plain&update=no-right&open=news"
    "news-portable"       = "look=classic&update=portable&open=news&theme=light"
    "news-own"            = "scenario=plain&update=updated&open=whatsnew"
    "news-unknown"        = "scenario=plain&update=unknown&open=whatsnew"
    "news-large"          = "look=classic&update=ready&open=news&theme=light&appearance={'text_size':125}"
    "settings-update"     = "scenario=plain&update=ready&open=updates"
    "settings-update-image"    = "scenario=plain&update=image&open=updates"
    "settings-update-refused"  = "look=classic&update=refused&open=updates&theme=light"
    "settings-update-no-right" = "scenario=plain&update=no-right&open=updates"
    "intake-light"   = "mode=intake&theme=light"
    "intake-empty"   = "mode=intake&scenario=empty"
    "stats"          = "open=stats"
    "stats-light"    = "open=stats&theme=light"
    "settings"       = "open=settings"
    "settings-speed" = "open=settings&section=speed"
    "settings-net"   = "open=settings&section=network"
    "settings-access"= "open=settings&section=access"
    "settings-windows"     = "open=settings&section=windows"
    "settings-schedule"    = "open=settings&section=schedule"
    "settings-connections" = "open=settings&section=connections"
    "settings-privacy"     = "open=settings&section=privacy"
    "settings-folders"     = "open=settings&section=folders"
    "settings-search"      = "open=settings&section=search"
    "settings-logs"        = "open=settings&section=logs"
    "settings-keys"        = "open=settings&section=keys"
    # qBittorrent's adding and placing options («Загрузки»), in both looks.
    "settings-downloads"   = "open=settings&section=downloads&theme=dark"
    "settings-downloads-classic" = "look=classic&open=settings&section=downloads&theme=light"
    # Round 11, «Группы»: the two reference pages in the four themes, and at 125 % text (the
    # *-large ones are meant for -Width 960 -Height 640 too).
    "settings-downloads-light"         = "open=settings&section=downloads&theme=light"
    "settings-downloads-classic-dark"  = "look=classic&open=settings&section=downloads&theme=dark"
    "settings-connections-dark"        = "open=settings&section=connections&theme=dark"
    "settings-connections-light"       = "open=settings&section=connections&theme=light"
    "settings-connections-classic"     = "look=classic&open=settings&section=connections&theme=light"
    "settings-connections-classic-dark" = "look=classic&open=settings&section=connections&theme=dark"
    "settings-downloads-large"         = "open=settings&section=downloads&theme=dark&appearance={'text_size':125}"
    "settings-connections-large"       = "look=classic&open=settings&section=connections&theme=light&appearance={'text_size':125}"
    # Network, Privacy, Access and Shortcuts in «Группы» (round 11), both looks, dark and light.
    "settings-net-dark"            = "open=settings&section=network&theme=dark"
    "settings-net-light"           = "open=settings&section=network&theme=light"
    "settings-net-classic"         = "look=classic&open=settings&section=network&theme=light"
    "settings-net-classic-dark"    = "look=classic&open=settings&section=network&theme=dark"
    "settings-net-large"           = "open=settings&section=network&theme=dark&appearance={'text_size':125}"
    # What is wrong and what to do about it (views/settings/advice.rs): a busy port, a web interface
    # for this computer only and without a password, a folder on a drive that is away.
    "settings-net-unreached"       = "scenario=unreached&open=settings&section=network&theme=dark"
    "settings-access-unreached"    = "scenario=unreached&open=settings&section=access&theme=dark"
    "settings-downloads-unreached" = "look=classic&scenario=unreached&open=settings&section=downloads&theme=light"
    "settings-privacy-dark"        = "open=settings&section=privacy&theme=dark"
    "settings-privacy-light"       = "open=settings&section=privacy&theme=light"
    "settings-privacy-classic"     = "look=classic&open=settings&section=privacy&theme=light"
    "settings-privacy-classic-dark" = "look=classic&open=settings&section=privacy&theme=dark"
    "settings-privacy-large"       = "look=classic&open=settings&section=privacy&theme=light&appearance={'text_size':125}"
    "settings-access-dark"         = "open=settings&section=access&theme=dark"
    "settings-access-light"        = "open=settings&section=access&theme=light"
    "settings-access-classic"      = "look=classic&open=settings&section=access&theme=light"
    "settings-access-classic-dark" = "look=classic&open=settings&section=access&theme=dark"
    "settings-access-large"        = "open=settings&section=access&theme=light&appearance={'text_size':125}"
    "settings-keys-dark"           = "open=settings&section=keys&theme=dark"
    "settings-keys-light"          = "open=settings&section=keys&theme=light"
    "settings-keys-classic"        = "look=classic&open=settings&section=keys&theme=light"
    "settings-keys-classic-dark"   = "look=classic&open=settings&section=keys&theme=dark"
    "settings-keys-large"          = "look=classic&open=settings&section=keys&theme=dark&appearance={'text_size':125}"
    # Notifications, programs, e-mail and the RSS options, in both looks.
    "settings-notifications"     = "open=settings&section=notifications&theme=dark"
    "settings-notifications-classic" = "look=classic&open=settings&section=notifications&theme=light"
    "settings-rss"               = "open=settings&section=rss&theme=dark"
    # Round 11, «Группы» (sg-app): Notifications, RSS, Speed, Search and Advanced in the four
    # themes, and at 125 % text (the *-large ones are meant for -Width 960 -Height 640 too).
    "settings-notifications-light"        = "open=settings&section=notifications&theme=light"
    "settings-notifications-classic-dark" = "look=classic&open=settings&section=notifications&theme=dark"
    "settings-notifications-large"        = "open=settings&section=notifications&theme=dark&appearance={'text_size':125}"
    "settings-rss-light"                  = "open=settings&section=rss&theme=light"
    "settings-rss-classic"                = "look=classic&open=settings&section=rss&theme=light"
    "settings-rss-classic-dark"           = "look=classic&open=settings&section=rss&theme=dark"
    "settings-rss-large"                  = "look=classic&open=settings&section=rss&theme=light&appearance={'text_size':125}"
    "settings-speed-dark"                 = "open=settings&section=speed&theme=dark"
    "settings-speed-light"                = "open=settings&section=speed&theme=light"
    "settings-speed-classic"              = "look=classic&open=settings&section=speed&theme=light"
    "settings-speed-classic-dark"         = "look=classic&open=settings&section=speed&theme=dark"
    "settings-speed-large"                = "open=settings&section=speed&theme=dark&appearance={'text_size':125}"
    "settings-search-dark"                = "open=settings&section=search&theme=dark"
    "settings-search-light"               = "open=settings&section=search&theme=light"
    "settings-search-classic"             = "look=classic&open=settings&section=search&theme=light"
    "settings-search-classic-dark"        = "look=classic&open=settings&section=search&theme=dark"
    "settings-search-large"               = "look=classic&open=settings&section=search&theme=light&appearance={'text_size':125}"
    "settings-advanced-light"             = "open=settings&section=advanced&theme=light"
    "settings-advanced-classic-dark"      = "look=classic&open=settings&section=advanced&theme=dark"
    "settings-advanced-large"             = "open=settings&section=advanced&theme=dark&appearance={'text_size':125}"
    "rss-classic"                = "look=classic&mode=intake&open=rss&theme=light"
    "air-table"      = "mode=air&view=table"
    "intake-table"   = "mode=intake&view=table"
    "intake-bulk"    = "mode=intake&bulk=3"
    "intake-peers"   = "mode=intake&open=details&pick=arch&tab=3"
    "logs"           = "open=logs"
    "create"         = "open=create"
    # BEP 52: the demo's Fedora image is a hybrid v1 + v2 torrent (format and v2 hash).
    "intake-details-v2" = "mode=intake&open=details&pick=fedora&theme=dark"
    "classic-v2"     = "mode=intake&look=classic&theme=light&pick=fedora&open=details-window"
    # The GPUI window has no player of its own (Play opens the owner's player): plain Intake.
    "player"         = "mode=intake&open=player&pick=sintel"
    "addpeers"       = "mode=intake&open=addpeers&pick=arch"
    "intake-options" = "mode=intake&open=details&pick=arch&tab=5"
    "air-options"    = "open=details&pick=blender&tab=5"
    "intake-trackers"= "mode=intake&open=details&pick=arch&tab=4"
    "rss"            = "mode=intake&open=rss"
    # The toasts (the demo engine sends none by itself): a note, an error, the countdown.
    "toast"          = "mode=intake&toast=all"
    "air-unreachable"= "reach=none"
    # Round 12 fixes: a lost adapter and a torrent in error, both looks, light and dark, and
    # at 125 % text (the *-large ones are meant for -Width 960 -Height 640).
    "r12-lost-dark"         = "scenario=lost&theme=dark"
    "r12-lost-light"        = "scenario=lost&theme=light"
    "r12-lost-classic"      = "look=classic&mode=air&scenario=lost&theme=light"
    "r12-lost-classic-dark" = "look=classic&mode=air&scenario=lost&theme=dark"
    "r12-lost-large"        = "scenario=lost&theme=dark&appearance={'text_size':125}"
    "r12-error-light"       = "open=details&pick=dos&theme=light"
    "r12-error-dark"        = "open=details&pick=dos&theme=dark"
    "r12-error-classic"     = "mode=air&look=classic&theme=light&pick=dos"
    "r12-error-large"       = "open=details&pick=dos&theme=dark&appearance={'text_size':125}"
    # Round 13, the first start without an adapter («Вид и подсказки»): both looks, dark and
    # light, both tabs; the *-large ones are meant for -Width 960 -Height 640.
    "r13-first-tablo-air-dark" = "look=tablo&mode=air&scenario=noadapter&theme=dark"
    "r13-first-tablo-air-dark-large" = "look=tablo&mode=air&scenario=noadapter&theme=dark&appearance={'text_size':125}"
    "r13-first-tablo-air-light" = "look=tablo&mode=air&scenario=noadapter&theme=light"
    "r13-first-tablo-air-light-large" = "look=tablo&mode=air&scenario=noadapter&theme=light&appearance={'text_size':125}"
    "r13-first-tablo-intake-dark" = "look=tablo&mode=intake&scenario=noadapter&theme=dark"
    "r13-first-tablo-intake-dark-large" = "look=tablo&mode=intake&scenario=noadapter&theme=dark&appearance={'text_size':125}"
    "r13-first-tablo-intake-light" = "look=tablo&mode=intake&scenario=noadapter&theme=light"
    "r13-first-tablo-intake-light-large" = "look=tablo&mode=intake&scenario=noadapter&theme=light&appearance={'text_size':125}"
    "r13-first-classic-air-dark" = "look=classic&mode=air&scenario=noadapter&theme=dark"
    "r13-first-classic-air-dark-large" = "look=classic&mode=air&scenario=noadapter&theme=dark&appearance={'text_size':125}"
    "r13-first-classic-air-light" = "look=classic&mode=air&scenario=noadapter&theme=light"
    "r13-first-classic-air-light-large" = "look=classic&mode=air&scenario=noadapter&theme=light&appearance={'text_size':125}"
    "r13-first-classic-intake-dark" = "look=classic&mode=intake&scenario=noadapter&theme=dark"
    "r13-first-classic-intake-dark-large" = "look=classic&mode=intake&scenario=noadapter&theme=dark&appearance={'text_size':125}"
    "r13-first-classic-intake-light" = "look=classic&mode=intake&scenario=noadapter&theme=light"
    "r13-first-classic-intake-light-large" = "look=classic&mode=intake&scenario=noadapter&theme=light&appearance={'text_size':125}"
    # Round 12 fixes: the empty Intake keeps Search and RSS; a download's chart; toasts beside
    # the details; the add dialog's steps, format chip and folded options.
    "r12-empty-dark"        = "mode=intake&scenario=empty&theme=dark"
    "r12-empty-light"       = "mode=intake&scenario=empty&theme=light"
    "r12-empty-air"         = "mode=air&scenario=empty&theme=dark"
    "r12-empty-classic"     = "look=classic&mode=intake&scenario=empty&theme=light"
    "r12-search-none"       = "mode=intake&open=search&indexers=none&theme=dark"
    "r12-chart-down"        = "mode=intake&open=details&pick=arch&theme=dark"
    "r12-chart-down-light"  = "mode=intake&open=details&pick=arch&theme=light"
    "r12-toasts"            = "mode=intake&pick=arch&toast=all&theme=dark"
    "r12-toasts-classic"    = "look=classic&mode=intake&pick=arch&toast=all&theme=light"
    "r12-toasts-right"      = "look=classic&mode=intake&pick=arch&toast=all&theme=dark&layout=classic-right"
    "r12-gate"              = "mode=intake&open=gate&pick=fedora&theme=dark"
    "r12-gate-light"        = "mode=intake&open=gate&theme=light"
    "r12-gate-classic"      = "look=classic&mode=intake&open=gate&theme=light"
    "r12-gate-large"        = "mode=intake&open=gate&theme=dark&appearance={'text_size':125}"
    "r12-tabs-merged"       = "theme=dark&pick=arch&layout=tabs-merged"
    "search"         = "mode=intake&open=search&q=amd64"
    "rss-rules"      = "mode=intake&open=rss&rss=rules"
    "rss-test"       = "mode=intake&open=rss&rss=test"
    "rss-more"       = "mode=intake&open=rss&rss=more"
    "rss-found"      = "mode=intake&open=rss&rss=found"
    "rss-unanswered" = "mode=intake&open=rss&rss=unanswered"
    "rss-more-light" = "mode=intake&open=rss&rss=more&theme=light"
    "search-noidx"   = "mode=intake&open=search&indexers=none"
    # Search plugins (qBittorrent's format): the dialog, and search in both looks.
    "search-plugins" = "mode=intake&open=plugins"
    "search-plugins-none" = "mode=intake&open=plugins&indexers=none"
    "search-archive" = "mode=intake&open=search&indexers=none&q=night"
    "search-slow"    = "mode=intake&open=search&q=ubuntu slow fail"
    "search-nothing" = "mode=intake&open=search&q=nothing-like-it"
    "search-light"   = "mode=intake&open=search&q=ubuntu&theme=light"
    "search-classic" = "look=classic&mode=intake&open=search&q=sintel&theme=light"
    "palette"        = "open=palette"
    "mini"           = "mode=intake&open=mini"
    "mini-air"       = "open=mini"
    "mini-light"     = "mode=intake&open=mini&theme=light"
    # Only uploads run, and both kinds together: one list, one mini window.
    "mini-uploads"   = "scenario=few&open=mini"
    "mini-plain"     = "scenario=plain&open=mini"
    # Tablo's details panel (round 8): the journal tab, light and dark, a single-file torrent.
    "air-journal"         = "open=details&pick=blender&tab=6"
    "air-journal-light"   = "open=details&pick=blender&tab=6&theme=light"
    "air-panel-light"     = "open=details&pick=ubuntu&theme=light"
    # A torrent in error (its files changed): the panel and Classic's pane say why.
    "air-error"           = "open=details&pick=dos"
    "classic-error"       = "mode=air&look=classic&theme=dark&pick=dos"
    "intake-journal"      = "mode=intake&open=details&pick=arch&tab=6&theme=dark"
    "classic-journal"     = "mode=air&look=classic&theme=light&open=details&pick=blender&tab=6"
    "air-table-panel"     = "mode=air&view=table&open=details&pick=blender&tab=3"
    # Both networks in one tab, light, a seed picked (tabs-merged below has a download).
    "tabs-merged-light"   = "pick=blender&layout=tabs-merged&theme=light"
    # The right column with a torrent selected (since round 8: its details panel).
    "intake-inspect" = "mode=intake&pick=arch"
    "air-inspect"    = "pick=blender"
    "intake-inspect-light" = "mode=intake&pick=arch&theme=light"
    # Dark twins of the views above, whatever theme the owner saved.
    "intake-dark"         = "mode=intake&theme=dark"
    "air-dark"            = "mode=air&theme=dark"
    "intake-inspect-dark" = "mode=intake&pick=arch&theme=dark"
    "air-inspect-dark"    = "pick=blender&theme=dark"
    "intake-details-dark" = "mode=intake&open=details&pick=arch&theme=dark"
    "intake-table-dark"   = "mode=intake&view=table&theme=dark"
    "stats-dark"          = "open=stats&theme=dark"
    "mini-dark"           = "mode=intake&open=mini&theme=dark"
    "mini-air-dark"       = "open=mini&theme=dark"
    "toast-dark"          = "mode=intake&toast=all&theme=dark"
    # «Классика»: the second look (table, sidebar, details pane below). classic-narrow is
    # meant for a run with -Width 960 -Height 640.
    "classic"        = "mode=intake&look=classic&theme=dark&pick=arch"
    "classic-air"    = "mode=air&look=classic&theme=dark&pick=blender"
    "classic-light"  = "mode=intake&look=classic&theme=light&pick=arch"
    "classic-peers"  = "mode=intake&look=classic&theme=light&open=details&pick=arch&tab=3"
    "classic-files"  = "mode=intake&look=classic&theme=dark&open=details&pick=kdenlive&tab=2"
    "classic-trackers" = "mode=intake&look=classic&theme=dark&open=details&pick=arch&tab=4"
    "classic-options"  = "mode=intake&look=classic&theme=light&open=details&pick=arch&tab=5"
    "classic-narrow" = "mode=intake&look=classic&theme=dark&pick=arch"
    "classic-stats"  = "look=classic&theme=dark&open=stats"
    "classic-stats-light" = "look=classic&theme=light&open=stats"
    "classic-stats-year"  = "look=classic&theme=dark&open=stats&stats-period=12m"
    "classic-stats-empty" = "look=classic&theme=light&open=stats&scenario=empty"
    # Statistics by period, empty and on its first day. A run with -Height 1900 shows the
    # whole page.
    "stats-week"     = "open=stats&stats-period=7d&theme=dark"
    "stats-year"     = "open=stats&stats-period=12m&theme=dark"
    "stats-all"      = "open=stats&stats-period=all&theme=light"
    # One direction alone, today by the hour, and a history of twelve days.
    "stats-sent"     = "open=stats&stats-flow=sent&theme=dark"
    "stats-received" = "open=stats&stats-flow=received&theme=dark"
    "stats-today"    = "open=stats&stats-period=1d&theme=dark"
    "stats-young"    = "open=stats&scenario=young&theme=dark"
    "classic-stats-sent"     = "look=classic&theme=dark&open=stats&stats-flow=sent"
    "classic-stats-received" = "look=classic&theme=light&open=stats&stats-flow=received"
    "stats-empty"    = "open=stats&scenario=empty&theme=dark"
    # The awards in Statistics: none earned, the first one, only secrets left, every one.
    "stats-awards-none"    = "open=stats&scenario=plain&awards=none"
    "stats-awards-one"     = "open=stats&scenario=plain&awards=one"
    "stats-awards-secrets" = "open=stats&scenario=plain&awards=secrets"
    "stats-awards-all"     = "open=stats&awards=all"
    "stats-firstday" = "open=stats&scenario=firstday&theme=light"
    # The pointer on a column of the chart and on an hour of the week's map.
    "stats-hover"    = "open=stats&theme=dark&stats-hover=26,6,21"
    # «Итоги месяца» as a picture to share.
    "month-picture"         = "open=month&theme=dark"
    "classic-month-picture" = "look=classic&theme=light&open=month"
    "classic-stats-hover" = "look=classic&theme=light&open=stats&stats-period=12m&stats-hover=9,3,9"
    "classic-settings" = "mode=intake&look=classic&theme=dark&open=settings"
    # Commands for many torrents at once: "Add links", the bulk edit, the event journal.
    "links"          = "mode=intake&open=links"
    "classic-links"  = "mode=intake&look=classic&theme=dark&open=links"
    "edit"           = "mode=intake&open=edit&bulk=3"
    "classic-edit"   = "mode=intake&look=classic&theme=light&open=edit&pick=arch"
    "edit-air"       = "mode=air&open=edit&pick=blender&theme=dark"
    "edit-limits"    = "mode=intake&open=limits&bulk=3"
    # The shortcuts that work now: for a torrent and in a dialog.
    "shortcuts"      = "open=keys"
    "classic-shortcuts" = "look=classic&open=keys&theme=light"
    "events"         = "open=events"
    "classic-events" = "look=classic&theme=light&open=events"
    "classic-air-light" = "mode=air&look=classic&theme=light&pick=blender"
    # Awards: the gallery in both looks and both themes, the toasts of an unlock.
    "achievements"         = "open=achievements&theme=dark"
    "achievements-light"   = "open=achievements&theme=light"
    "classic-achievements" = "look=classic&theme=dark&open=achievements"
    "classic-achievements-light" = "look=classic&theme=light&open=achievements"
    "toast-achievement"    = "toast=achievement&theme=dark"
    "toast-achievement-light" = "look=classic&toast=achievement&theme=light"
    "look-picker"    = "open=look&theme=dark"
    "look-picker-light" = "open=look&theme=light"
    "settings-look"  = "open=settings&theme=dark"
    # Arrangements of the user's (layout=<name>: tools\layouts\<name>.json).
    "classic-pane-right" = "mode=intake&look=classic&theme=dark&pick=arch&layout=classic-right"
    "classic-pane-right-peers" = "mode=intake&look=classic&theme=light&open=details&pick=arch&tab=3&layout=classic-right"
    "classic-columns"    = "mode=intake&look=classic&theme=light&pick=arch&layout=classic-columns"
    "classic-folded"     = "mode=intake&look=classic&theme=dark&pick=arch&layout=classic-folded"
    "classic-bare"       = "mode=intake&look=classic&theme=light&pick=arch&layout=classic-bare"
    "tablo-left"         = "mode=intake&pick=arch&theme=dark&layout=tablo-left"
    "tablo-left-light"   = "mode=intake&pick=arch&theme=light&layout=tablo-left"
    "tablo-tiles"        = "mode=intake&theme=dark&layout=tablo-tiles"
    "settings-layout"    = "open=settings&section=layout&theme=dark"
    "settings-layout-classic" = "look=classic&open=settings&section=layout&theme=light"
    # The column hidden: the details come as the drawer (Tablo, both networks).
    "drawer-air"         = "open=details&pick=blender&layout=tablo-drawer"
    "drawer-intake-files" = "mode=intake&open=details&pick=kdenlive&tab=2&layout=tablo-drawer"
    "drawer-intake-peers" = "mode=intake&open=details&pick=arch&tab=3&layout=tablo-drawer"
    "drawer-intake-options" = "mode=intake&open=details&pick=arch&tab=5&layout=tablo-drawer"
    "drawer-intake-trackers" = "mode=intake&open=details&pick=arch&tab=4&layout=tablo-drawer"
    # Tablo at 125 % text: the panel's tabs, the drawer's peers, the bulk bar, the table.
    "large-intake-peers"  = "mode=intake&open=details&pick=arch&tab=3&appearance={'text_size':125}"
    "large-intake-files"  = "mode=intake&open=details&pick=kdenlive&tab=2&appearance={'text_size':125}"
    "large-drawer-peers"  = "mode=intake&open=details&pick=arch&tab=3&layout=tablo-drawer&appearance={'text_size':125}"
    "large-drawer-options" = "mode=intake&open=details&pick=arch&tab=5&layout=tablo-drawer&appearance={'text_size':125}"
    "large-intake-bulk"   = "mode=intake&bulk=3&appearance={'text_size':125}"
    "large-air-table"     = "mode=air&view=table&appearance={'text_size':125}"
    "tabs-merged"       = "theme=dark&pick=arch&layout=tabs-merged"
    "tabs-merged-classic" = "look=classic&theme=light&pick=arch&layout=tabs-merged"
    "tabs-renamed"       = "mode=intake&theme=dark&layout=tabs-renamed"
    "settings-tabs-merged" = "open=settings&section=layout&theme=dark&layout=tabs-merged"
    # Panels in windows of their own; meant for a run with -Width 760 -Height 560.
    "stats-window"       = "open=stats-window&theme=dark"
    "details-window"     = "mode=intake&pick=arch&open=details-window&theme=dark"
    "details-window-classic" = "mode=intake&look=classic&pick=arch&open=details-window&theme=light"
    # The add dialog in a window of its own (issue #58), which takes the size it needs.
    "add-window"         = "mode=intake&open=gate-window&theme=dark"
    "add-window-source"  = "mode=intake&open=gate-window&src=none&theme=light"
    "add-window-several" = "mode=intake&open=several-window&theme=dark"
    "add-window-links"   = "mode=intake&open=links-window&theme=light"
    "add-window-page"    = "mode=intake&open=gate-window&src=https://bt.example.org/forum/topic/7&theme=dark"
    "add-window-twin"    = "look=classic&mode=intake&open=gate-window&src=C:\Users\you\Downloads\Arch Linux 2026.12.01.torrent&theme=light"
    "add-window-full"    = "mode=intake&scenario=troubles&open=gate-window&theme=dark"
    "add-window-air"     = "mode=air&open=gate-window&theme=dark"
    # «Оформление»: the page in both looks and modes.
    "appearance"               = "open=settings&section=appearance&theme=dark"
    "appearance-light"         = "open=settings&section=appearance&theme=light"
    "appearance-classic"       = "look=classic&open=settings&section=appearance&theme=dark"
    "appearance-classic-light" = "look=classic&open=settings&section=appearance&theme=light"
    # Each theme preset of each look (--preset brings its look and light/dark).
    "preset-night"            = "look=tablo&preset=night&mode=intake&pick=arch"
    "preset-graphite"         = "look=tablo&preset=graphite&mode=intake&pick=arch"
    "preset-midnight"         = "look=tablo&preset=midnight&mode=intake&pick=arch"
    "preset-contrast"         = "look=tablo&preset=contrast&mode=intake&pick=arch"
    "preset-paper"            = "look=tablo&preset=paper&mode=intake&pick=arch"
    "preset-sand"             = "look=tablo&preset=sand&mode=intake&pick=arch"
    "preset-chalk"            = "look=tablo&preset=chalk&mode=intake&pick=arch"
    "preset-classic-dark"     = "look=classic&preset=classic-dark&mode=intake&pick=arch"
    "preset-fjord"            = "look=classic&preset=fjord&mode=intake&pick=arch"
    "preset-oled"             = "look=classic&preset=oled&mode=intake&pick=arch"
    "preset-classic-contrast" = "look=classic&preset=classic-contrast&mode=intake&pick=arch"
    "preset-classic-light"    = "look=classic&preset=classic-light&mode=intake&pick=arch"
    "preset-frost"            = "look=classic&preset=frost&mode=intake&pick=arch"
    "preset-parchment"        = "look=classic&preset=parchment&mode=intake&pick=arch"
    # A custom appearance: own accent, Segoe UI Variable, bigger text, compact rows, square corners.
    "appearance-custom"         = "mode=intake&pick=arch&theme=dark&appearance={'tablo_accent':'#ec4899','font_text':'Segoe UI Variable Text','font_display':'Segoe UI Variable Display','text_size':110,'density':'compact','corners':'square'}"
    "appearance-custom-classic" = "look=classic&mode=intake&pick=arch&theme=light&appearance={'classic_accent':'#8b5cf6','classic_light':'parchment','density':'comfortable','corners':'soft'}"
    # The biggest text: the window, Classic and the page itself.
    "appearance-large"          = "mode=intake&pick=arch&theme=light&appearance={'text_size':125,'density':'comfortable','corners':'soft'}"
    "appearance-large-classic"  = "look=classic&mode=intake&pick=arch&theme=dark&appearance={'text_size':125}"
    "appearance-large-settings" = "open=settings&section=appearance&theme=dark&appearance={'text_size':125,'corners':'square'}"
    # Classic's first run and its biggest text beside the pane and in light.
    "cl-empty"       = "mode=intake&look=classic&theme=dark&scenario=empty"
    "cl-large-light" = "look=classic&mode=intake&pick=arch&theme=light&appearance={'text_size':125}"
    "cl-large-right" = "look=classic&mode=intake&pick=arch&theme=dark&layout=classic-right&appearance={'text_size':125}"
    # A download's piece order (on for the Kdenlive lessons in the demo), both looks.
    "intake-order"   = "mode=intake&open=details&pick=kdenlive&tab=5"
    "classic-order"  = "mode=intake&look=classic&theme=dark&open=details&pick=kdenlive&tab=5"
    # qBittorrent parity of peers: the peer tables with country, flags, relevance, files and
    # contribution (Classic's pane, Tablo's panel, the drawer), HTTP sources, the session's
    # Statistics. classic-peers-qb is also meant for a run with -Width 960 -Height 640.
    "classic-peers-qb"    = "mode=intake&look=classic&theme=dark&open=details&pick=arch&tab=3"
    "classic-peers-air"   = "mode=air&look=classic&theme=light&open=details&pick=blender&tab=3"
    "classic-general-qb"  = "mode=intake&look=classic&theme=dark&pick=arch"
    "classic-sources"     = "mode=intake&look=classic&theme=dark&open=details&pick=arch&tab=7"
    "intake-peers-panel"  = "mode=intake&pick=arch&open=details&tab=3&theme=dark"
    "intake-sources"      = "mode=intake&open=details&pick=arch&tab=7&theme=dark"
    "air-sources"         = "look=classic&mode=air&open=details&pick=blender&tab=7&theme=dark"
    # The settings into a file, and what a file would change here (issue #37).
    "export-settings"     = "open=exportsettings&theme=dark"
    "import-settings"     = "look=classic&open=importsettings&theme=light"
    "session-stats"       = "mode=intake&open=sessionstats&theme=dark"
    "classic-session-stats" = "look=classic&mode=intake&open=sessionstats&theme=light"
    # qBittorrent's Behaviour and Advanced, the log file, the lock, the question before
    # quitting, the log's Peers page, in both looks.
    "settings-behaviour"         = "open=settings&section=behaviour&theme=dark"
    "settings-behaviour-classic" = "look=classic&open=settings&section=behaviour&theme=light"
    "settings-advanced"          = "open=settings&section=advanced&theme=dark"
    "settings-advanced-classic"  = "look=classic&open=settings&section=advanced&theme=light"
    "settings-logs-classic"      = "look=classic&open=settings&section=logs&theme=light"
    "lock"                = "mode=intake&open=lock&theme=dark"
    "classic-lock"        = "look=classic&mode=intake&open=lock&theme=light"
    "confirm-exit"        = "mode=intake&open=confirm&theme=dark"
    "classic-confirm-exit"= "look=classic&mode=intake&open=confirm&theme=light"
    "log-peers"           = "open=logpeers&theme=dark"
    "classic-log-peers"   = "look=classic&open=logpeers&theme=light"
    # RSS, search and the search plugins at the biggest text; also meant for a run with
    # -Width 960 -Height 640 (the feed list and the form then scroll together).
    "rss-large"            = "mode=intake&open=rss&appearance={'text_size':125}"
    "rss-rules-large"      = "mode=intake&open=rss&rss=rules&appearance={'text_size':125}"
    "rss-more-large"       = "mode=intake&open=rss&rss=more&appearance={'text_size':125}"
    "rss-test-large"       = "mode=intake&open=rss&rss=test&appearance={'text_size':125}"
    "search-large"         = "mode=intake&open=search&q=amd64&appearance={'text_size':125}"
    "search-plugins-large" = "look=classic&mode=intake&open=plugins&theme=light&appearance={'text_size':125}"
}
# Round 12, Settings («Подписи» + «Справка рядом»): every section in both looks, light and dark,
# at 125 % text (meant for -Width 960 -Height 640), and the new pieces open: a «?» card,
# «Изменено вами», a «Часто нужно» jump.
$big = "appearance={'text_size':125}"
foreach ($s in "general", "appearance", "layout", "notifications", "downloads", "speed",
    "connections", "network", "privacy", "search", "rss", "access", "advanced", "keys") {
    $views["s12-$s-dark"] = "open=settings&section=$s&theme=dark&$big"
    $views["s12-$s-light"] = "open=settings&section=$s&theme=light&$big"
    $views["s12-$s-classic"] = "look=classic&open=settings&section=$s&theme=light&$big"
    $views["s12-$s-classic-dark"] = "look=classic&open=settings&section=$s&theme=dark&$big"
}
$views["s12-help-dark"] = "open=settings&section=connections&theme=dark&settings-show=help:set-num-PeersGlobal&$big"
$views["s12-help-classic"] = "look=classic&open=settings&section=network&theme=light&settings-show=help:set-air-adapter&$big"
$views["s12-help-light"] = "open=settings&section=access&theme=light&settings-show=help:set-web-on&$big"
$views["s12-changed-dark"] = "open=settings&section=general&theme=dark&settings-show=changed&$big"
$views["s12-changed-classic"] = "look=classic&open=settings&section=general&theme=light&settings-show=changed&$big"
$views["s12-jump-dark"] = "open=settings&section=downloads&theme=dark&settings-show=jump:set-watch-on&$big"
if ($Extra) { foreach ($k in $Extra.Keys) { $views[$k] = $Extra[$k] } }
if ($ViewsFile) {
    $views = [ordered]@{}
    foreach ($line in Get-Content -LiteralPath $ViewsFile -Encoding UTF8) {
        if ($line -match "^\s*(#|$)") { continue }
        $k, $v = $line.Split("|", 2)
        $views[$k.Trim()] = "$v".Trim()
    }
}

if (-not (Test-Path $Exe)) { throw "$Exe not found: build it with cargo build -p bolttorrent-desktop" }
New-Item -ItemType Directory -Force $Out | Out-Null
$outDir = (Resolve-Path $Out).Path
$failed = @()
$running = @()
$names = @($views.Keys | Where-Object { -not $Only.Count -or $Only -contains $_ })
$next = 0
while ($next -lt $names.Count -or $running.Count) {
    while ($next -lt $names.Count -and $running.Count -lt $Jobs) {
        $name = $names[$next++]
        $view = $views[$name]
        $png = Join-Path $outDir "$name.png"
        if (Test-Path $png) { Remove-Item $png }
        $flags = @("--demo", "--offscreen", "--shot", $png, "--shot-delay-ms", "$DelayMs")
        if ($view -notmatch "(^|&)size=") { $flags += @("--size", "${Width}x${Height}") }
        if ($view -notmatch "(^|&)lang=") { $flags += @("--lang", $Lang) }
        # Views without a look show Tablo, whatever look the owner saved; views without a layout
        # show the arrangement out of the box, whatever the owner arranged.
        if ($view -notmatch "(^|&)(look|preset)=") { $flags += @("--look", "tablo") }
        if ($view -notmatch "(^|&)layout=") { $flags += @("--layout", "default") }
        foreach ($pair in $view.Split("&")) {
            if (-not $pair) { continue }
            $k, $v = $pair.Split("=", 2)
            if ($k -eq "layout") { $v = Join-Path $PSScriptRoot "layouts\$v.json" }
            $flags += @("--$k", $v)
        }
        # Start-Process joins the arguments with spaces: quote the ones that have them.
        $argLine = ($flags | ForEach-Object { if ($_ -match '\s') { '"' + $_ + '"' } else { $_ } }) -join " "
        $p = Start-Process -FilePath $Exe -ArgumentList $argLine -WindowStyle Hidden -PassThru
        $null = $p.Handle  # keeps the exit code readable after the process ends
        $running += [pscustomobject]@{ Name = $name; Process = $p; Png = $png; Since = Get-Date }
    }
    Start-Sleep -Milliseconds 60
    $running = @(foreach ($r in $running) {
        $p = $r.Process
        if ($p.HasExited) {
            if ($p.ExitCode -eq 0 -and (Test-Path $r.Png)) { Write-Host "ok   $($r.Name)" }
            else { Write-Host "FAIL $($r.Name) (exit $($p.ExitCode))"; $failed += $r.Name }
        }
        elseif (((Get-Date) - $r.Since).TotalSeconds -gt $TimeoutSec) {
            Stop-Process -Id $p.Id -Force
            Write-Host "FAIL $($r.Name) (no picture after $TimeoutSec s; stopped process $($p.Id))"
            $failed += $r.Name
        }
        else { $r }
    })
}
if ($failed.Count) { throw "shots failed: $($failed -join ', ')" }
