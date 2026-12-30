# What is changed against Tequila v1.0.0

Every part has a switch of its own. They are set in `switches.txt`; take a line out and that part is off. "New" means it was built and tested but not yet played for long.

## The processor

| Part | Switch |
|---|---|
| A sixth thread that prepares a frame, where the processor has 16 threads or more | `LARP_X_MORE_RECORDERS` |
| What a draw needs is looked up once and not for every draw | `LARP_X_LOOK_ONCE` |
| Jobs the main thread waits for go first | `LARP_X_TICK_FIRST`, `LARP_X_BALANCE` |
| The next step of the world starts beside the hand-over of the last frame | `LARP_X_HAND_BESIDE` |
| Large buffers go to the card on a thread of their own | `LARP_X_COPIES`, `LARP_X_COPIES_FIRST` |
| Work at a frame's end is done beside the thread that draws | `LARP_X_ENDS_BESIDE` |
| NVIDIA's compile threads keep off the cores the game needs | `LARP_X_DRIVER_ROOM` |
| How much of all this runs, and one step down after a failed start (new) | `processor.txt`, `LARP_X_PROCESSOR` |

## The graphics card

| Part | Switch |
|---|---|
| Triangles nobody sees are thrown away by compute before the draw | `LARP_X_FIRST`, `LARP_X_FIRST_CUTS` (needs the programs in `port\tequila-sunrise\programs`) |
| Fire and marks on moving things: corners share their work | `LARP_X_LEAD` (needs the programs in `port\tequila-sunrise\programs`) |
| Finer models farther away (1.0.0's third on top of your draw distance) for buildings, cars and people, and not for plants, whose leaves cost 0.5 to 1.1 ms a frame (new) | `LARP_X_LEAVES_BY_DRAW` |
| Trees stay 3D as far as before 1.0.0, in the picture and in reflections: 2 to 2.5 ms a frame. `1.5`, or `2` and `4`, bring the far ones back | `LARP_TREE_REACH`, `LARP_RT_TREE_DISTANCE` |
| 13 programs written by hand for Tequila 0.7.1, which 1.0.0 left out, are back because they are quicker (new) | in `shaders/native-replace` |
| Four passes that 1.0.0 gave back to the game's own programs run ours again: the grid of brightness (26 us for 73), the last picture (85 for 118), the half-size picture for the glow and the sorting of lights. With `hdr = renodx` the first two stay Tequila's, so its HDR sliders work (new) | `programs/own` |
| The heavier program for light from other surfaces, made for Max Ray Tracing, runs only while that mode runs. Before, choosing the mode without Ray Reconstruction was enough: 285 us for 135 (new) | always |
| What is only drawn in front of glass is left out when no glass is in sight | `LARP_X_GLASS_SKIP` |
| Puddles are looked for only when something changed | `LARP_X_PUDDLES` |
| Shadow maps of lamps are copied by the card and not by a program | `LARP_X_DEPTH_COPY` |
| Distant lights and stains are read from the card's own memory | `LARP_X_LIGHTS`, `LARP_X_STAIN` |
| Jobs wait only for what they really read | `LARP_X_EXACT_CHANGES`, `LARP_X_BARE_WORDS` |
| Small jobs start as soon as their input is there | `LARP_X_EARLY_LIGHT`, `LARP_X_EARLY_WIND`, `LARP_X_EARLY_NET`, `LARP_X_EARLY_LEAN` |
| The network that moves faces runs beside the drawing | `LARP_X_FEED`, `LARP_X_FEED_NET` |
| The card itself finds out which way of writing a program is quicker | `LARP_X_TUNE`, `LARP_X_SELF_TEST` |

## Frame generation

| Part | Switch |
|---|---|
| Generated pictures are made in the frame's own order | `LARP_X_FG_DIRECT`, `LARP_X_FG_INLINE` |
| A queue of pictures in front of the card is let out in small steps (new) | `LARP_X_LEND_SOFT` |

## Loading and stutters

| Part | Switch |
|---|---|
| Up to twelve threads read and unpack in a rush | `LARP_X_READERS` |
| What the game waits for goes first (new: 15 of 16 reads, before 3 of 4) | `LARP_X_READS_ASKED` |
| Pieces unpacked a moment ago are kept, up to 8 GB where the PC has the memory | `LARP_INFLATE_CACHE_MB` |
| Those pieces are copied past the processor's cache (new) | `LARP_X_PAST_CACHE` |
| Textures come before the lists that need them | `LARP_X_FILES_FIRST` |
| A pipeline that is late does not hold a frame up for long | `LARP_X_LATE_PIPELINE_MS` |

## Story bugs of the game itself (new)

Put right in the script's code each time the game loads it, and only where that code is exactly the known one. Nothing on the disk changes. All are on with `LARP_X_SCRIPT_REPAIRS` = `1`, or some by name:

| Name | What |
|---|---|
| `lines` | Spoken lines that never come, and a few that repeat without end |
| `mixups` | An order meant for one person, car or lift goes to another |
| `stuck` | Trains that stand after one mission, a partner who does not come when called |
| `stunt` | Stunt jumps that stay off after one mission |
| `minigame` | An arcade shooter that does not aim or fire straight up and down |
| `picks` | The last one of a list that is never picked at random |

## Crashes and hangs of the game itself (new)

| Part | Switch |
|---|---|
| A pool of 40 events for jobs that hands one out twice | `LARP_X_EVENT_POOL` |
| An object without a model, a file without a type, a broken thing that asks for a missing bone | `LARP_X_NO_MODEL`, `LARP_X_NO_FILE_TYPE`, `LARP_X_BROKEN_HALVES` |
| A check that ends the game after several slow frames | `LARP_X_SLOW_FRAMES` |
| The picture is set anew before the map's own start | `LARP_X_RESET_PASS` |

## Picture and settings

| Part | Switch |
|---|---|
| Anisotropic filtering on every surface | `LARP_ANISO_ALL` |
| Reflections with a ray for every pixel at every quality | `LARP_FULL_REFLECTIONS` |
| Small things near the player hold still | `LARP_STEADY_NEAR_DETAIL` |
| Light on moving people and cars follows sooner | `LARP_X_PEOPLE_LIGHT` |
| The higher levels of the trees are let through | `LARP_TREES_ABOVE_RETAIL` |

## Other PCs

| Part | Where |
|---|---|
| Buffers, threads and memory by what the PC has | `tools/pick-card.ps1` |
| Smaller buffers for cards with 8 GB (new, not tried on such a card) | `render/first.rs` |

## Extras (left out by `PLAY-NO-EXTRAS.bat`)

Achievements with pop-ups, the menu of story outfits, rivals that catch up less in races, the story watcher.

## What was tried and did not help

So that nobody has to do it again: packing small jobs side by side inside a list, sorting rays before they are shot, the card's own thread reordering for reflections, a depth pyramid for the ray marches, other seats for the recording threads on a processor with two halves (it froze the game), and larger thread groups for ray searches.
