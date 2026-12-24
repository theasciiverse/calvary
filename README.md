# Calvary

In 1998 Crack dot Com, the makers of Abuse, ran out of money with their
tank epic Golgotha half built, and gave it to the public domain. This is
that game, finished, in a terminal: an action-RTS with 3D views and a
campaign of forty missions, all of it drawn in text.

**[The Calvary page](https://theasciiverse.github.io/calvary/)** has the
trailer, the story and how it works.

![The supertank on a frozen lake as a giant climbs out of the ice](docs/img/nephilim.png)

| | |
|---|---|
| ![Behind the supertank on the Gotthard Pass](docs/img/follow.png) | ![First person, a turret ahead](docs/img/first.png) |
| ![Before the pyramids at Giza](docs/img/giza.png) | ![The battlefield from above](docs/img/above.png) |

You drive a supertank yourself while your garage sends tanks, rocket tanks,
electric cars and engineers down the roads to the enemy, and you choose
which roads they take. Kills earn upgrades for your next supertank; banks
fill crates of money that planes fly home. What you destroy sometimes
leaves a crate of armor, shells, rockets or money: drive over it before it
is gone. A tower shot dark still stands, and works again for whoever's
engineer takes it.

2048. An American archaeologist is murdered, Iraq is blamed, and America
goes in. Commander John Fisher leads the incursion, and at her dig sites
his column finds what she was killed for: bones, human in shape and far
too large. The first act runs from the beachhead at Al Basrah to Nineveh,
where Fisher refuses an order and both armies turn on him; the second
takes the deserters through Palmyra, the King's Highway, Sinai and the
Suez Canal to Cairo, Giza and the ships at Alexandria, and at Giza a
third army comes up out of the ground; the third crosses Europe from
Piraeus to Vienna, racing that army, the Watchers' Order, for the relics
it is collecting; the fourth follows the Order's map north, over the
frozen Baltic and through Finland with the Finns beside him, to a lake
in Norway where the giants are waking; the fifth goes home, by Cyprus and
Jaffa, to Jerusalem and down into Calloway's dig under Golgotha.

## Play

It needs a terminal of at least 100x30 with truecolor and a font with the
Braille block. Any of these will do:

- **Download** it for Linux or Windows from the
  [releases page](https://github.com/theasciiverse/calvary/releases/latest),
  unpack it and run `calvary`. On a Mac, build it, or take
  [0.9.5](https://github.com/theasciiverse/calvary/releases/tag/v0.9.5).
- **Build it:** `cargo run --release`. On Debian and Ubuntu, first
  `sudo apt install libasound2-dev libudev-dev pkg-config`.
- **Through [Asciiverse](https://asciiverse.sh)**, a free collection of
  terminal games that Calvary is part of: `av install calvary`, then
  `av play calvary`.

## What is in it

- **Campaign:** five acts, 40 missions, each with a briefing and
  its own objective: bridge the channels, hold a dig site, take a camp
  with an engineer, bring down a ring of towers, get convoys through,
  hold out as a rearguard, cross a desert on captured money, board ships
  under a jet strike, take superguns off a mountain, bomb an island,
  hold a dig under a waking volcano, race for relics at night, bring an
  avalanche down on a convoy, storm a chateau, fight two armies and then
  three, take trucks over sea ice that breaks under shellfire, fight
  beside the Finns, hunt hidden factories in the polar night, duel the
  Order's own supertank on a fjord, hold a frozen lake while the giants
  under it wake, land at Jaffa against all three armies, hold Jerusalem
  without firing on its holy places, dig down to the keyhole under
  Golgotha and close it. As in the original, the strategy map shows only
  where your side has been. Progress is saved.
- **Battles:** from the title menu, a full battle on the Greek coast (the
  original's own level), a skirmish in the Swiss valley, and the walled
  town in Egypt to drive around in (in the campaign they are Piraeus,
  Zurich and Cairo).
- **Four views:** top-down tactical (the default), the strategy map with
  the road network (Tab), and on M a follow view behind the supertank and
  first person from its turret.

## Controls

- W/S change gear (reverse, neutral, three forward), A/D turn, Q/E turret
- Space main gun, F machine gun, Enter rockets, T turret lock
- Mouse: the turret follows the pointer, left button fires, click a
  junction to switch it, click or drag to select units, right-click to
  send them or to attack
- 1 to 8 build at the garage, V a bridger, 9 0 B helicopter, jet, bomber
  at the airbase (each map offers its own)
- P buys a money plane, N another supertank for the reserve
- J switches the route at the nearest junction; U selects nearby units, G
  rallies them, X holds, R sends them back onto the road, Z deselects
- Tab map, M follow view and first person, L follow camera after the
  turret, + and - zoom, C center the turret
- F1 help, F3 game speed, F7 picture, F8 sound, F9 next music track, F12 records a film,
  `[` `]` previous and next bundled level, Esc back
- Gamepad: left stick drives, right stick aims (click to lock), RT gun,
  LT machine gun, X rockets, d-pad and A build, Y map, Start help

## Options

- `calvary LEVEL` or `calvary path/to/map.cmap`: straight into a battle
- `--no-intro` skips the opening, `--mute` starts silent
- `--picture half|quadrant|sextant|octant|mosaic`: the picture for this run (see
  Picture below)
- `--speed normal|fast|faster`: the game speed for this run (1x, 1.5x,
  2x); F3 or the title's Speed entry changes it and remembers it
- `--edit maps/x.cmap`, `--new NAME WxH TILE`: the map editor (F5 plays
  the map from inside it, I sets its rules)
- `--film FILE`: play a recorded film

## Picture

Everything Calvary draws is pixels, and the picture setting decides how
many go into one character. F7 in a battle or in the editor steps through
them, and so does the title menu's Picture entry; the choice is remembered.

- **Half blocks** (the default): two pixels a character, each its own
  colour. Works in every terminal.
- **Quadrants**: four pixels a character (2x2), twice as sharp across, two
  colours a character. Old block characters, drawn by any terminal that
  draws half blocks.
- **Sextants**: six (2x3), from Symbols for Legacy Computing, which most
  current terminals draw themselves.
- **Octants**: eight (2x4), square pixels and the sharpest picture, from
  Unicode 16; newer terminals only.
- **Mosaic**: each cell drawn with the block, sextant or slanted wedge
  that fits it best, so slopes come out as slopes. Needs a terminal or font
  with Symbols for Legacy Computing (Unicode 13), and is the most work to
  draw.

The finer modes keep two colours a character, so where three colours meet
the encoder keeps the two that matter most (a barrel wins over the ground
behind it). If a mode shows boxes or question marks, your terminal does not
draw those characters: press F7 again.

## Maps

Campaign maps are plain-text `.cmap` files (TOML; the format is described
at the top of `src/cmap.rs`), with their win and lose rules, what the
factories may build and each army's starting money. The map editor shows
them through the game's own renderer. The `tools/gen_*.py` scripts make
the campaign's maps.

## Credits

Golgotha was made by Crack dot Com: Dave Taylor, Jonathan Clark, Carly
Taylor, who created the name and the plot, and the whole team. When the
company closed in 1998 they released its source, graphics, music
and levels to the public domain. Calvary uses its levels, balance table,
textures (for the map colours), music and sound effects, and follows its
source; Patrick Grawehr's Golgotha Forever (github.com/pgrawehr/golgotha)
kept that source alive and is the reference it was built from.

The globe is NASA's Blue Marble. The credits font is X11's misc-fixed.

Calvary by Asciiverse, MIT licensed (see LICENSE).
