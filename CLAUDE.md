# Calvary

Asciiverse action-RTS. Rust + Ratatui, Braille dots for sub-cell detail.
Built from Golgotha (1998) by Crack dot Com, released to the public domain.
Crack dot Com was co-founded by Dave Taylor (co-author of Doom and Quake) and
Jonathan Clark (author of Abuse).

**Naming note:** Renamed from Golgotha to Calvary. Both names refer to the
same place, the site of the crucifixion ("place of the skull"): Golgotha is
the Aramaic/Hebrew name, Calvary the Latin (via the Vulgate "Calvariae
Locus"). Collision-checked clean, no existing game uses this title. Bonus: it
reads as a near-homophone of "cavalry", which suits a tank-arcade/action-RTS
hybrid. The rename is also required, not just tasteful: crack.com's release
page keeps "Golgotha" as a trademark (see Sources).

The mission: finally bring this game to a fully playable state. Twenty-eight
years after Crack dot Com released it, it deserves to be finished.

## The story

Crack dot Com's first game, Abuse, sold 80,000 copies. Golgotha was the
follow-up: an arcade tank game fused with a real-time strategy game, "C&C
but with 3D graphics". Despite deals with AMD, Red Hat Software and a
European publisher, the company ran out of money and closed in September
1998. On Oct. 22 1998 they released the source code and game data to the
public domain rather than let the work disappear.

## The original story (recovered 2026-10-04)

From crack.com's own "Golgotha Script" pages (1997-98, via the Internet
Archive; copies and URLs in `references/Golgotha/crack-com-story/`):

- 2048: global nuclear disarmament and the murder of a beloved American
  archaeologist lead to an American military incursion into Iraq, a
  European military power play, and World War III.
- Commander John Fisher II, leading the American force sent into Iraq,
  questions his mission, abandons his country and takes his troops on an
  "epic quest for truth", discovering "an awesome supernatural conflict
  behind a veil of political discord".
- With him: Lieutenant Elaine Kruese and Sergeant Reid Charles, "among
  the first to learn what has really happened at Golgotha".
- The epic was to run through "over 40 cities all over the world".
- Act 1, Scene 1 ("The Golgotha Transmission"): a press conference; a
  reporter asks Lieutenant Kruese what really happened at the Golgotha
  site "back in '48". The site title page quotes Shakespeare's Richard II
  ("...this land be call'd / The field of Golgotha and dead men's skulls").

The music titles fit this exactly: Al Basrah and Nakhayb (the Iraq
incursion), the European capitals (the power play), Jerusalem (Golgotha)
and "Norway Nephelim Battle" (the Nephilim of Genesis 6: the supernatural
conflict). Licence: the public-domain statement names "source, graphics,
music, and level files"; the web pages are not named, so use them as the
basis for Calvary's own writing rather than copying their text verbatim.

## Sources (checked 2026-10-04)

All under `../../references/Golgotha/` (note: `references/`,
not the `reference/` the top-level Asciiverse CLAUDE.md mentions):

- `golgotha-src.tar.gz`, `golgotha-textures.tar.gz`, `golgotha-music.tar.gz`,
  `golgotha-sfx.tar.gz`: the original 1998 release (2015 mirror copies).
  The source tarball has 524 `.gmod` models but only two levels (`demo`,
  `test`).
- `golgotha-forever/`: git clone of **github.com/pgrawehr/golgotha**, the
  "Golgotha Forever" revival (Patrick Grawehr, history from 2003-12-23, last
  master commit 2022-03-19). **This is the reference to work from.** It has
  19 levels, its own `textures/`, `sfx/`, `objects/`, and `Documentation/`
  (Manual.doc, GMOD format, screenshots). Branches: `X64Build` (64-bit port,
  started, unfinished), `RemoveDx5`, `AircraftModel`, `VS2019`.
  Remote `poikilos` = **github.com/Poikilos/golgotha**: 20 extra commits of
  modern g++ fixes on `poikilos/master`. Its README says it must be built
  32-bit (the Lisp engine), and its open issue #18 is a crash on Fedora 35.
  Nobody has shown either fork running on a modern 64-bit Linux; neither has
  been built here.
- Manual.doc reads fine with `catdoc`.

**License**, from the Wayback copy of crack.com/golgotha/free.html: "You can
do anything you like with the source, graphics, music, and level files,
including: sell it, include parts or all of it in your project, post it, copy
it, and change it to your heart's content. The only restrictions lay in the
code which we did not write ... (i.e. the MP3 decoder code). ... This code
and data is "public domain" ... The trademarks "Crack dot Com" and "Golgotha"
remain the property of crack.com." Consequences: never ship the bundled
mpg123 decoder (non-profit only); never call the game Golgotha.

## What the original actually is (read from the source)

- **Lane-pushing plus a hero, not C&C micro.** Factories build units, which
  drive along the level's path networks toward the enemy (`path_object`,
  ground paths white, air paths pink on the radar). The player picks which
  path new units take by clicking path nodes in the strategy view (there
  a unit keeps the path it was given; here a switched junction turns units
  already on the road too); units can
  be unlinked and sent elsewhere, but mostly they flow. The player's own
  weapon is the **supertank**, driven directly. Kills upgrade it (three
  levels, `upgrade_kill_ratio`). Ammo and health refill at your HQ.
- **Three views** (`camera.hh`, Manual 3.3): action mode (first person in the
  supertank, the default for driving), follow mode (third person, `M`) and
  strategy mode (top-down with radar and build buttons, `TAB`, "you will use
  this mode very often"). So top-down is an original view, but the
  original's driving happened mostly in first person. A top-down v1 changes
  the feel of driving; that is a deliberate choice, see Plan.
- **The map is a tile grid** (`map_cell`): one ground tile per cell, heights
  on the `(w+1)*(h+1)` vertices (byte times 0.05 cells). Tile flags mark
  water (`WAVE`) and `BLOCKING` ground.
- **The whole balance sheet is one readable Lisp table**,
  `scheme/balance.scm`: speed, turn speed, accel, cost, health, fire delay,
  detection range and weapon for every unit; damage, radius, speed and range
  per weapon; a tech tree (`dependancies`). Sim rate is `G1_HZ = 10`.
- **Units:** supertank (`stank`), peon tank, rocket tank, electric car,
  trike, bomb truck, tank buster, engineer, bridger, helicopter, jet,
  bomber, money plane. Structures: turrets, popup turrets, missile/electric
  towers, supergun, banks (money), takeover pads, factories.
- **AI** is small: `objs/ai_joe.cc` (554 lines, with ASCII formation
  tables) and `ai_jim.cc` (333).
- **The radar was already an icon map**: team-coloured unit icons, white and
  pink path lines, `$` for banks (`Documentation/shot_strategy1.jpg`). Close
  to a terminal UI as it stands.
- **The music sketches the campaign.** 15 tracks: a splash theme and 14
  named for places: Zurich, Munich, Vienna, Turin, Rome, Naples, Greece,
  Cairo, Al Basrah, Nakhayb (Iraq), Jerusalem, Helsinki (filed as
  "Helsinki_Sweden"), Finland, Norway. That reads as a route through Europe and the Middle East ending in
  Jerusalem, the city of Golgotha itself. Use it as the campaign spine.

### Corrections to the earlier draft of this file

- "Two playable demo levels (Switzerland and Cairo)": not in the 1998
  tarballs. The fork has `snow` (150x150, a river valley with a lake;
  plausibly the Swiss level) and `egypt2` (75x105, a walled town with
  roads and terraces; plausibly Cairo). Neither is confirmed by name.
- "Complete voice actor script": not in either source tree (only 10
  narrative clips and one computer voice clip in the sfx), but crack.com
  published the opening and a story teaser in 1997; both pages are
  recovered from the Internet Archive into
  `references/Golgotha/crack-com-story/` (see "The original story").
- "15 pieces of music, 100+ sfx, 2000+ textures": confirmed (15 mp3
  including the splash theme; 120 sfx entries; 2079 texture entries).
- "Mostly complete engine": about 245,000 lines of C++ (i4 core 86k, game
  31k, objects 23k, renderers 22k), 32-bit only, DirectX-era. Irrelevant for
  Calvary, which replaces it.

### Level files

All 19 fork levels probed. Bundled (verbatim copies in `data/levels/`):

| level | size | heights | tiles used |
|---|---|---|---|
| test | 100x150 | 0..255 | 45 (Greek-textured coast: river, lake, harbour wall) |
| snow | 150x150 | 51..254 | 35 (snowy valley, lake, roads) |
| egypt2 | 75x105 | 0..255 | 41 (walled town, roads, terraces, a pool) |

The rest: `some` and `tmp_level` are variants of `test`; `matter` (150x150)
and `512mb` (1500x1500) have heightmaps but one or two tile types (terrain
experiments); `demo`, `ch03`, `axhausen01`, `te01`-`te03`, `castles`,
`new`, `empty` and `large` read as flat (all heights 5); `egypt` and
`movie` use an older cell/vertex format the reader does not handle.

Objects and paths: each object section (`0x8000 + i`) is a u16 type id
(an index into the object type names) followed by the base save block,
`start_version` u16 version + u16 size (the size includes that 4-byte
header). The block ends with x, y, h, theta, pitch, roll (f32), flags
(u32), health (i16), player (u8), so position and owner are read from its
tail and the serialized Lisp variables in front never need decoding.
`path_object` adds a second versioned block: two u32 ticks, two u8 link
counts (team A's end, then the total), then per link a u16 path ref, a u16
object ref and (version 3) a u32 description. Object refs are u16 indexes
into the level's object list. On `test`: 854 objects, 251 path nodes;
player 1 is the human (team A), player 2 the computer (team E), player 0
neutral (capturable banks and towers), 3 and 4 scenery. Team A's links
from the player garage reach the enemy garage in 48 nodes.
`snow` is a skirmish sketch: both bases with garages (and a European
airbase and launchers), a few placed tanks, and only 6 path nodes, round
the garages (an earlier note here said it had no garages; it has);
`egypt2` has no garage and no paths, but four HQ pads, an enemy
supertank, two launchers and two takeover pads among its scenery.

Format, as implemented in `src/level.rs`: signature
`check_sum32("GOLG_SECTION_ID=3")` (the original passes length 17, so the
"2" is never summed), then a directory of (u32 id, u32 absolute offset),
little endian. Named sections use `check_sum32(name)`; numbered ones follow
the enum in `saver_id.h`. Cell and vertex arrays are `i4_rle_class` runs (a
control byte: high bit set means that many raw values, otherwise a run
count and one value). Tile ids index the `TEXTURE_NAMES_V2` table (id 0 is
"none"). Levels without that table (egypt2) only have `TILE_MATCHUP`:
`check_sum32` of each tile's level-facing name, which is the `save_name`
alias from the level `.scm` texture lists when there is one. The bake tool
emits every alias with its texture colour and `(wave T)`/`(block T)` flags,
so all 134 egypt2 tiles resolve. Objects start with serialized Lisp variables
(`li_save_object`) before their position, so they need the level's
`li_type_info` section decoded first; not done yet.

### Calvary's own maps (`.cmap`)

New maps (the campaign's 37 new missions) use a plain-text TOML format,
`src/cmap.rs` (format description at the top of that file): name, size,
optional music track, a legend of one printable character per tile type
(`char flags name`, with the original's level-facing tile names and its
water/blocking flags), the tile grid as rows of those characters, vertex
heights as rows of two-digit hex, and one object per line
(`kind player x y theta health [A:links] [E:links]`, path links naming
other lines by index). It loads into the same `Level` the original reader
produces, so the game runs on it unchanged. `calvary --export LEVEL
OUT.cmap` writes a bundled level in it, `calvary path/to/map.cmap` plays
one, and a test round-trips all three bundled levels with no difference
in heights, tiles, objects or links. `maps/piraeus.cmap` is the `test`
level exported (campaign mission 15).

Win and lose rules (`src/rules.rs`) follow the original's per-level hooks:
each level's `.scm` could define `loose_function` and `winning_function`
(defaults in `scheme/map_init.scm`, both nil), called every 16 ticks, losing
first; Grawehr's fork gave `test` real ones in 2007 (lose without your
`mainbasepad`, win when `player_has_no_units 2`). A `.cmap` carries them as
data: `win = ["no_units 2"]`, `lose = ["no mainbasepad 1"]` (conditions:
`no_units P`, `no KIND P`). Any lose condition loses; all win conditions
together win; the last supertank lost always loses. Left out, a map plays
as before (lose your HQ, destroy theirs), and a condition already true
when the battle starts is dropped, so sandbox maps without HQs never end.
A third condition, `hold P X Y R SECS` (`win = ["hold 1 56 52 4 90"]`),
follows the original's trigger objects (`trigger_vars` in
`scheme/classes.scm`: a range round a point, which team and which units
set it off) and the `tick` each win/lose function was given: the clock
runs while P has ground units or a supertank within R and the other side
has none, pauses while both or neither are there, and goes back to zero
while only the other side is; once run out it stays. Sites show as a ring
of posts that fills clockwise (a dotted ring on the map) and as `HOLD
34/90s` in the HUD, with radio lines when the site changes hands.
`own KIND P` wins (or loses) when P has a KIND standing, e.g. `own
takeover_pad 1`. Takeover pads (`takeover_pad`, after
`objs/takeover_pad.cpp`) cannot be shot; an engineer takes one, and it
puts up a turret for its new side, and nobody can take it while that
turret stands. Whatever is tied to the pad (the original's
`takeover_objects`; `T:i,j` on the pad's line, naming object lines; K in
the editor) goes over to the new side with it, before its turret goes
up (done 2026-11-28). Cairo's neutral pad in the south carries the two
European guns on that approach; it is off the roads, so it is the
player's to send an engineer to.
`reach P KIND X Y R N` holds when N of P's KIND stand within R of a point,
and `lost P KIND N` once N of them have been destroyed: a convoy is
`win = ["reach 1 car 100.5 46.5 5 4"]`, `lose = ["lost 1 car 3"]`. Supply
trucks are the original table's `car` row (100 health, no weapon), drawn
as a cab with a canvas load; they stop where their route ends, and like
any unit they can be selected, held (X) and sent on (R). (The original's
own `objs/convoy.cpp` only groups units to move together; there is no
escort objective in it.)
The Watchers' Order (`Team::Watchers`, black hulls with a bone-white
band) is player 6, with `W:` links, a fourth army at war with every
other; `money` takes a fourth amount for it. `time SECS` wins (or loses)
once the battle has lasted that long, the HUD counting down `HOLD OUT
m:ss`, after the tick the original's win and lose functions were given;
`own KIND P N` needs N of them (default one).
An allied army (`Team::Allies`, player 7, Act IV's Finns: white hulls,
a blue band) is at war with every army but ours, runs its own copy of
`ai_joe` and drives our roads (`A:` links), so it needs no link letter
of its own; `money` takes a fifth amount for it. Its HQ can be a lose
condition (`no mainbasepad 7`).
Every battle has fog of war, as the original kept it on every level
(each `map_cell` starts `FOGGED`, and in the game the flag is only ever
cleared, `golg__map_cell.cpp`), and like the original's it is the
radar's alone: no renderer of its reads the flag, only the radar
(`golg__map_view.cpp`), so here only the strategy map is fogged and the
top-down and follow views show everything. Every cell unseen until something of ours
or our allies' has been near it, the supertank clearing 7 cells round
itself (`g1_unfog_radius` in `objs/stank.cpp`), units and towers their
detection range (`find_target`), our buildings 4 cells past their walls;
seen ground stays seen. On the strategy map fogged ground is drawn near
black, as on the original's radar, and nothing but our own and our
allies' shows on it, roads and junctions included (`World::on_radar`).
It is the original's shroud, not a fog that closes again behind you,
and no unit, tower or computer side looks at it, so the probe plays the
same with it (until 2026-10-29 it was a per-map `fog = true` that hid
the ground in every view, on Lapland and Svalbard only). The editor
shows the whole map (`World::lift_fog`); F5 from it plays fogged.
Sea ice (any `*icepatch*` tile, ground until broken) takes 600 damage a
cell from every hit within the blast (`ICE_STRENGTH`): a supergun shell
opens a hole, a few rockets or bombs crack through, tank guns hardly mark
it; cracked ice darkens and broken ice is open water, blocking, drowning
whatever stood on it (Calvary's own: the original's tiles never change).
A unit whose road runs into open water goes back to the last junction
before it and on by a branch whose way is open (`World::detour`), or
waits if none is; the player can still switch junctions with J.
The Nephilim (`nephilim`, Calvary's own, player 6 on our maps) lie under
the ground, untargetable, until anything that drives comes within 7
cells or they are hurt; each that rises wakes those within 9. Awake they
walk at 0.4 cells a second over anything, after the nearest thing of
another army, and stamp: 220 to everything on the ground within 1.5
cells every 1.6 s, cracking ice under the foot; 1500 health; they hit
nothing in the air. Reindeer (`reindeer`, scenery) graze near where they
were put and bolt from anything driving or exploding within 5 cells.
The original's `aircraftcarrier` and `battleship` models, which none of
its levels used, are measured from their `.gmod` (3.7 by 1.4 and 2.3 by
1.15 cells at the 0.1 model scale; these two stand Y-up): the carrier is
an airbase at sea, the battleship a gun on the gunport row (b120mm, 500
health).
Holy sites (`world::holy`: the original's `jerustemple1` and
`templebigfull3x4`, drawn as a domed house of prayer and the Temple Mount
with its golden dome, and the cathedral) cannot be destroyed, but every
shot landing on one counts against whoever fired it; `harm P N` holds
once player P has hit them N times (the HUD shows `HOLY n/N`). Our units
and our allies' hold fire when their shot would land on one, so the rule
mostly tests the player's own aim (the original had no such zones).
Roads run over open ground: a test checks every mission's but Piraeus,
whose original road crosses its river on eight bridge spots, 47.5 to 54.5,
101.5. The computer does not turn onto a road that comes to an unbridged
gap while another branch is open (`leads_to_gap`).
Rubble (`rubble`, Calvary's own) blocks a road and anything that drives,
the supertank included, 1.8 cells round, until an engineer of any side
comes up and clears it; units on a road wait at it. The keyhole
(`keyhole`, Calvary's own, player 6 on our map, 5000 health, a structure
units do not take on by themselves) raises an awake Nephilim beside it
every 40 s, up to six, while it stands.
A second hostile army (`Team::Rival`, steel blue) is player 5 in a
`.cmap` (the original levels use players 3 and 4 for scenery, so those
stay scenery); it follows its own path links, `R:` beside `A:` and `E:`
(the original stores links per team as well), and every army is at war
with every other, so the two computer sides fight each other too. Each
computer side runs its own copy of the ported `ai_joe`; one with no
factory or HQ on the map does nothing. `money = [10000, 5000, 5000]`
sets the starting money of players 1, 2 and 5 (default 10000 each, the
original's `start.scm`).
A `.cmap`'s music must be one of the bundled tracks, or the map does not
load (a misspelt track used to play nothing).
`build = ["peon_tank", "bridger"]` limits what the factories offer on that
map (the original kept a `can_build` list on each garage), for both sides;
the HUD lists only what is on offer, or "no factory: supertank only". A
path line ending in `bridge` is a bridge spot.

The map editor (`src/editor.rs`): `calvary --edit maps/x.cmap`, or
`calvary --new NAME WxH TILE [PATH]` for a blank map (saved to
`maps/NAME.cmap` by default). It shows the map through the game's own
renderer. Tools 1-9: raise, lower, smooth, flatten (to the height under
the cursor at the start of a stroke), paint tiles, place objects
(structures, supertank start, money planes, scenery), draw paths (each
click adds or joins a node; team A links run forward along the chain,
team E back; Enter ends a chain), erase objects (path links renumbered).
Arrows/WASD or the mouse move the cursor, Space or left click applies
(hold the button to keep painting), `[` `]` brush, `,` `.` tile or object,
T tile set (used, grass, greece, sea, snow, watr, egypt, france, rome,
crom, lava, marsh, castle, temple, rock, alien), F tile flags (ground,
water, blocking), P owner (the place tool also has takeover pads,
turrets, tents and reed huts, superguns, volcanoes, cornices, relics,
the cathedral and the original's `francecastle`, the original's carrier
and battleship, Nephilim and reindeer, the Jerusalem temples and wall
pieces, rubble and the keyhole; owners include the allies), B makes the path node under the cursor a
bridge spot (shown as a blinking dashed deck, ╳ on the map), L whose
roads the path tool draws (ours, which the enemy also drives back along;
the rival's, `R:`; the enemy's own, forward; drawn white, blue and red),
I the map's rules in a prompt (win, lose, build, money, music, night; Tab steps
through them, Enter sets one, a mistake is shown and nothing changes),
F5 test-play the map as it stands (F6: the supertank at the cursor; Esc
or even Ctrl+C comes back to the editor, unsaved work kept), U undo, Tab map view, +/- zoom, F2 save, Esc
quit (twice when unsaved). R turns the object under the cursor an
eighth of a turn clockwise (Shift+R back), or on open ground sets the
heading the place tool puts things down at, shown in the status line as
a compass point; K on a takeover pad, then K on each object, ties them
to it (K on the pad again ends) (walls, the castle, warships, temples, bones, reindeer
and a cornice's avalanche all follow it). Tool 9, shore (2026-11-28):
land cells under the brush that touch water take a coast's edge tile
(the original's own shore sets: sand, rock, marsh, snowy river, lava
rock; `,` `.` pick one), a side where water lies along one or two
sides, the wetter corner tile for a point of land, the drier for water
only cornerwise; which corner is wetter is decided by colour, as the
original's names say it differently from set to set. Flags stay the
land's. Each cell is still one colour here, so it makes a one-cell band
of shallows, softer than a hard edge; it suits sand and rock land best
(on grass the sand set's pale corners stand out).

## Rendering

- **Tactical view (built):** top-down, centred on the supertank. One map
  cell is 2 columns x 1 row, so 4x4 Braille dots per cell. Background is the
  tile's colour (average of its original texture, baked by
  `tools/tile_colors.py`) with hill shading from the heightmap. Dots carry
  contour lines (every 0.5 cells of height, so elevation reads like a topo
  map), water shimmer, the tank, shots and explosion particles.
- **Supertank sprite (built):** drawn over the tactical view in half-block
  pixels (`▀`, separate foreground and background colours, so two freely
  coloured pixels per cell; at the closest zoom 6x6 pixels per map cell).
  Braille was tried first and dropped for units: one foreground colour per
  cell swallowed the tracks. Parts: tracks with tread bands that roll with
  the odometer, amber hull with a lighter front plate, turret with rim and
  hatch, barrel, muzzle tip and flash. Each pixel takes the most common part
  over a 3x3 sample; the barrel wins if it touches a pixel at all. Use the
  same approach for every unit type.
- **Strategy view (built):** the whole map in half-block pixels, the
  original's TAB view. Next: paths, bases and unit icons on it, like the
  original radar.
- **Follow mode (built, 2026-10-04):** the original's third-person view
  (its manual, 3.3), on M (pad: Back). `src/chase.rs` renders the
  heightmap Comanche-style: one ray per screen column marched front to back
  over the terrain, each slice drawn only above what is already there, in
  half-block pixels with the tile colours, hill shading, water glints and
  distance fog into a sky gradient; heights stretched 1.25x to read at
  terminal resolution. What has no model yet (see Models below): structures, units, scenery (palms as trunk and
  crown), planes, shots, bolts and blasts are depth-tested billboards, so hills hide them;
  health bars over the damaged; a crosshair where the turret points. The
  camera sits behind the tank on a heading that eases after the hull,
  anchored to the tank's ground so the tank stays three quarters down the
  screen (raised only to clear the terrain under the camera), so a hill
  ahead blocks the view as it would. Billboards standing between the
  camera and the tank are not drawn, so the tank is never hidden. Tab still
  opens the map and returns to the view you came from. The mouse aims
  here too: `chase::pick` marches the pointer's column ray like the
  renderer and finds the ground under the pointer (or, pointing at the
  sky, aims along that column at full range); left button main gun, right
  button machine gun (no selecting by click in this view). The camera
  follows the hull, so a turret locked far to the side can have its
  target off screen; L (2026-11-28) swings it after the turret instead,
  saved as `camera = turret` in `settings.txt`, and then the mouse steers
  the turret like a stick, as in first person (pointing at the ground
  would chase itself round as the camera turns). Films and the credits'
  autopilot keep the hull camera (`Game::turret_camera` is set only by
  the battle loop). Frame time, `cargo test --release chase_frame_time --
  --ignored --nocapture`: see Picture modes.
- **First person (built, 2026-10-29):** the original's action mode, the
  third entry in M's cycle (top-down, follow, first person). The same
  renderer with the eye on the turret, 0.15 cells ahead of the tank's
  centre and 0.85 over its ground, looking along the gun (the original
  fixes its camera to the turret model, `calc_action_cam` in
  `objs/stank.cpp`; no pitch here), horizon 40% down the view; of the
  supertank only the barrel shows, running out from under the eye. The
  mouse cannot point at a spot here, because the view turns with the
  turret: the pointer steers the turret like a stick (still within 0.03
  rad of the middle, faster further out) and the shell lands on the
  ground under it; buttons as in follow mode.

- **Models in the follow and first person views (built, 2026-12-23,
  `src/models.rs`):** nearly everything in flat polygons, one colour each,
  after Another Rift's look, from the original's own `.gmod` models: units,
  aircraft, towers, bases, banks, houses, ruins, ships, Jerusalem. A prop
  with no `Kit` would be a billboard; a test checks that no map has one. `tools/models.py` bakes
  them into `data/models.txt`: a polygon keeps its texture's mean colour or
  takes the army's (body, or the lighter mark) at the texture's brightness,
  by the texture names in `ARMY`; buildings get some light and colour back
  (`fresh`); the `pink` colour key is a hole. Our own shapes are in `ours`:
  palms (the original's are see-through pictures on crossed squares),
  pines, the brick wall, the bridge deck, the turret's guns
  (`aagun_barrels` is empty), the cathedral, and in `more` the relic's
  shrine, the cornice, rubble, the dig's shaft and Turin's cathedral.
  Reindeer are jointed (`models::reindeer`): they graze, and gallop when
  they bolt. To add one: its name in
  `SCENERY` or `ARMY`, and a `Kit` in `kit` (what turns with the gun,
  scale, whether to centre it on its map position as its sprite is; many
  of the original's buildings have their origin in a corner). Fighting
  things are as big as their sprites, scenery mostly keeps 0.1. Vehicles
  tilt with the ground, the supertank's gun with it (our own thick barrel
  over the model's). Shadows are each model's outline cast away from the
  light, on bare land only. Ground and objects now share one projection
  (the ground's rays were even in angle, so things slid against it).
  Pictures: `CHASE_OUT=folder cargo test --release chase_pictures --
  --ignored` (both views in every mode), `model_sheet` (every model),
  `giant_sheet`.
- **The Nephilim in those views (built, 2026-12-23):** seven parts of our
  own (`nephilim` in `tools/models.py`), each hung from its joint and put
  together by `models::giant` from `Entity::pose` (climbing out of the
  ground over 1.5 s, striding, stamping), the distance walked (the gait
  matches it, so the feet hardly slide) and the time to the next stamp (the
  foot comes down as it hits; a first stamp on arriving has no wind-up, as
  the rules give none). Whichever foot is lower stands on the ground.
  The pose is for the views only: no rule reads it. Films record it.
  Killed, one goes down on its knees and then on its face (2 s,
  `World::step_fallen`, which also runs once the battle is decided) and
  stays there, in the top-down view too, until the ice under it breaks.
  The dead in the digs (`giant_bones`) have the same skull at 4.3 times
  the size, face up and half buried, as their top-down sprites always had
  them: greater than any that still walk.
- **The keyhole (2026-12-23):** a pit in the shape of a keyhole
  (`sprites::in_keyhole`, the same from above), which `chase::pit` traces
  pixel by pixel to its wall or bottom, lit violet from below, with a
  shaft of light over it so it shows at night. Giants climb out over its
  edge (`Pose::from`); destroyed, it is a heap of stones. The dig's shaft
  (`digsite`) is the same code, square and dark. The keyhole stops the tank
  as any tower does; the shaft is scenery, and the tank can drive over it.
- **Wreckage (2026-12-23, `src/debris.rs`):** after the original's
  `chunk_explosion`, `carcass` and `structure_death`. A destroyed unit
  flies into pieces (the original's `chunk_*` models where it has them,
  else its own model burnt) that bounce, lie smoking and sink after 7 to
  14 s; a destroyed building leaves the original's `garage_charred` ruin
  for good, scaled to it. For the views only: no rule reads it, it has its
  own random numbers so battles play the same, and films show it because
  playback runs it too. An engineer spent on a capture leaves nothing.
  `damager` and `particle_emitter` (Cairo), helpers of the original's
  engine, are no longer put on the field.
- **Picture modes (built, 2026-11-27, `src/picture.rs`):** every pixel
  view goes through one setting: half blocks (1x2, each pixel its own
  colour, the default), quadrants (2x2), sextants (2x3), octants (2x4,
  square) or Mosaic (4x6 samples matched to blocks, sextants and slanted
  wedges, `src/mosaic.rs`, from Another Rift with weights added,
  2026-12-23), all but the first two colours a cell. F7 in battle and editor,
  the title's Picture entry, `--picture NAME` for one run; saved as
  `picture = NAME` in `settings.txt` beside `campaign.txt`. The encoder
  tries every pair of the cell's colours, keeps the pair with the least
  weighted error, and paints each side in its mean (follow view, globe,
  photos) or in the pair itself (sprites, which keep their palette).
  Sprites paint natively at the mode's grid (`PixelLayer`, thin parts
  weigh 6, sprite pixels 2, ground 1); the follow view renders square
  pixels at 2x4 a cell (4x8 for Mosaic) and area-averages them to the mode's
  grid (`blit_square`); the strategy map, globe and pictures sample a
  colour function at each sub-pixel (`blit_fn`). The tactical terrain
  stays Braille contours over tile colours. Glyph tables are ratatui's
  `symbols::pixel`, checked against Python's Unicode 16 names. Follow
  view frame time (`chase_frame_time`), with the ground and Mosaic's cells
  over up to 8 cores, measured on a busy machine: half 2.7 ms at 160x45
  and 7.7 at 300x100, octant 3.7 and 12, Mosaic 13 and 25. After the idea in
  `games/aftershock/src/av_half.c` (its luminance split; ours picks
  colour pairs). Ghostty 1.4.0 (David's) draws every glyph the
  octant table uses as its own sprites (checked in its source at the
  v1.4.0 tag, `src/font/sprite/draw/`: octants U+1CD00 to U+1CDE5, the
  U+1CEA0 to U+1CEAB and U+1FB82 to U+1FBE7 extras, block elements), so
  octants need no font support there.

## Plan

1. **Skeleton (done, 2026-10-04).** Level reader (3 levels), terrain, supertank driving
   and firing, two views, session logging. See "The skeleton" below.
2. **Objects out of levels (done, 2026-10-04).** No Lisp decoding needed:
   see "Objects and paths" under Level files.
3. **Ground war on paths (mostly done, 2026-10-04).** Garage builds (keys
   1-8), units drive the team's path links, fight, die; towers, the enemy
   supertank, banks and money, engineers capture, trikes and bomb trucks
   ram, `balance.scm` embedded verbatim and parsed at startup, HQ rearm,
   supertank lives and respawn, win/lose on HQ destruction. Supertank
   upgrades as in the original: kills score the victim's cost
   (`add_points`), only for victims flagged `DANGEROUS`
   (`notify_damage` in `objs/stank.cpp`), so a base is worth nothing
   (ours paid for any building until 2026-12-23), the kill ratio is points per supertank lost, 1000 and
   20000 unlock levels 1 and 2 (`upgrade_kill_ratio`), and each new
   supertank is built at the earned level (`upgrade_levels` in
   `scheme/start.scm`: b120mm/heavy rocket/kevlar, acid/vortex/reactive,
   napalm/nuke/titanium; ammo, reloads and armour hit points from
   `def_stank_weapons`). Single-target weapons with a tick count (acid,
   napalm, electric beams) burn once per original tick.
   Targeting (fixed 2026-10-29, after `g1_map_piece_class::find_target`
   in `objs/map_piece.cpp`): units and towers take on by themselves only
   what the original flags `DANGEROUS` (units, either supertank, towers,
   superguns, launchers, aircraft, money planes); garages, airbases, HQs,
   banks and laid bridges never are (`bases.cpp`, `bank.cpp`,
   `bridger.cpp`). Only the `SPECIALTARGETS` kinds go for anything (car,
   engineer, money plane, repairer, bomb truck). Buildings fall to the
   supertank, bomb trucks, attack orders, and blasts aimed at what stands
   beside them. (Before the fix one tank buster, whose 18 cells outrange
   every tower, could siege a base alone.) A unit attacking
   something harmless turns on whoever shoots it
   (`g1_map_piece_class::damage`), unless it is a `SPECIALTARGETS` kind;
   shots carry their shooter for this (done 2026-11-28). Ours: once that
   shooter is gone the unit goes back to the order it had, where the
   original left it with no target.
   Superguns (`objs/supergun.cpp`) lob their mortar on an arc, 30 to 45
   degrees under gravity 0.05 a tick squared (`resource/constants.res`),
   so it can be dodged; the table's speed 0 would make it instant. The
   spot it will land on blinks with its blast radius.
   The bridger (done 2026-10-29), after `objs/bridger.cpp`: a path node can
   be a bridge spot (the original's `bridgeable_spot`, `bridge` in a
   `.cmap`); a bridger that reaches one with no bridge parks over it and
   becomes the bridge (the `bridger_road` deck, one cell long at the
   original's 0.1 model scale), which anything can drive over and anyone
   can shoot away, opening the gap again. Route units wait short of an
   unbridged gap; units under orders stop at blocking ground (routes are
   trusted as drawn); the supertank crosses blocking ground only on a
   deck. Built at the garage with V (keys 1-8 as before); the original
   used A, which drives here.
   Money as in the original: banks fill a crate every 500 ticks (up to
   10), and the money planes placed at each bank in the level fly the
   crates to the HQ, where they pay out; planes can be shot down, and
   with no HQ nothing arrives. Each trip goes to one of the side's banks at
   random (`objs/moneyplane.cpp`), so banks taken by engineers pay too.
   Engineers take what is neutral or hostile, never an ally's, and never
   the keyhole. Repairers (`repairer`, two on `snow`) stand still and mend
   their side's ground units within 3 cells, 5 health every 5 ticks, 50 to
   a supertank (`objs/repairer.cpp`, which mends buildings too).
   Units join the road at the nearest node they can drive straight to,
   never at an aircraft's route (`join_road`).
4. **Strategy layer (started).** Build bar in the HUD, J switches the
   route at the junction nearest the supertank, the strategy map draws the
   path network (chosen branches bright) and icons for every structure and
   unit. A mouse click on a junction (◇ on the strategy map, or the spot
   in the tactical view) switches it, as clicking path nodes did in the
   original. Unit commands (done): click a unit or drag a box to select,
   right-click ground to send the selection there (a group spreads into a
   grid) or an enemy to attack it; keys U (units within 12 cells of the
   supertank), `,` `.` (cycle one by one), G (rally on the supertank), X
   (hold), R (back onto the route), Z (clear); pad X selects nearby units
   and rallies them. Orders: Route, Hold, Move, Attack; under orders units
   still fire at anything in weapon range, as in the original, but do not
   leave their order to chase. Selected units show corner arcs (a pip when
   zoomed out) and their move destination; inverted icons on the map.
5. **AI (ported, 2026-10-04).** The computer follows the original
   `ai_joe`: it picks one of the 13 `formation_joe` layouts at random
   ("stock", "hole puncher", "heli hell", "rockets R us", ...), builds its
   units one by one (15 ticks apart, retrying after 20 when money is short,
   skipping a unit whose factory is gone), holds them at the garage until
   the formation is complete, releases them together as a convoy, then
   waits 100 to 600 ticks (that wait sits in a state the original never
   reaches: it waits 10); it rebuilds its supertank at the HQ when it can
   pay the 10000. Junction branches are chosen by rotation. Balance probe:
   `cargo test --release battle_report -- --ignored --nocapture` plays 12
   minutes of a scripted player (a unit every 6 s, no supertank) against
   it; with the ported AI that ends in a stalemate in the middle of the
   map, which the human's supertank is there to break.
6. **Air (done, 2026-10-04).** The airbase builds helicopter (9), jet (0)
   and bomber (B); they fly the airbase's own route (on `test`, 43 nodes
   from airbase to enemy airbase: the original's pink paths) straight over
   terrain and fight like ground units. Sprites with ground shadows and a
   spinning rotor. Money planes see Plan 3. Bombers fly runs as in
   `objs/bomber.cpp`: they bomb a target only while it is ahead, never
   stop, drop for 20 ticks more once over it, then let it go; bombs fall
   from under the plane. Aircraft at the end of their route go round
   again. Which weapons may hit aircraft follows the original's flags
   (done 2026-10-29; `g1_map_piece_class::can_attack`, the target's
   `GROUND`/`AERIAL` against the attacker's `HIT_GROUND`/`HIT_AERIAL`,
   as each `objs/*.cpp` sets them): both for supertanks, peon and rocket
   tanks, tank busters, helicopters, turrets and towers; the air only for
   jets; the ground only for cobras, electric cars, trikes, bombers,
   superguns and launchers. An attack order on something the unit cannot
   hit is dropped, as `find_target` drops it. The peon tank's
   `HIT_AERIAL` is Grawehr's (the 1998 `peontank.cc` has only
   `HIT_GROUND`); kept, as the fork's `balance.scm` is ours. The base
   launcher fires only at supertanks (its own `can_attack`). Not ported:
   the original's superguns and launchers lack `TARGETABLE` (no unit
   could attack them), which would leave the campaign's supergun
   objectives to the supertank alone.
   Blasts reach in three dimensions, as `g1_apply_damage` measures them
   (done 2026-11-28): helicopters fly at the original's `FLY_HEIGHT`
   1.5, money planes at 3, jets and bombers at 2.2 (the usual height of
   `test`'s air path nodes; our maps keep none), and a shot aimed at an
   aircraft bursts at its height. So a heavy rocket (radius 2) on the
   ground catches a helicopter over it but not a jet; a nuke catches
   both. A body's size widens the reach sideways only, so ground blasts
   are unchanged. Damage falls off to nothing at the edge, and blasts hit
   friend and foe (2026-12-23).
7. **Sound (done, 2026-10-04).** The 15 original tracks (`data/music`)
   and the original sfx set (`data/sfx`, 102 files) are bundled and the
   ones in use are compiled into the binary (`src/audio.rs`), decoded by
   rodio's pure-Rust symphonia, so the release's mpg123 decoder never
   ships. Each level plays its place's track (test: Greece, snow: Zurich,
   egypt2: Cairo), F9 steps through the tracks as in the original, F8
   toggles sound, `--mute` starts silent; no audio device means silence,
   not an error. Effects: supertank main gun per upgrade level, rockets,
   machine gun, unit and tower fire, explosions, and the original radio
   voice lines (money received, bank/turret/building captured, bank and
   turret lost, supertank lost, enemy base destroyed, mission failed, and
   the per-unit "vehicle ready" calls), fading with distance from the
   supertank. A test decodes every embedded file.
8. **Campaign (started 2026-10-29).** Forty missions in five acts,
   following the original premise and music from Iraq through Egypt,
   Greece, Italy, the Alps, France, Germany and Austria to Scandinavia and
   back to Jerusalem: see `CAMPAIGN.md` and "Campaign" below. Built:
   the campaign runner, Act I (missions 1 to 7, Iraq), Act II
   (missions 8 to 14, the Levant and Egypt), Act III (missions 15 to
   27, Greece to Vienna), Act IV (missions 28 to 35, Berlin to
   Jotunheimen) and Act V (missions 36 to 40, Cyprus to the keyhole
   under Golgotha), then the epilogue and the credits: the campaign is
   complete. Cairo, Piraeus and Zurich are the original's
   own levels; the rest are new `.cmap` maps, made by `tools/gen_*.py`
   (from Act II on, on the shared `tools/mapgen.py`) and checked with
   `tools/check_map.py` (reachability over non-blocking ground, nothing
   placed on it).
9. **Follow mode and first person (done)** (see Rendering).

Open questions:
- Map orientation: whether Golgotha's +y is south (as drawn here) or north.
  If maps come out mirrored compared to the original, flip y in one place
  (`render.rs`).
- Which fork level is the Switzerland demo and which the Cairo one.
- The flat levels (`ch03`, `axhausen01`, ...): genuinely flat, or terrain
  stored somewhere the reader does not look yet.
- Pace: units drive at the original 0.08 cells per tick (0.8 cells/s), so
  on `test` a push takes about five minutes. Faithful, maybe slow for a
  terminal session. A game speed option is built (2026-11-28,
  `src/settings.rs`): normal, fast (1.5x), faster (2x), on F3 in battle,
  the title's Speed entry and `--speed`, saved as `speed = NAME` in
  `settings.txt`. It shortens the 30 Hz tick, so everything runs faster
  together and plays the same; films and the probe are untouched.
- Credits tribute (done 2026-10-04): the team photo on a supertank
  (`1group_ontank*`, in the 1998 public-domain textures) opens the
  credits. The Crack dot Com billboard is not used ("Crack dot Com" stays
  a trademark).
- Globe shape (settled 2026-10-04): in David's terminal the title globe
  comes out a little taller than wide (no pixel size reported, so the 2:1
  cell fallback is used). He likes it that way: leave it, no aspect fix.
- Mouse aim is new (2026-10-04) and untested by hand; the pad layout too
  (only detection was verified here).

## The skeleton

```bash
cargo run --release              # test level
cargo run --release -- snow      # snow level (also: egypt2)
cargo run --release -- --info    # what the level reader sees
cargo run --release -- --at 70,104   # dev aid: start the supertank at a map position
cargo run --release -- --mute    # no sound (F8 toggles in game, F9 next track)
cargo run --release -- --export snow maps/zurich.cmap   # a bundled level as .cmap
cargo run --release -- maps/piraeus.cmap                # play a .cmap
cargo run --release -- --new delphi 120x120 grassfull   # new map in the editor
cargo run --release -- --edit maps/piraeus.cmap         # edit a map
cargo test                       # level reader + every bundled cell has a tile colour
cargo test soak -- --ignored --nocapture   # every map ten minutes at random (SEED=n)
RUST_LOG=debug cargo run --release 2>calvary.log   # session log
python3 tools/tile_colors.py     # rebake data/tile_colors.tsv (needs Pillow)
```

Controls: W/S throttle gear (sticky: R, N, 1, 2, 3, so driving works on
terminals that never report key release), A/D turn, Q/E turret, SPACE main
gun, F machine gun, ENTER rocket (two), 1-8 build at the garage, V
bridger, 9/0/B helicopter/jet/bomber at the airbase, P a money plane, N a
supertank for the reserve,
J switch route at the nearest junction (or click a junction), unit
commands (click/drag select, right-click to move or attack; U , . G X R Z), T turret lock (tracks the nearest
enemy within 14 cells and aims shells at its height), TAB
strategy view, M follow mode then first person, L follow camera after the turret, F3 game speed, F7 picture mode, `+`/`=` and `-` zoom the tactical view (1, 2, 4 or 6
columns per map cell; contour spacing scales with it), `[` `]` previous/next level, F1/H/? help window (opens
at start, pauses the game; two columns from 156 columns wide, otherwise
Up/Down, Page Up/Down, Home/End or the wheel scroll it), ESC closes help or quits. With the kitty
keyboard protocol keys are exact; otherwise a key counts as held while OS
repeats keep arriving.

Mouse, after the original's action mode (its manual, section 3.3): in the
tactical view the turret follows the pointer (a `╋` crosshair marks it)
and shells arc to land where you point; left button fires the main gun,
unless it is on one of your units (selects it) or on a junction (switches
it); left drag box-selects; right button commands the selection (go
there, or attack what is under it) or, with nothing selected, fires the
machine gun. Q/E or the pad's right stick take the turret back from the
mouse. The scroll wheel zooms (battle and editor) and moves
through the title menu. On the strategy map the mouse only selects and commands.

Gamepad (gilrs, feature `gamepad`, on by default; the same approach as
`games/marble-recovery`): left stick drives with analog throttle and
steering (a W/S press hands driving back to the gears), right stick points
the turret in a map direction and clicks for the turret lock, RT main gun,
LT machine gun, X rocket, LB/RB zoom out/in, d-pad left/right moves a
build cursor shown in the HUD and A builds, d-pad up rallies nearby units
and down holds them, B switches the nearest junction, Y map view, Start
help, Back next music track; in the title menu the d-pad moves and A or
Start picks. Only pads in SDL's controller database are used, because
gilrs also reports 3D mice and tablet key pads as gamepads (David's
3Dconnexion receiver is one; it is skipped, the 8BitDo SF30 Pro in XInput
mode shows as "Xbox 360 Controller" and is used);
`CALVARY_ANY_PAD=1` accepts everything. `--no-default-features` builds
without it.

Layout: `src/level.rs` (format reader, objects, paths + tests),
`src/rules.rs` (win and lose conditions), `src/campaign.rs` (missions,
briefing and result screens, saved progress),
`src/balance.rs` (reads `data/balance.scm`), `src/terrain.rs` (heights,
tile colours, shading), `src/tank.rs` (supertank physics), `src/world.rs`
(entities, path graph, combat, economy, computer player, battle probe;
`src/world/hero.rs` the computer's supertank, `src/world/crates.rs` crates),
`src/game.rs` (ties the supertank, its shots, the world and particles
together; bundled levels), `src/sprites.rs` (half-block pixel layer and
every sprite), `src/models.rs` (the original's 3D models),
`src/debris.rs` (wreckage and smoke),
`src/picture.rs` and `src/mosaic.rs` (pixels to cells),
`src/render.rs` (views, HUD, help), `src/input.rs`,
`data/levels/` and `data/balance.scm` (verbatim copies from the fork),
`data/tile_colors.tsv` (generated: name, colour, flags, aliases).

The tactical camera follows a look-ahead point in front of the tank
(along the hull, scaled by speed up to 35% of the view, behind when
reversing, eased in and out), so a moving tank settles near the trailing
third with two thirds of the view ahead. It holds still while that point
is in the middle 40% of the view, scrolls only near the edges, stops at
the map border, and always moves in whole terminal cells (fractional camera positions re-sample the
terrain every frame and make the ground shimmer).

Colour-key textures (`pink`, `alpha`) that some levels use as stray marker
cells are painted like their neighbours.

Shells and rockets fly a ballistic arc (apex 18% of the distance) to the
locked target or to full range, and stop where the terrain rises above
them, so tall hills still give cover; machine gun bullets fly flat. The
player's weapons use the table's b120mm, chain_gun and heavy_rocket.
Unit weapons fly to their target point (guided missiles and rockets home)
and instant weapons (speed 0: bolt, electric beam) hit at once and draw a
beam. Health bars appear over anything damaged. Blocking tiles (the original `BLOCKING` flag,
e.g. rock edges along rivers) and slopes steeper than 1.6 stop the tank.

Session logging follows the Asciiverse convention: every raw key event, view,
gear and level changes, each shot, and a state snapshot every 500 ms.

## Title and opening (`src/title.rs`)

Starting without a level or map argument plays the opening over the
splash theme: the Shakespeare epigraph from crack.com's own Golgotha pages
(Richard II, IV.i, "...the field of Golgotha and dead men's skulls"), then
the original Act 1 Scene 1's spinning globe against the stars, in Braille,
with the Golgotha site (Jerusalem, 31.8 N 35.2 E) pulsing red, captioned
"2048" and "The Golgotha Transmission". Any key, click or pad button
skips it. The globe is NASA's Blue Marble (public domain, `data/IMAGES.txt`)
on a sphere in half-block pixels. The title: CALVARY in block letters
over the dimmed globe, which turns and tilts to the selected entry's place
(an amber ring and a caption with its coordinates; Golgotha for Controls,
Credits and Quit; campaign city names in `.cmap` file names are
recognised), a menu low on the screen (the three bundled levels, every `maps/*.cmap`, Controls, Credits,
Quit; keys, mouse or pad), and a dedication to Dave Taylor, Jonathan
Clark, Carly Taylor and the team. Credits, Nintendo style, to the
Jerusalem track: the Golgotha team photo on a supertank (from the 1998
release's own textures, `1group_ontank_*`; it was a billboard in their
movie level), then name cards over it one by one (Dave Taylor, Jonathan
Clark, Carly Taylor, Gene Rosenburg), then the full roll rising with game
sprites alongside it (supertanks, peon and cobra tanks, helicopter,
bomber, jet...), then the finale. The roll is drawn in Braille dots with
the public domain X11 misc-fixed 5x8 font (`data/font5x8.txt`, baked by
`tools/font5x8.py`; headings at twice the size) and moves a quarter row
at a time, 4 rows a second; lines are kept to about 35 characters so it
fits 120 columns, and narrower terminals fall back to plain text a row at
a time. The finale: Switzerland (`snow`) playing itself in the follow
view, framed like a picture (a thin gilt frame, about 2:1, black around;
full screen only when the terminal is too small), muted to near grey, our garage building and the supertank riding
behind the lead of the convoy (firing at what comes near, backing out
when stuck), with "Thank you / for playing." under it in large
half-block letters from the same font. The autopilot is only the
fallback: the finale plays films of David's own driving when any are
bundled (see Films below). The roll lists the Golgotha team exactly as crack.com's credits
page did (copy and URL in
`references/Golgotha/crack-com-story/`), including Carly Taylor as the
creator of the name and the plot. Esc in a battle returns to the title
(opening skipped); Ctrl+C quits outright; `--no-intro` starts at the
title; a level, map or `--at` argument skips the title entirely.

## Campaign (`src/campaign.rs`)

The title's first entry, "Campaign: mission N, PLACE", starts the furthest
mission reached (left/right pick an earlier one). Each mission is a
`.cmap` built into the binary (`MISSIONS`, `include_str!`), so the game
needs no `maps/` folder when installed. Flow: a briefing over the globe
turned to the mission's place (the act's line from Kruese's Golgotha
Transmission on its first mission, then Sgt. Reid Charles' radio call
typed out, then the objective; Enter moves out, Esc goes back), the battle
(help closed, level keys off, F1 still opens help; a decided battle ends by
itself after 5 s, Esc ends it at once; Esc mid-battle returns to the
title), then the original's own result screen, `youwin.jpg` ("MISSION
COMPLETED!") or `youlose.jpg` from the 1998 release (`data/youwin.ppm`,
`data/youlose.ppm`, see `data/IMAGES.txt`) with the reason. A loss offers
another try straight away; a win saves progress
(`$XDG_DATA_HOME/calvary/campaign.txt`, via `directories`) and goes to the
next briefing.

Mission 1, **Al Basrah** (`maps/al-basrah.cmap`, 100x100): a beachhead on
the west bank of the Shatt al-Arab. Our HQ on the docks in the south-east,
date groves along the bank, desert dunes west, the old town and port in
the north. No garage: supertank only. Seven enemy towers and turrets hold
the road north (towers at 600 health, lighter than the original's 1000),
and a counterattack (three peon tanks, a rocket tank) leaves the port at
once and reaches the HQ in about 100 s. Win: `no_units 2`; lose: the HQ.
It was generated by `tools/gen_al_basrah.py` (`python3
tools/gen_al_basrah.py maps/al-basrah.cmap`, reproducible: fixed seed), a
template for the next maps; once a map is touched up in the editor, the
`.cmap` is the source.

Mission 2, **Shatt al-Arab** (`maps/shatt-al-arab.cmap`, 110x100, from
`tools/gen_shatt.py`, seed 2048): reed marsh north of Basrah cut by three
channels from edge to edge. Our landing (HQ, garage, a bank with its money
plane, so a spent war chest refills) in the south-west, the enemy's levee
base (HQ, garage, no income) in the north-east. Two causeways split at a
junction by our base and cross every channel at a one-cell narrows: six
bridge spots. Builds: peon tanks and bridgers only, for both sides. Towers
hold the far banks of the middle and last channels; the enemy's convoys
mass behind the last unbridged gap of their lane. Win: their HQ; lose:
ours. Balance probe: `MISSION=2 cargo test --release mission_report --
--ignored --nocapture` (`SUPERTANK=1` stands in for the supertank's work
by clearing towers and armour each minute and parking it on the site to
hold, if any; on Shatt al-Arab the west causeway is then bridged and the
base falls at about 6 minutes). The channels were
checked with a flood fill when the map was made: no way round, and a way
through either causeway once bridged.

Mission 3, **Ur** (`maps/ur.cmap`, 110x100, from `tools/gen_ur.py`, seed
1922 for Woolley's first season there): desert and ruined walls round the
ziggurat, three mud-brick terraces whose edges (about two cells of rise a
cell) stop the supertank, with a stair up the south face it can climb.
Calloway's dig, tents and trenches at the stair's foot. Our camp
south-west, theirs north-east, each with a bank and money plane; three
neutral banks along the two roads (west, and past the dig and the east
side) for engineers. Builds: peon tanks, rocket tanks, engineers. Two
turrets on the first terrace cover the dig. Win: `hold 1 56 52 4 90`;
lose: our HQ. The probe (`MISSION=3 SUPERTANK=1`) wins at about 4
minutes; without the supertank the enemy reaches 15 to 20 units and the
dig is never held.

Mission 4, **Nakhayb** (`maps/nakhayb.cmap`, 100x100, from
`tools/gen_nakhayb.py`, seed 4204): the western desert, two wadis between
sheer mesas (cliff cells carry the blocking flag, the map's rim too, and
no mesa cell touches open ground even corner to corner, checked with a
flood fill), meeting in the basin of Calloway's abandoned camp: tents,
crates, palms at the spring, and a neutral takeover pad. Our base south,
theirs north, a bank and plane each; a turret halfway up each wadi and a
missile tower 5 cells from the pad. Builds: peon tanks, trikes, rocket
tanks, engineers. Win: `own takeover_pad 1`; lose: our HQ. In the probe
the enemy's engineer takes the pad first and our units, passing through,
knock its turret down for our next engineer: won at about 5 minutes
even without the supertank (`MISSION=4`).

Mission 5, **Babylon** (`maps/babylon.cmap`, 110x100, from
`tools/gen_babylon.py`, seed 539): the Euphrates down the west side, the
ruined city on its tell (a street grid of baked brick, walls along the
old streets, the Processional Way north to the Ishtar Gate), and east of
it the second site: a pit with the giants' bones in the open, ringed by
four electric towers (600 health). Two roads: through the city, or
straight through the pit and its ring. Builds: peon tanks, electric
cars, rocket tanks, engineers. Win: `no tower_electric 2` (destroyed, or
taken by engineers); lose: our HQ. Without the supertank the probe loses
its HQ at about 7 minutes; with it, won at about 3. The bones are
Calvary's own scenery (the original has no such models): `giant_skull`,
`giant_spine`, `giant_ribs` (a pair across the spine) and `giant_rib`,
drawn by `sprites::paint_bones`, tall bone billboards in the follow
view; brick and ruined walls draw as oriented wall segments.

Mission 6, **The Euphrates line** (`maps/euphrates.cmap`, 110x96, from
`tools/gen_euphrates.py`, seed 2003): the river along the north, our
camp in the west with six supply trucks lined up on the road, the
forward post (two of our turrets) in the east. Two roads east, the river
road and the desert road, with a crossover between them in the middle
(four junctions in all); three enemy guns over each road, one over the
crossover, and two raiding parties already out on the roads, driving
west into the convoy; the enemy base in the south-east feeds the desert
road. Builds: peon tanks, electric cars, rocket tanks, trikes. Win:
`reach 1 car 100.5 46.5 5 4`; lose: three trucks, or our HQ. In the probe
an unescorted convoy loses three trucks before 2:00; held at home until
the road is cleared (`SUPERTANK=1`), it gets through at about 4 minutes.

Mission 7, **Nineveh** (`maps/nineveh.cmap`, 120x100, from
`tools/gen_nineveh.py`, seed 612): the Tigris down the west side, the
broken circuit of Nineveh's walls, and another giants' site on the mound
inside them, with Fisher's column camped west of it. The Americans
(player 5) hold the base in the south we came from, the Europeans
(player 2) one in the north-east; their road between their bases runs
through the site, and each sends some convoys on to our camp (the AI
takes junction branches in turn), so they meet and fight each other at
the site. An American company starts at the south gate, a European
patrol north of the site. Both armies start with 5000. Builds: peon
tanks, electric cars, rocket tanks, trikes, engineers. Win: `hold 1 60
48 5 120`; lose: our HQ. Without the supertank the probe loses the HQ
before 3 minutes; with it, the site is held and won at about 5.

Act II, **The Desertion** (2026-10-29), all on Cairo's music; probe
results are without the supertank, then with the stand-in:

- 8, **Palmyra** (`tools/gen_palmyra.py`): the rearguard at the west end
  of the Great Colonnade, the Temple of Bel, the oasis; the American
  pursuit (player 5) comes in by three roads. Win `time 300`. Lost at
  about 3 minutes; won.
- 9, **The King's Highway** (`gen_kings_highway.py`, 90x150): six trucks
  south past Kerak castle (the Europeans' garrison) or down the desert
  road the Americans raid, a crossover between; Wadi Mujib crosses both,
  passable only where the roads climb through; the road west to
  Jerusalem is closed by a rockfall. Four trucks to the south post.
  Lost with the minute-by-minute stand-in, won at about 5 minutes with
  `CLEAR_EVERY=30`.
- 10, **Sinai** (`gen_sinai.py`, 140x80): 4000 and no bank of our own;
  three neutral banks on the way west, paid out only once an engineer
  takes one; the Europeans hold the Mitla Pass between two sheer ridges,
  towers on the ridge tops, rocket tanks in the dunes. Win: their HQ.
  Lost at about 6 minutes (their engineers take every bank); won at 8.
- 11, **The Suez Canal** (`gen_suez.py`): six trucks west over three
  crossings where old piers leave one cell of water for a bridger; the
  Europeans on the far bank shoot the decks, the Americans come down the
  near bank. Lost before 2 minutes; won at about 5.
- 12, **Cairo** (`gen_cairo.py`): the original `egypt2` level, read
  through `--export`, everything on it kept (the European supertank moved
  from beside our launchers, which killed it at once, to its own HQ),
  with factories, banks, turrets, roads through the streets and our
  airbase: the first helicopters. Win: their HQ. A stalemate; won at
  about 11. The neutral pad in the south carries the two European guns
  on the southern approach (an engineer on it turns them).
- 13, **Giza** (`gen_giza.py`): three pyramids in the terrain (too steep
  to climb) and the Sphinx, in the original's Sphinx limestone; the
  Europeans dig by the great pyramid, and the Watchers' Order comes up
  out of the Valley Temple. Win: `no garage 6`. Lost at about 3; won at
  4 to 5.
- 14, **Alexandria** (`gen_alexandria.py`): three ships at the quay,
  boarded from takeover pads; the Europeans hold the waterfront and a
  squadron of their jets and bombers is in the air at the start (ai_joe's
  formations never build jets, so the strike is placed). Win: `own
  takeover_pad 1 2`. Lost at about 3; won at about 7 (after the bomber
  and targeting fixes, with two more aircraft in the strike; since the
  air flags the bombers go for the supertank too, so the stand-in has to
  start at the first minute, `CLEAR_FROM=60`).

Act III, **The European War** (2026-10-29), Greece to Vienna. Probe
results (after the targeting fix: the stand-in also sends idle units
back to their roads, units near an enemy building at it, and the
nearest unit by road for a loose relic, as a player would):

- 15, **Piraeus**: the original `test` level (`maps/piraeus.cmap`, the
  export, with its default rules written out), a build list without
  busters, cobras and bombers, 20000 for the Europeans. Stalemate alone;
  won at about 14 minutes.
- 16, **Delphi** (`gen_delphi.py`): the sanctuary under the Phaedriades,
  three European superguns on the heights. Win `no supergun 2` (taken or
  destroyed). Lost at about 4; won at about 3 (14 with `SPARE=supergun`,
  the army taking them).
- 17, **The Ionian crossing** (`gen_ionian.py`): Lefkada on its causeway
  (a garage and a supergun over the strait), the European HQ and
  airbase on Kefalonia past Ithaca, reachable only by air: bombers. Win:
  their airbase and the supergun. Lost at about 6; won at about 6.
- 18, **Naples** (`gen_naples.py`): Vesuvius waking. Lava (a `lava*`
  tile with the wave flag) burns ground units and the supertank, 10 a
  second; a `volcano` object throws bombs onto its cone (60 over 1.5
  cells, every side, landing ring shown). The original's tiles carry a
  `damage` value (`tile.h`, set in its editor's tile dialog) that no code
  applied and no tile set. Hold Herculaneum. Lost at about 4; won at 5.
- 19, **Pompeii** (`gen_pompeii.py`): night (`night = true`: dark
  ground lit round our own, enemy vehicles seen only within 9 cells of
  something of ours; the editor shows it by day). The first relic race:
  a `relic` object cannot be shot; the first ground unit or supertank of
  any army to reach it carries it home by the roads (a `Home` order:
  node to node by the shortest way over anyone's roads), and drops it
  where it dies; route units within 8 cells go for one lying loose; a
  supply truck carrying one keeps to its road. Bringing it home is a
  `reach` condition. Lost at about 4; won at 5.
- 20, **Rome** (`gen_rome.py`): the seven hills, the Tiber, the walls,
  the Colosseum. Tank busters and cobras join our list. Hold the
  Palatine (destroying the HQ was the first plan; one buster did it
  alone before the targeting fix). Lost at 5; won at 5.
- 21, **Turin** (`gen_turin.py`): the Order's truck drives the Shroud out
  of the city to the Alpine road; kill it and bring the Shroud home.
  Lost at 3; won at 7.
- 22, **The Gotthard Pass** (`gen_gotthard.py`): six trucks north up the
  Tremola, over the pass, through Andermatt and the Schollenen gorge.
  Avalanches: a `cornice` object comes down when any side's shot lands
  within 1.6 cells, and runs 12 cells along its heading, 2.2 wide, 250
  to everything on the ground, in powder snow. Lost at 2; won at 5.
- 23, **Zurich**: the original `snow` level with its own road tiles made
  into paths (`gen_zurich.py`, through `--export snow`) and five neutral
  banks beside them. Win: own four banks. The army can win it: about 10
  minutes either way.
- 24, **Chartres** (`gen_chartres.py`): the Veil in the cathedral (a
  `cathedral` prop: cross plan, apse, two west spires, the green copper
  roof), the Order from the east and the Europeans over the Eure. Hold
  out six minutes. Lost at 3; won at 6.
- 25, **The Loire** (`gen_loire.py`): the Order's chateau (the
  original's `francecastle`, 2.9 by 2.85 cells measured from its `.gmod`)
  inside a raised curtain wall of blocking castle tiles and a moat, a
  supergun in the courtyard that outranges our busters. Destroy their HQ.
  Lost at 3; won at 4.
- 26, **Munich** (`gen_munich.py`): the Order's three factories at the
  Allach works and the Moosach yard, at the original's garage health
  (4000), each with its own guns, three superguns. Destroy them. The
  army grinds it at about 11 minutes (busters shooting units at the
  factory doors wreck the factories); with the stand-in, 7.
- 27, **Vienna** (`gen_vienna.py`): the Holy Lance in the Hofburg's
  treasury inside the Ring, under a European tower guard; the Order from
  the west, the Europeans over the canal. Lost at 4; won at 4.

Act IV, **The North** (2026-10-29), Berlin to Jotunheimen. Before it,
the original's air flags (Plan 6) went in and every mission was probed
again: unchanged but Alexandria (now `CLEAR_FROM=60`).

- 28, **Berlin** (`gen_berlin.py`): the Order's command in the
  Tiergarten, a pad under its own turret inside a ring of guns and a
  supergun; an engineer in wins. The Europeans keep to Kreuzberg (by the
  Tiergarten they shot the command's turret for us). No tank busters on
  the list, as on Piraeus. Lost at 3; won at 5.
- 29, **The Baltic crossing** (`gen_baltic.py`): six trucks over the
  frozen Gulf of Finland, an open lead with three ice bridges, superguns
  on two islands, battleships in the lead, our aircraft on a carrier.
  Four trucks ashore. Lost at 2; won at 5 (the trucks detour round the
  holes the superguns open).
- 30, **Helsinki** (`gen_helsinki.py`): the Finns join, holding the
  Senate Square; the Europeans on Katajanokka, with an airfield, a
  battleship and Suomenlinna's supergun; an ice road over the South
  Harbour. Their HQ; ours and the Finns' must stand. Stalemate alone; won
  at 5.
- 31, **The Finnish lakes** (`gen_lakes.py`): two chains of lakes from
  edge to edge, six one-cell narrows with their bridges blown, a Finnish
  detachment. Their HQ. Stalemate alone; won at 6.
- 32, **Lapland** (`gen_lapland.py`): the polar night, the Order's two
  factories somewhere in the fells, three roads out not saying where they
  go, frozen lakes, reindeer herds. Lost at 4; won at 9.
- 33, **The fjord** (`gen_fjord.py`): one road along a ledge, three
  streams with blown bridges, the Order's own supertank, a supergun and
  two battleships under the ledge; a short build list. Stalemate alone;
  won at 13.
- 34, **Svalbard** (`gen_svalbard.py`): Calloway's letters in a vault cut
  into the mountain over the frozen Adventfjorden; our road and
  the Europeans' over the ice, the Order on the north side. Lost at 5;
  won at 5.
- 35, **The Nephilim Battle** (`gen_nephilim.py`): Jotunheimen's frozen
  lake, eight Nephilim under the ice, the Order's rite on alien crust on
  the north shore, its convoys waking them. Hold out seven minutes. Lost
  at 4; held with the stand-in (which clears giants with the rest; with
  `SPARE=nephilim` its parked supertank is stamped flat, as a driven one
  need not be).

Act V, **Golgotha** (2026-10-29), Cyprus to the keyhole, all but Cyprus
on the Jerusalem track:

- 36, **Cyprus** (`gen_cyprus.py`): the Americans hold Limassol, Akrotiri
  and Kolossi castle (the `francecastle`); we land at Paphos with the
  Finns. Their HQ. Stalemate alone; won at 5.
- 37, **Jaffa** (`gen_jaffa.py`): the landing under the old town, the
  three armies from the north, south and east; take the old town and
  hold it two minutes. Lost at 14; won at 4.
- 38, **The walls of Jerusalem** (`gen_walls.py`): the Old City in the
  original's Jerusalem tiles and wall pieces, the Temple Mount and four
  churches, every army at a gate. Hold seven minutes; `harm 1 3` loses.
  Lost at 4; held.
- 39, **The dig** (`gen_dig.py`): Calloway's trench zigzagging into the
  hill, five falls of rubble, each checked to close the way alone, the
  Order's guns in side cuts; the supertank to the chamber
  (`reach 1 stank`). Lost at 5; won at 6 (the stand-in drives the
  supertank down once no rubble is left).
- 40, **Beneath the place of the skull** (`gen_skull.py`): alien-crust
  caverns in the dark, three tunnels to the great hall and the keyhole,
  giants sealed in the rock beside the tunnels. Destroy the keyhole. Lost
  at 3; the army takes it at 4 (`SPARE=keyhole`: the stand-in's clearing
  would otherwise take the keyhole with the towers).

After the last win: the epilogue (`campaign::epilogue`), the press
conference of the original's Act 1 Scene 1 answered by Kruese over the
turning globe to the splash theme, then the credits to Jerusalem
(`title::Start::Credits`).

## Films (`src/film.rs`)

F12 in a battle starts and stops recording a film (a blinking REC in the
HUD); leaving the battle or changing level also stops and saves it, to
`films/LEVEL-UNIXTIME.cfilm` (ignored by git). `calvary --film FILE`
plays one full screen in the follow view, looping, so recordings can be
reviewed. The good ones go to `data/films/` and into the `FILMS` list in
`src/title.rs`, and the credits finale plays them in turn inside the
frame, fading at each cut.

A film records what is shown, not the inputs: the supertank, every
entity (all of them on the first tick, then only what changed), shots,
bolts, explosions and breaking ice, rounded to 0.01, gzipped text (about 120 KB a
minute). Explosion particles are regenerated on playback. Input replay
(a Doom-style demo) would be smaller but would desync with every later
change to balance, AI or physics; a film keeps playing whatever happens to
the rules. The camera comes from the recorded follow heading, so a film
can be recorded in any view. A test plays a recorded battle back and
checks every tick against the original.

## A sequel idea: Hellas Planitia (David, 2026-10-04)

David sees a follow-up set on Mars, at Hellas Planitia, the great impact
basin (about 2,300 km across and 7 km deep, the lowest ground on the
planet). The original story never leaves Earth (checked against the
recovered crack.com pages), so this would be our own continuation; the
teaser's "awesome supernatural conflict behind a veil of political
discord" is the natural bridge. Engine-wise it is mostly data: a red
terrain palette, thinner air and lower gravity for the shell arcs, and the
title globe turning from Earth to Mars. Mars imagery for the globe: NASA
(MOLA, Viking mosaics); check the exact licence of the chosen map first.

New tech for it (David): different kinds of flying objects and spider
tanks. What the 1998 data already offers toward an alien front (checked in
the fork, 2026-10-04): `alien_crust` and `alien_crust2` textures (the
editor's "alien" tile set), lava, lava rock and crater tiles, `blackhole`
models, the vortex missile and the plasma bolt. Nothing walks: there is no
spider, walker or mech model, so spider tanks are new design. In our
renderer they fit the existing approach: a half-block sprite whose legs
step on a gait cycle driven by the odometer (as the tread bands are now),
and a walker could ignore the slope limit that stops wheeled units, so it
climbs where tanks cannot. Hovering craft reuse the aircraft path: a
sprite with a ground shadow, flying low along routes.

## The review of 2026-12-23

The whole game, code and port against the original's source. The bugs
found were fixed the same night; where the port plays differently from the
original on purpose or by oversight, and a change would move the balance of
all 40 missions, it was left for David to decide. Nothing on that list is open any more.

Closed the same day, at David's word (`src/world/original.rs` checks each
against the original's numbers):

- **Towers** (`salvo`): the electric tower spins up for 4 s, then fires 20
  bolts, one a tick, and loads for 2.5 s; the missile tower fires six
  missiles the same way. At their last point of health they shut down
  instead of falling (`Entity::shut_down`: dark, `t` on the map, no target),
  which the win and lose rules count as gone (`in_service`), and an engineer
  puts one back to full health for his side. Towers and turrets bring their
  guns round at 0.1 rad a tick.
- **Tank busters** raise the rack for a second, fire one rocket (1000), and
  go up themselves 1.5 s later.
- **Mending** (`mends`): turrets and cobras 1 a tick, superguns 2.
- **Moving fire**: units on a road, or sent somewhere, drive on as they
  shoot; they stop only for an enemy vehicle close ahead on their road
  (`way_barred`), at the road's end, on Hold, or attacking what they were
  sent at.
- **The computer's supertank** (`src/world/hero.rs`, after `guide_hero`):
  drives to one random place after another, circles what it meets, and fires
  a rocket at another supertank, else the main gun, else the machine gun,
  with the player's own ammunition; it refits at its HQ. Ours: it finds its
  way round rock and water (the original gave up after 300 ticks), and goes
  home when it has run dry.
- **Crates** (`src/world/crates.rs`): one in eight of what is destroyed, not
  ours, leaves one for 20 s: 50 armor, 20 shells, 20 machine gun rounds, a
  rocket or $1000, with the original's models (lids colored by contents) and
  sounds. The computer's supertanks take them too. Ours: picked up within
  0.9 cells, the original's 0.5.

Closed on 2026-12-23 too, the last of the list:

- **Banks** fill from the start, nobody's too (first crate at once, one
  every 500 ticks, ten at most), and send up a money plane of their own
  when first taken (`Entity::planes`; the ones a map places are their
  side's). A plane carries one crate a trip. P buys another at a bank, $500.
- **Supertanks**: one in the field and three in reserve (`START_LIVES` 4), N
  buys more at the HQ for 10000 (five in reserve at most). With the last one
  lost, the HQ buys the next by itself if it can pay (ours). The computer's
  first three replacements are free too, on maps that place it one. The kill
  ratio divides by those lost (`World::lost`), as bought ones do not count.
  P and N are ordinary entries of the build bar (`BUILDABLE`).
- **Guns come round** (`swing`): 0.2 rad a tick for peon tanks, cobras and
  base launchers, 0.1 for rocket tanks, turrets and towers, 0.01 for the
  supergun (half a turn takes half a minute, so go round it). The electric
  car has no turret: it fires ahead only, and turns on the spot when it
  stands. The supergun's shots at random spots are not ported.
- **Blasts** do all their damage to what they hit and less further out,
  down to nothing at the edge, to friend and foe alike, the player's
  supertank included. The trike hurts only what it runs into.
- **Piraeus's bridge spots**: `level.rs` reads `bridgeable_spot` out of the
  saved Lisp variables (the symbol `yes`), eight nodes on `test`, marked in
  `piraeus.cmap` too.

The probe takes `SEED=n` for another battle on the same map; with four seeds
each, all 160 are won (after guns for our base at Cairo and smaller raids
at Suez).

All 40 missions were probed again. With the stand-in all are won; Rome, the
Loire and Suez were lost at first (enemy columns no longer stop at the first
shot, so they reach a base with nobody driving in under two minutes), as was
Munich, so those bases got a few guns, and the enemy there less money or a
smaller first column. The probe's stand-in now also clears the enemy
supertank and sends engineers for banks, and `MAP=file` probes a `.cmap`
without a rebuild. Times written in the mission notes above are from before
this.

## The project page (`docs/`, 2026-12-24)

https://theasciiverse.github.io/calvary/, GitHub Pages from `main:/docs`.
Redone the same day as a game's launch page, at David's word, after looking
at some twenty others: it is about the game. No comparing with the original
(or theirs against ours), no explaining how it draws, no hedging; the picture
modes are four looks to choose from. Golgotha may be named. The Asciiverse
logo is at the top, in Play and in the footer.

The writing tells the story in the game's own voices (David: the first
draft's slogans were "poor and unexciting"): Kruese's press conference and
the Shakespeare from crack.com's script page, lines from its press releases
(`references/Golgotha/crack-com-story/`), Reid's briefings as captions.
Quotation marks only round words that are really in those sources. Headings
are Big Shoulders Stencil; the coding font only where there is code.

The film behind the title (`img/hero.mp4`) and the pictures are staged and
drawn by the game's own renderer: `docs/shots.txt` lists the scenes, the
ignored test `photo` in `src/chase.rs` takes them (`CHASE_OUT=folder
[ONLY=name] cargo test --release photo -- --ignored`), ffmpeg (15 fps) and
cwebp pack them. Unit pictures come from the ignored test `roster`.
The trailer is its own film, not the 100x30 catalog preview (David asked for
it sharper): `docs/trailer.txt` stages the scenes, the same test plays them
for real at 200x56 in Mosaic (`drive=`, frames piped to ffmpeg, sounds
listed with their times), and `docs/make_trailer.py DIR` cuts them with
captions, the Nephilim Battle and the game's own sounds into `trailer.mp4`.
`music/` holds four of the tracks at 112k.

## Status

**Not at launch (David, 2026-10-27):** Calvary is held back from the
Asciiverse launch until at least the campaign's first act is built. As of
2026-10-29 the whole campaign (five acts, 40 missions, and the epilogue) is built; mission 1 was first played
through by a person on 2026-12-27. README.md, LICENSE (MIT, as the other Asciiverse titles), the
store page and manifest (`hub/catalog/calvary.md`, `.toml`; year 1998, the
original's, so neither OLD! nor NEW!) and the 100x30 preview
(`asciiverse/calvary.cast`, recorded by `asciiverse/record-preview.sh`
with hub's `tools/castrec.py`) were written 2026-10-29, at David's
request. Smallest playable size: 100x30 (at 80 columns the battle HUD
loses the ammunition counts).

All five acts are built (2026-10-29): missions 1 to 40, each with its
own map, rules and briefing. Only mission 1 has been played through by a
person (2026-12-27); for the rest the balance comes from the mission probe only.

As of 2026-10-04: opening and title (textured Earth, regions per battle,
credits), a full battle on `test` with units, economy, air, upgrades,
the ported `ai_joe`, sound, keyboard + mouse + gamepad controls, the
`.cmap` format and map editor, and a 40-mission campaign draft
(`CAMPAIGN.md`). Next candidates: decode the original's Lisp variables
(bridger, 3 campaign missions), test-play from the editor, the first new
campaign map (Al Basrah).

Playable battle on `test`: both bases, the path network, units built from
the garage, towers, banks, capturable neutrals, the computer player, and a
win/lose condition. `snow` and `egypt2` load their objects but are not
full battles (see Level files).
Conceived 2026-07-02 at scout camp. Renamed from Golgotha 2026-07-08.
Sources checked, skeleton built, objects/paths/units/economy added 2026-10-04.
