# Phase 4b: exact mathematical optimisations

Twelve candidates, each required to leave every byte of the picture, the mesh
and the draw order unchanged, to keep the old implementation as the reference
in tests, and to improve a measured number by at least 1% or be reverted. This
page says what shipped, what was already there, what was reverted and why, and
what is deferred.

The numbers below are from an optimised (`--profile fast`) test binary on the
development machine, not from the Mac this phase targets: the game needs macOS
and prepared 26.3 resources to run, and neither is available to the phase's
author. They are per section, so they say how much work an item removes;
whether that is 1% of a frame is what `HORIZON_PROFILE=1` answers on the Mac.

## Switches

| Variable | Effect |
|---|---|
| `HORIZON_NO_MATH_9=1` | Item 9 off: a resort is always a full stable sort. |
| `HORIZON_NO_MATH_12=1` | Item 12 off: buried sections are meshed like any other. |
| `HORIZON_VERIFY_MATH=1` | Runs each item's reference beside it on its first 2,000 runs and logs `MISMATCH <item> <details>` on any difference. |

The switches are read once, at the first question. Off (the default), each
question is one relaxed load of a `OnceLock`, and no reference code runs.

`HORIZON_VERIFY_MATH=1` is the check to run on real data: start the game, fly
around a normal world and read the log for `MISMATCH`. A clean log means the
fast paths agreed with their references on the first 2,000 buried-section
decisions and the first 2,000 resorts (each item has its own budget). It pays
for the reference's work on those, so it is for a short diagnostic run, not for
playing.

## Shipped

### Item 9: insertion sort of a section's translucent quads

The translucent order is a stable sort by descending squared distance with mesh
order as the tie-break. Each section's `SortState` now keeps its own previous
order, recomputes the keys, and repairs the order with an insertion sort; the
pair comparison is written as an explicit total order (farther first, then
lower mesh index), so a repair from any starting permutation equals a fresh
sort — including new ties between quads whose old distances differed, which a
"stable sort of the old order" argument alone would get wrong. (`Sorter` stays
the renderer's shared scratch, the indices of one sort; an order can only be
cached with the section it belongs to.) A section sorted for the first time, or
one whose order moved more than a quarter of the way round (a teleport, a new
view), takes the full sort; both give that same order, so which one runs never
changes the result.

Measured (`gfx::translucency::tests::benchmark_insertion_sort_against_the_full_sort`,
1,000-step camera walk, 2,000 sorts per sample): the development machine is
shared and noisy, and the same binary varies several-fold between runs, so
these are ranges across runs rather than one sample.

| Quads | Repair | Full sort |
|---|---|---|
| 64 | 0.3–3.3 µs | 1.0–5.0 µs |
| 256 | 1.2–2.2 µs | 4.5–12.5 µs |
| 1,024 | 5.1–13.3 µs | 21–41 µs |

At 256 and 1,024 quads the repair is consistently about a third of the full
sort; at 64 quads the two are often inside the noise of each other. A sort runs
only when a section's viewpoint changes (a block crossing); the renderer
resorts every section within two of the camera each frame plus a rotating
eighth of the rest (at least 15), so the end-to-end saving is a fraction of a
millisecond. This phase's bar is 1% of a frame, which
needs the game on the target Mac: `HORIZON_NO_MATH_9=1` makes every sort a full
sort, so one profiled run with and one without answers it. If the difference is
under 1%, this item should go too — it is kept because it is exact, proven and
cheap to A/B, not because its frame share has been measured.

### Item 12: uniform buried sections

A section draws nothing when every block in it is a plain culled cube — each of
its six occlusion faces is the full block, it has no block entity, no emission
and no fluid, and the active resource set's model has a cull face on every quad
— and every cell of its six facing neighbour layers is a full face too. Then
every face between two blocks is culled, there is no open cell (so no visible
face and a zero VisGraph), and there is no block entity, fluid or light to
record. `Mesher::buried_section` checks exactly that and returns an empty mesh
without filling the padded buffer, building the lighting rows or walking the
blocks. Mixed sections qualify as long as every state in them does (stone with
ore, several deepslate variants), which is what most underground sections are;
one glowstone or a chest falls through to the full mesher.

The section's palette answers the block check without reading its 4,096 cells
(the global palette, where the stored ids are the states, is read cell by cell),
and each neighbour layer is 256 lookups (one, if that section is uniform).
Neighbour layers are resolved through `Chunk::section_at`, the same lookup
`Padded::fill` uses, so the decision and the fill cannot disagree: a missing
neighbour column is no obstacle (the padded buffer continues this column's edge
column, and this section's own blocks are buried cubes), while a column end
reads air and declines. A pack model with an unculled quad makes
`ModelCatalog::plain_culled_cube` false and turns the whole shortcut off.

Measured: 26 µs of section plumbing per buried section
(`mesher::math_tests::benchmark_section_plumbing`: padded fill, solid rows, row
masks — 26.2 µs solid, 22.5 µs for a surface section), *plus* the whole
per-block and per-face mesh work it would have done and the GPU upload and
compile of an empty mesh that is never drawn. A column has about 7–8 sections
fully buried under a typical surface, and a render distance 12 view has hundreds
of them; the meshing workers also see one every time a light change dirties one,
which is what makes editing and flying fast.

Proof, with prepared 26.3 resources
(`mesher::reuse_tests::buried_sections_draw_nothing_and_keep_their_lights`):
a stone section between stone sections returns an empty mesh with no lights,
no block entities and no visible face from the shortcut *and* from the full
path; stone with one coal ore is still taken, with the same empty mesh; one
hole in a facing layer or air above makes the shortcut decline and the face is
drawn; and a glowstone sealed in the stone draws no face but still records its
light entry.

## Reverted: item 3, set-bit rows in the mesher

The candidate was to build one `u16` per 16-block row of non-air blocks and walk
only the bits that are not fully surrounded. It removes work — 4096 cell tests
become one per row plus one per candidate — but two things stopped it.

First, the gain did not reproduce. Timing the same binary repeatedly gave
rows-on and rows-off within a few microseconds of each other in both directions
(surface: 26.1/28.6, 26.4/25.5, 32.8/32.9, 26.0/25.2, 31.2/27.5, 32.6/31.9 µs;
sparse similar), so the honest reading is "inside the noise", not the 2.5–4% a
single run suggested. Under this phase's own rule that is a revert.

Second, and worse, the skip was not exact. The mesher records a block's block
entity and its light emission *before* it tests whether the block is fully
surrounded: an enclosed glowstone, redstone lamp or chest in stone draws no face
but still lights the room and still needs its block-entity renderer. Skipping
hidden cells dropped those entries. The rule for this phase is "if a single
difference appears, drop the item", so it is dropped rather than special-cased;
`buried_sections_draw_nothing_and_keep_their_lights` now pins the encased-light
behaviour down for any future attempt.

## Already in the tree

These were already written this way before the phase; changing them again would
only add risk.

- **Item 1, packed section index.** `chunk::index` is `(y & 15) << 8 | (z & 15)
  << 4 | (x & 15)`; the padded buffer's `pi` is the same with the border
  constant `B`, and `step_index` folds a neighbour step into one constant
  offset, so lighting samples never multiply or take a remainder.
  `mesher::reuse_tests::padded_steps_match_coordinate_lookup_through_the_border`
  checks every cell and the full two-block halo, negative coordinates
  included, against coordinate lookup. Nothing in the mesher divides by 16:
  section indexes come from `>> 4` on world coordinates that can be negative,
  and `& 15` masks the local ones (floor semantics, not truncation).
- **Item 5, integer face-direction culling.** `mesher::sides` buckets every
  solid quad by its axis and facing and records, per bucket, the plane it lies
  in; a bucket draws only when the eye is on its side of that plane less
  `MARGIN`. The renderer draws a section through `Sides`, so the test is one
  comparison per bucket against the eye, not a dot product per face.
- **Item 7, AABB against the frustum.** `Frustum::intersects` tests one corner
  per plane: the corner the plane's own signs point at
  (`if p.x >= 0.0 { max.x } else { min.x }`), which is the farthest corner
  along the plane normal, and rejects on the first plane that excludes it. No
  eight-corner loop, no `abs(n)` table needed. `gfx::gpu_culling` goes further
  and does the same test in integers, with a derived margin that keeps every
  box the float test would keep (`rounded_box`, `tables`).

## Rejected, and why

- **Item 2, binary face detection per row.** A row of "solid" bits cannot decide
  the mesher's face set: a face exists when a state's model has a quad with no
  cull face (plants, decals), when `FaceVisibility::should_render_face` allows
  it for this pair of states, and under leaf-culling modes and connected
  textures. The safe subset — cells with no possible face at all — is the
  `hidden` mask the mesher already had, and item 3 was the (reverted) way to use
  it. A six-direction exposed-face mask would have to reproduce per-state models
  and per-pair visibility to be exact, which is a second mesher.
- **Item 4, lookup table for ambient occlusion.** The AO value is the sum of
  four `getShadeBrightness` floats (0.2 or 1.0) plus a smooth-light blend of
  16-step light coordinates weighted by face-shape factors. It is not a function
  of eight bits: there is no 8-bit case table. The only table available is the
  16 patterns of two shade values, and indexing it (four compares) costs more
  than the three adds it replaces. No code.
- **Item 6, squared distances.** The terrain path has no `sqrt`: `Resident`
  already keeps `distance` as `xz² + dy²` and sorts on its bits. The remaining
  square roots are in particles, weather and HUD, each a handful of objects per
  frame, and replacing them can move a boundary case (a float root against a
  radius) for no measurable gain. Left alone.
- **Item 10, cached frustum lists with a validity bound.** Making the bounds
  conservative means expanding the frustum by the translation and rotation
  margins, which changes the projection input, and every extra section in the
  list is a real draw on an HD 4000 where fill rate, not the CPU walk, is the
  limit. It needs the Mac to measure safely; deferred rather than guessed.
- **Item 11, precomputed chunk visit order.** `Resident::visible` sorts by
  `(distance, key)` and that one list also orders the translucent passes
  (`draw_sections` keeps the list's order, back to front). Replacing it with a
  fixed offset order would change translucency blending, so it is not
  image-identical, and the front-to-back order is what gives the integrated GPU
  its early-Z rejection. Rejected.

## Deferred: item 8, border-hash remesh pruning

The dependency shell is known and narrow: the padded buffer (blocks and light
over a two-block halo, built from the 3×3 chunk region), the biome data the
tints blend, and the mesh settings. A hash of those after `Padded::fill` costs
about 5 µs and is exact by construction, so a neighbour section whose shell did
not change could skip its whole remesh (most of the sections `World::set`
dirties are neighbours that only pay for a border).

It is not shipped because the skip needs a residency handshake: if the section
has no uploaded mesh at that moment (it was evicted, or its column was
reloaded), skipping leaves a hole in the world until something else dirties it.
The mesh pool has no view of the renderer's section map, and a wrong skip is
invisible until a player flies into it. The safe shape — the worker returns
"unchanged" with its hash, the upload path drops the result only when it holds a
section with the same hash, and re-queues a forced mesh otherwise — crosses
streaming and `gfx`, which needs a run of the game to validate. That is the
first item for a follow-up phase.

## Verification

- `cargo test -p horizon-client-render --lib`: 1,667 passed, 57 ignored.
- `buried_sections_draw_nothing_and_keep_their_lights` needs prepared 26.3
  resources, so it is ignored by default and no workflow runs this crate's
  tests; run it on a machine with `.local/horizon-client/26.3` (or
  `HORIZON_MESH_TEST_RESOURCES`) before trusting item 12 on a new resource set.
  Its cases are hand-written (stone between stone, one ore, a sealed glowstone,
  air above), not random worlds.
- Item 9's order equality is checked over fixed-seed random camera walks: 400
  frames at eight quad counts, grid centres for exact ties, jumps and long
  straight runs, against the untouched stable sort.
- `HORIZON_DUMP_FRAME` does not exist in this tree: there is no frame-hash
  golden. Identity is established the stronger way the phase asks for —
  byte-for-byte mesh equality against the untouched reference and index-list
  equality against the full sort — over the cases above.
