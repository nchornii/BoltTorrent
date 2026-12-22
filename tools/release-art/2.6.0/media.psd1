# What to photograph for 2.6.0: tools\release-media.ps1 -Version 2.6.0
@{
    # name = the options of tools\gpui-shots.ps1; "WxH|" in front: a window of another size (1200x800 otherwise)
    Stills = @{
        "remote"   = "open=remote&theme=dark"
        "stops"    = "scenario=stops&look=classic&mode=intake&theme=light&pick=bunny"
        "import"   = "scenario=plain&open=importsettings&theme=light"
    }
    # Act, Span, Flags: tools\gpui-film.ps1; Size: the window, 1120x740 otherwise. Pointer: where the drawn pointer goes
    # ("<ms> x,y [click]"). Places are in the window's own pixels.
    Films  = @{
        "delete" = @{
            Act     = "1300 menu 330,520; 2200 move 390,609; 2700 click 390,609; 4300 click 655,407; 4800 move 700,470"
            Pointer = "0 520,430; 1300 330,520 click; 2200 390,609; 2700 390,609 click; 4300 655,407 click; 4800 700,470"
            Span    = "900-6400"
            Size    = "972x648"
            Flags   = "--scenario plain --look classic --mode intake --theme light --pick sintel --open details --tab 2"
        }
        "category" = @{
            Act     = "1200 click 561,590; 1600 move 720,640"
            Pointer = "0 640,480; 1200 561,590 click; 1600 720,640"
            Span    = "700-3900"
            Size    = "1200x800"
            Flags   = "--scenario plain --theme dark --open settings --section downloads --settings-show cat:Video"
        }
        "rename" = @{
            Act     = "1300 click 477,425; 1750 type 01; 1850 key space; 1950 type in; 2100 type st; 2250 type al; 2400 type le; 2550 type r; 3200 key enter; 3500 move 700,640"
            Pointer = "0 620,560; 1300 477,425 click; 3500 700,640"
            Span    = "800-5000"
            Size    = "1200x800"
            Flags   = "--scenario plain --mode intake --theme light --open gate"
        }
        "log" = @{
            Act     = "1000 click 931,271; 1400 move 1110,560"
            Pointer = "0 1050,420; 1000 931,271 click; 1400 1110,560"
            Span    = "600-5600"
            Size    = "1200x800"
            Flags   = "--scenario plain --mode intake --theme dark --pick arch --open details --tab 6"
        }
    }
}
