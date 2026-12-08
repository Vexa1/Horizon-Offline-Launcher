# Phase 4b: exact mathematical optimisations

Twelve candidate items, each required to leave every byte of the picture, the
mesh and the draw order unchanged, to keep the old implementation as the
reference in tests, and to improve a measured number by at least 1% or be
reverted. This page says what shipped, what was already there, what was
rejected, and what is deferred.

The measured numbers below are from an optimised (`--profile fast`) test
binary on the development machine, not from the Mac this phase targets: the
game needs macOS and prepared 26.3 resources to run, and neither is available
here. They are per section, so they say how much work an item removes; whether
that is 1% of a frame is what `HORIZON_PROFILE=1` answers on the Mac.

## Switches

| Variable | Effect |
|---|---|
| `HORIZON_NO_MATH_3=1` | Item 3 off: the mesher walks every cell of every row again. |
| `HORIZON_NO_MATH_9=1` | Item 9 off: a resort is always a full stable sort. |
| `HORIZON_NO_MATH_12=1` | Item 12 off: buried sections are meshed like any other. |
| `HORIZON_VERIFY_MATH=1` | Runs each item's reference beside it on the first 2,000 meshes and sorts and logs `MISMATCH <item> <details>` on any difference. |

The switches are read once, at the first question. Off (the default), asking
is one relaxed load of a `OnceLock` per section or sort, and the reference code
does not run.

`HORIZON_VERIFY_MATH=1` is the check to run on real data: start the game, fly
around a normal world and read the log for `MISMATCH`. A clean log means the
fast paths agreed with their references on the first 2,000 sections and sorts
the process made. It costs the reference's work for exactly those, so it is
for a short diagnostic run, not for playing.

## Shipped

### Item 3: set-bit rows in the mesher

`mesher::non_air_rows` builds one `u16` per 16-block row (`y << 4 | z`, bit
`x`) from the section already unpacked for the padded buffer, and the mesher's
cell loop visits only `non_air & !hidden` with `trailing_zeros`, lowest bit
first. That is the same set of cells in the same ascending order the old
`for x in 0..16` visited, and the loop body is unchanged: an air or hidden
cell still `continue`s, it is just never reached. The reference (every cell of
every row) is one flag away and is what `HORIZON_VERIFY_MATH=1` runs.

Measured per section (`mesher::math_tests::benchmark_rows_and_buried_plumbing`,
optimised test binary, 2,000 iterations):

| Section | Every cell | Set bits | Saved |
|---|---|---|---|
| all-hidden (4,096 solids) | 35.6 µs | 25.6 µs | 28% |
| half air (512 cells) | 26.6 µs | 25.5 µs | 4.1% |
| sparse (200 cells) | 25.9 µs | 25.3 µs | 2.5% |

These are the plumbing costs (padded fill, solid rows, row masks, the walk),
which are the part the change touches. The fully-hidden case is now item 12's
job; the useful cases are the 2.5–4% ones. Costs one `u16` per row (512 bytes
per worker) and about 1 µs per section to build the masks.

### Item 9: insertion sort of a section's translucent quads

The translucent order is a stable sort by descending squared distance with
mesh order as the tie-break. Each section's `SortState` now keeps its own
previous order, recomputes the keys, and repairs the order with an insertion
sort; the pair comparison is written as an explicit total order (farther
first, then lower mesh index), so a repair from any starting permutation
equals a fresh sort — including new ties between quads whose old distances
differed, which a "stable sort of the old order" argument alone would get
wrong. (`Sorter` stays the renderer's shared scratch, the indices of one sort;
an order can only be cached with the section it belongs to.) A first `SortState` (a new mesh) and a
displacement of more than a quarter of the adjacent pairs (a teleport, a new
view) take the full sort. Both are the same total order, so which one runs
never changes the result.

Measured (`gfx::translucency::tests::benchmark_insertion_sort_against_the_full_sort`,
1,000-step camera walk, 2,000 sorts per sample, best/worst of nine):

| Quads | Repair | Full sort | Ratio |
|---|---|---|---|
| 64 | 0.31 µs | 1.04 µs | 3.4× |
| 256 | 1.2–1.5 µs | 4.4–9.0 µs | 3–4× |
| 1,024 | 5.1–5.3 µs | 21.4–21.7 µs | 4× |

A sort runs only when a section's viewpoint changes (a block crossing), so the
frame's saving is this times the number of sections that resort: about 20
sections at 256 quads is 60 µs a frame, under 1% at 60 fps; a world of large
water sections saves more.

### Item 12: uniform buried sections

A section whose every block is a plain culled cube — each of its six occlusion
faces is the full block, it has no block entity, no emission and no fluid, and
the active resource set's model has a cull face on every quad — draws nothing
when its six face neighbours are full faces too. `Mesher::uniform_buried`
checks exactly that, as whole uniform sections (the common shape underground),
and returns an empty mesh without filling the padded buffer, lighting rows or
walking the blocks. A missing neighbour column is no obstacle: the padded
buffer continues this column's edge, which is the same opaque state. A pack
model with an unculled quad makes `ModelCatalog::plain_culled_cube` false and
turns the whole shortcut off.

Measured: 26 µs of plumbing per buried section, *plus* the whole per-block and
per-face mesh work it would have done and the GPU upload and compile of an
empty mesh that is never drawn. A render distance 12 column has about 20 such
sections below the surface; the meshing workers also see one every time a
light change dirties one, which is what makes editing and flying fast.

Proof: `mesher::reuse_tests::set_bit_rows_and_buried_sections_match_the_reference_mesher`
(resources required, ignored here) meshes a stone section surrounded by stone
with the full path and asserts it is empty, then opens one side and asserts it
is not.

## Already in the tree

These were already written this way before the phase; changing them again
would only add risk.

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

- **Item 2, binary face detection per row.** A row of "solid" bits cannot
  decide the mesher's face set: a face exists when a state's model has a quad
  with no cull face (plants, decals), when `FaceVisibility::should_render_face`
  allows it for this pair of states, and under leaf-culling modes and connected
  textures. The safe subset — cells with no possible face at all — is exactly
  the `hidden` mask the mesher already had, and item 3 is the part that turns
  it into skipped cells. A six-direction exposed-face mask would have to
  reproduce per-state models and per-pair visibility to be exact, which is a
  second mesher. Measured as not worth it.
- **Item 4, lookup table for ambient occlusion.** The AO value is the sum of
  four `getShadeBrightness` floats (0.2 or 1.0) plus a smooth-light blend of
  16-step light coordinates weighted by face-shape factors. It is not a
  function of eight bits: there is no 8-bit case table. The only table
  available is the 16 patterns of two shade values, and indexing it (four
  compares) costs more than the three adds it replaces. No code.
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
  image-identical, and the front-to-back order is what gives the integrated
  GPU its early-Z rejection. Rejected.

## Deferred: item 8, border-hash remesh pruning

The dependency shell is known and narrow: the padded buffer (blocks and light
over a two-block halo, built from the 3×3 chunk region), the biome data the
tints blend, and the mesh settings. A hash of those after `Padded::fill` costs
about 5 µs and is exact by construction, so a neighbour section whose shell did
not change could skip its whole remesh (most of the sections `World::set`
dirties are neighbours that only pay for a border).

It is not shipped because the skip needs a residency handshake: if the section
has no uploaded mesh at that moment (it was evicted, or its column was
reloaded), skipping leaves a hole in the world until something else dirties
it. The mesh pool has no view of the renderer's section map, and a wrong skip
is invisible until a player flies into it. The safe shape — worker returns
"unchanged" with its hash, the upload path drops the result only when it holds
a section with the same hash, and re-queues a forced mesh otherwise — crosses
streaming and `gfx`, which needs a run of the game to validate. That is the
first item for a follow-up phase.

## Verification

- `cargo test -p horizon-client-render --lib`: 1,670 passed, 57 ignored.
- The two reference tests that need prepared 26.3 resources are ignored here
  and run in CI or on a machine with `.local/horizon-client/26.3`.
- `HORIZON_DUMP_FRAME` does not exist in this tree: there is no frame-hash
  golden. Identity is established the stronger way this phase asks for —
  byte-for-byte mesh equality against the untouched reference, and index-list
  equality against the full sort, over fixed-seed random inputs and the
  hand-written edge cases (empty, all solid, borders, world limits).
