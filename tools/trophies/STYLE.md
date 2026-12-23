# How our trophies are drawn and how they act

The bar is Telegram's collectible gifts. A trophy is **two animations of three seconds each**, two files:

* `<key>_in.tgs`, **how it comes**: once, when it is won or picked. Out of nothing, with one event of its own that
  says what the award is for, and then it settles.
* `<key>.tgs`, **how it lives** after that: a calm loop, round and round. It breathes, turns a little, something
  glints. Nothing happens. Its frame 0 is the picture that stands on the card.

The owner's words (22 December 2026): the ones that acted all the time were too much; one animation for the
appearance and a separate one of calm, "a little animated, moving a little, but not so actively".

Everything is drawn by us. Look at gifts for timing and staging, never for shapes: no contour, frame or
character is taken from them.

## The picture

* One whole thing on a transparent ground, its longer side 84 to 94 % of the canvas at rest.
* An outline of the thing's own hue, much darker (never black), 8 px inside a 15 px dark stroke; a light rim
  just inside it; three to five colours of one material; one or two white gleams. `Mat`, `enamel`, `body`,
  `relief`, `jewel` in `kit.py` and `parts.py` give all that: use them, do not mix paints by hand.
* Readable at 48 px: one silhouette, few big shapes, text only on the thing itself.
* `glow`/`halo` is light, not a disc: it must not show an edge on dark or on white.
* No comic rays, speed lines, flat arcs hanging in the air, or grey smoke rings. Air is shown by what it
  carries: dust, leaves, drops, sparks.

## How it comes (`t.enters`)

| frames | what happens |
|---|---|
| 0 | an empty canvas (its shadow may be there) |
| 0 to 45 | it arrives in one clear move: lands turning, grows out of the ground, flies in and brakes, is put together |
| 45 to 100 | its event: what this award is for, large enough to see at 96 px. Loose things follow, one after another |
| 100 to 130 | the last swings die away |
| 130 to 180 | it is calm already. The last frame runs into the calm loop at the same pace |

* **One event, its own.** Two trophies must not share one. Say it in the docstring in one sentence; if the sentence
  would fit another trophy, find a better one.
* **It is not cut by the canvas while it comes.** Nothing slides in over the edge: things start small, from behind
  something, or from far away.
* **Weight.** Speed, then overshoot, then two or three smaller swings. A thing that lands is flattened by 5 to 9 %,
  not by 20: it is metal, not rubber.
* **Few bits.** Three to six things that fly are an accent; twenty are a mess that hides the trophy.
* **Nothing changes shape without a reason**: no box that bulges, no body that shrinks to a dot, no parts that vanish
  edge-on. Things that appear, grow from nought or come out from behind something.

## How it lives (`not t.enters`)

* **All of it turns a little, in depth.** A yaw of 10 to 16 degrees each way on one sine a loop, and everything on the
  thing goes with it: the sign slides round the body and narrows, one handle comes to the front, the faces of the
  base change their light. That is what makes a flat drawing look like a thing. `space.py` does it.
* Living things breathe (1 to 2 % of the body), blink once or twice, look somewhere; a tail or an ear moves.
* Things that hang or float bob by 3 to 7 px and swing by 2 to 5 degrees, their loose parts late.
* One to three glints in a loop, never two at once. Flames and steam go round twice, softly.
* Measured on the gifts: `move` 0.6 to 1.6, `story` 0.17 to 0.34. Ours: `move` 0.25 to 1.5 (`check.py`).
* **It closes.** Frame 180 is frame 0, in place and in speed: only `sway`, whole turns, and things that are gone.

## Both from one drawing

The drawer runs twice, once for each act (`@trophy(key, acts=True)`), and draws the same thing. What differs is the
motion, and these keep the two in step, so that the end of one is the start of the other without any work:

* `come(t, (0, a), (40, b, "out"), ..., (END, c))`: the curve on the way in; in the calm act it is just `c`.
* `t.live(sway(6))`: the calm swing; in the entrance it is asleep and wakes up between frames 64 and 172.
* `add(come(...), t.live(...))`: both together, for a thing that arrives and then sways.
* A steady motion (a wheel, a ring of stars that goes on by one place) must be the same function in both acts:
  `lambda f: 40 * (f - (END if t.enters else 0)) / END`, plus `come` for the haste at the start.
* Things that are there only for the arrival (`burst`, `dust`, the first glint) under `if t.enters`, the glints of the
  loop under `else`. In the entrance they are over by frame 175.

`art/goblets.py` is written this way from end to end: read it first.

## Depth (`space.py`)

* `Turned(yaw, pitch)`: a body turned on a lathe and all that sits on it. `metal` (a part of it), `bowl`, `lip`, `half`
  (a ring round it), `wrap` (a flat drawing bent to its side: signs, letters), `spot` (a small thing on its side),
  `meridians` (grooves), `handles` (tubes that pass behind and in front), `at`/`xyz` (where a point is).
* `solid3(g, faces, view, mat)`: a convex solid with flat faces, lit as it turns: `box`, `prism`, `crystal`, `gem`, or
  your own list of faces (`outward` winds them). `on=` draws on a face with `lay`. `slab3`: a flat shape with thickness.
* `disc`: a coin that lies at any angle. `Egg`: heads and bodies that turn, with eyes, spots and belts laid on them
  (`lay`, `belt`, `at`). `tube`: a round bar along a curve in space.
* `Glide(frames, drive, fast)` picks the keys of a turning thing by how fast its `drive` moves. All that moves must be in
  the drive (wings that open while the bird turns), and the turning points of the drive must be frames of the list:
  otherwise a path shoots past them, and a roof grows a spike for two frames.
* Seen from a little above: `PITCH` 11.5 degrees. Things further back are higher on the canvas.
* Behind and in front must be true: what goes behind the body is drawn in a group under it, and an opacity with
  `B(..., 1)` moves it from one to the other at the exact frame.
* `grid(t, yaw)` gives the frames to write such a motion at, `late(g, t0, t1)` the same for a part that is not there before
  t0. In the calm act a sine needs nine keys (`swing()`), and they are smoother than sixty straight ones.
* `g.paint(path, dark_edge, fill, light_edge)`: several paints on one path, written once. Use it for all that moves.

## The moves (`acting.py`)

`pose` is the null a whole body hangs on: offset, turn, scale, `squash` with its volume kept, and `lean`, where
the foot stays planted and the top goes: this one makes stiff things alive. `leap` gives a jump (offset and
squash), `spin` a wound-up turn, `settle` the ringing after a hit, `during` and `calm` switch things on and
off softly, `keyed` draws any curve through points. `burst` throws `coins`, `stars`, `hearts`, `drops`,
`confetti` or your own drawer; `dust` puffs where something lands; `splash` is water; `wink` lights parts one
after another; `shadow_of` is the floor shadow under something that jumps.

Worth knowing before you lose an hour:

* In `K` and `keyed` the ease belongs to the key the move **starts** from. `"in"` speeds up (a fall), `"out"`
  slows down (a throw), `"go"` starts at speed and runs down (a spin), default `"io"` does both.
* The canvas is almost full, so a real jump leaves it. Make room: squash or shrink first, jump 10 to 30 px,
  or lower the `fit`. Throwing something up pushes the thrower down, which gives room at the top.
* `burst` drawn before the body comes out from behind it and is usually prettier; after the body only for things
  that leave an opening, and then draw the near lip again over them (`lip` in cups.py).
* Things that appear, vanish or change places do it at an exact frame: `ip`/`op`, or an opacity with
  `B(..., 1)`. With a coarser step they ghost for a frame or two. Hide the change in a fast move.
* The things of a ring that alternate in colour need two places a loop to close, and that is too lively for the calm act:
  let the ring drift to and fro.
* What is drawn far away must still read as itself. A trail or a rope thinner than its outline there is a grey stick.
* A tremble faster than `math.sin(f * 0.72)` flickers. Slower than `f * 0.3` it is a sway.
* `Morph` needs the same number of vertices on every frame.
* `step` costs bytes. 2 for fast turns and squashes, 3 or 4 for most; for slow life `swing()`, or 6 to 15. It may be a
  list of frames: none are needed before the thing is there. A file is at most 64 KB (Telegram takes no more), and a
  frame at most about 300 paints (the window's player draws them on the CPU). `weigh.py key:in` says what weighs.
* The player knows: shape and null layers with parents, transforms without skew, one mask on a layer, groups, static
  or morphing paths, flat and gradient paint with fixed stops (their ends may move), trim. Nothing else: no mattes,
  no even-odd, no blend modes, no trim offset. Lean is made of two turned scales for that reason: use `pose`.

## Looking and checking

    py -3.12 -B -X utf8 check.py --out DIR key            the gates, and DIR\key_in.png, key_calm.png: 24 frames each
    py -3.12 -B -X utf8 sheet.py --film OUT.png key:in @40 @64   every frame of one move
    py -3.12 -B -X utf8 sheet.py --big OUT.png key @0 @60     large, to see the drawing

Gates of `check.py`: nothing cut off by the canvas, no holes, jumps or flashes, 64 KB, `fill` 0.82; the entrance begins
empty and runs into the calm act; the calm act closes and moves by 0.25 to 1.5. They catch the breakage; whether it is
beautiful is seen only in the pictures, so look at every one: both films first, then the arrival frame by frame, then
two or three frames large. The gates do not see a part that is lost inside the thing: look at every blink. `build.py key ...` writes the files for the window.
