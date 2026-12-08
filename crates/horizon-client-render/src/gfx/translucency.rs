//! Vanilla 26.3 MeshData.SortState / VertexSorting.byDistance.
//! Keep vertex order intact; only the quad indices change as the camera moves.
//!
//! Vanilla sorts a section's translucent quads back to front with a stable
//! merge sort. Item 9 keeps each section's previous order (`SortState::order`)
//! and repairs it with an insertion sort: the camera moves a fraction of a
//! block per frame, so nearly all pairs keep their order and the repair costs
//! about `n` comparisons. The pair comparison is a total order — farther
//! first, then lower mesh index — which is exactly what the stable sort by
//! descending squared distance gives from mesh order, so a repaired order is
//! the one a fresh sort produces whatever it started from (new ties included).
//! A section sorted for the first time, or one whose order moved more than a
//! quarter of the way round (a teleport, a new view), takes the full sort;
//! `HORIZON_NO_MATH_9=1` makes every sort a full sort for an A/B run.
//!
//! `Sorter` is the renderer's shared scratch: the indices one call produces,
//! reused by every section in turn. The order itself must stay with the
//! section, which is why it lives in `SortState`.
use crate::mathopt;

/// MeshData.decodeQuadCentroids uses the opposite corners, not all four vertices.
pub fn quad_center(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| (a[i] + b[i]) / 2.0)
}

/// The sort key: the squared distance from the camera, exactly as vanilla's
/// `VertexSorting.byDistance` compares it.
#[inline]
fn key(center: [f32; 3], camera: [f32; 3]) -> f32 {
    let [x, y, z] = std::array::from_fn(|j| camera[j] - center[j]);
    x * x + y * y + z * z
}

/// The order before `a`: farther first, and quads at the same distance in mesh
/// order. That is exactly what a stable sort by descending key gives (mesh
/// order is the input's order), and making it an explicit total order is what
/// lets a repaired order equal a fresh sort even when new ties appear.
#[inline]
fn before(a: &(u32, f32), b: &(u32, f32)) -> bool {
    b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)).is_lt()
}

/// The renderer's shared sort scratch: the indices of one sort.
#[derive(Default)]
pub struct Sorter {
    indices: Vec<u32>,
    /// The reference full sort's result, for `HORIZON_VERIFY_MATH`.
    reference: Vec<(u32, f32)>,
}

impl Sorter {
    /// Sorts `order` (a section's translucent quads: mesh index and key, in
    /// whatever order it was last left) for `camera`, updating its keys, and
    /// returns the quad indices to draw. `centers` is the section's quads in
    /// mesh order; `order` empty is a section sorted for the first time.
    pub fn sort(
        &mut self,
        order: &mut Vec<(u32, f32)>,
        centers: &[[f32; 3]],
        camera: [f32; 3],
    ) -> &[u32] {
        if order.len() != centers.len() {
            order.clear();
            order.extend(
                centers
                    .iter()
                    .enumerate()
                    .map(|(i, c)| (i as u32, key(*c, camera))),
            );
            self.full_sort(order);
        } else {
            // `order` is in the sorted order, not mesh order: each slot keeps
            // its own quad's index and takes that quad's new distance.
            for slot in order.iter_mut() {
                slot.1 = key(centers[slot.0 as usize], camera);
            }
            if !mathopt::enabled(mathopt::SORT) || self.moved_a_lot(order) {
                self.full_sort(order);
            } else {
                self.repair(order);
            }
        }
        if mathopt::verify_section(mathopt::SORT) {
            self.reference.clear();
            self.reference.extend_from_slice(order);
            self.reference
                .sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
            if let Some(at) = (0..order.len()).find(|&i| self.reference[i].0 != order[i].0) {
                crate::math_mismatch!(
                    mathopt::SORT,
                    "quad {at}: insertion sort {:?}, full sort {:?}",
                    order[at].0,
                    self.reference[at].0
                );
            }
        }
        self.indices.clear();
        for &(quad, _) in &*order {
            let v = quad * 4;
            self.indices.extend([v, v + 1, v + 2, v + 2, v + 3, v]);
        }
        &self.indices
    }

    /// VertexSorting uses a stable merge sort, preserving mesh order for ties;
    /// `before` is that order written as a comparator.
    fn full_sort(&self, order: &mut [(u32, f32)]) {
        order.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    }

    /// Whether more than a quarter of the adjacent pairs are out of order:
    /// the order changed wholesale (a new view, a teleport), where repairing
    /// would cost more than sorting.
    fn moved_a_lot(&self, order: &[(u32, f32)]) -> bool {
        let displaced = order
            .windows(2)
            .filter(|pair| before(&pair[1], &pair[0]))
            .count();
        displaced > order.len() / 4
    }

    /// Insertion sort by [`before`]: a total order, so the result is the one
    /// a fresh sort gives from any starting permutation.
    fn repair(&self, order: &mut [(u32, f32)]) {
        for i in 1..order.len() {
            let item = order[i];
            let mut j = i;
            while j > 0 && before(&item, &order[j - 1]) {
                order[j] = order[j - 1];
                j -= 1;
            }
            order[j] = item;
        }
    }
}

pub struct SortState {
    centers: Vec<[f32; 3]>,
    /// This section's quads in the last order handed out: mesh index and its
    /// key at the last sort, which the next sort updates in place.
    order: Vec<(u32, f32)>,
    last: Option<([i32; 3], [i32; 3])>,
}

impl SortState {
    pub fn new(centers: Vec<[f32; 3]>) -> Self {
        Self {
            centers,
            order: Vec::new(),
            last: None,
        }
    }

    pub fn is_sorted(&self) -> bool {
        self.last.is_some()
    }

    /// Large tiles cannot use the section viewpoint shortcut: the camera may
    /// cross a quad's plane while remaining on the same side of the first 16³.
    pub fn update_lod<'a>(
        &mut self,
        camera: [f64; 3],
        origin: [i32; 3],
        sorter: &'a mut Sorter,
    ) -> Option<&'a [u32]> {
        let block = camera.map(|v| v.floor() as i32);
        if self.last.is_some_and(|(last, _)| last == block) {
            return None;
        }
        self.last = Some((block, [0; 3]));
        Some(sorter.sort(
            &mut self.order,
            &self.centers,
            std::array::from_fn(|i| (camera[i] - f64::from(origin[i])) as f32),
        ))
    }

    /// TranslucencyPointOfView and ResortTransparencyTask: diagonal views keep
    /// their ordering until the point of view changes; aligned views also
    /// resort on crossing a block boundary. Sub-block movement needs no upload.
    pub fn update<'a>(
        &mut self,
        camera: [f64; 3],
        origin: [i32; 3],
        sorter: &'a mut Sorter,
    ) -> Option<&'a [u32]> {
        let block = camera.map(|v| v.floor() as i32);
        let pov = std::array::from_fn(|i| ((block[i] >> 4) - (origin[i] >> 4)).clamp(-1, 1));
        if let Some((last_block, last_pov)) = self.last
            && last_pov == pov
            && (last_block == block || !pov.contains(&0))
        {
            return None;
        }
        self.last = Some((block, pov));
        Some(sorter.sort(
            &mut self.order,
            &self.centers,
            std::array::from_fn(|i| (camera[i] - f64::from(origin[i])) as f32),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fixed-seed xorshift: the same path on every machine and run.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn f32(&mut self, range: f32) -> f32 {
            (self.next() % 1_000_000) as f32 / 1_000_000.0 * range
        }
    }

    /// The reference: the sort the renderer had before item 9, literally — a
    /// fresh list in mesh order, stable-sorted by descending distance — on its
    /// own copy, producing the same index list `Sorter::sort` does.
    fn full_sort(centers: &[[f32; 3]], camera: [f32; 3]) -> Vec<u32> {
        let mut order: Vec<(u32, f32)> = centers
            .iter()
            .enumerate()
            .map(|(i, c)| (i as u32, key(*c, camera)))
            .collect();
        order.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut indices = Vec::with_capacity(centers.len() * 6);
        for (quad, _) in order {
            let v = quad * 4;
            indices.extend([v, v + 1, v + 2, v + 2, v + 3, v]);
        }
        indices
    }

    #[test]
    fn equal_distances_keep_mesh_order_and_triangle_winding() {
        let mut sorter = Sorter::default();
        let mut order = Vec::new();
        assert_eq!(
            sorter.sort(
                &mut order,
                &[[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [4.0, 0.0, 0.0]],
                [0.0; 3]
            ),
            &[8, 9, 10, 10, 11, 8, 0, 1, 2, 2, 3, 0, 4, 5, 6, 6, 7, 4]
        );
        assert!(sorter.sort(&mut order, &[], [0.0; 3]).is_empty());
    }

    #[test]
    fn movement_reverses_faces_without_moving_vertices() {
        let centers = [[0.5, 0.5, 0.0], [0.5, 0.5, 1.0]];
        let mut sorter = Sorter::default();
        let mut order = Vec::new();
        assert_eq!(sorter.sort(&mut order, &centers, [0.5, 0.5, -2.0])[0], 4);
        assert_eq!(sorter.sort(&mut order, &centers, [0.5, 0.5, 3.0])[0], 0);
    }

    #[test]
    fn a_new_mesh_starts_from_its_own_order() {
        // A section's order belongs to that section: a second mesh starts
        // with an empty order and must not inherit the first one's indices.
        let mut sorter = Sorter::default();
        let mut first = Vec::new();
        sorter.sort(&mut first, &[[0.0; 3]; 4], [1.0; 3]);
        let mut second = Vec::new();
        let got = sorter.sort(
            &mut second,
            &[[4.0, 0.0, 0.0], [0.0; 3], [3.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
            [0.0; 3],
        );
        assert_eq!(
            got,
            &[
                0, 1, 2, 2, 3, 0, 8, 9, 10, 10, 11, 8, 12, 13, 14, 14, 15, 12, 4, 5, 6, 6, 7, 4
            ]
        );
    }

    #[test]
    fn a_short_mesh_after_a_long_one_rebuilds() {
        let mut sorter = Sorter::default();
        let mut order = Vec::new();
        sorter.sort(&mut order, &[[1.0; 3]; 40], [0.0; 3]);
        assert_eq!(sorter.sort(&mut order, &centers(2), [0.0; 3]).len(), 12);
    }

    fn centers(n: usize) -> Vec<[f32; 3]> {
        (0..n)
            .map(|i| {
                let f = i as f32;
                [f * 0.25 % 7.0, f * 0.5 % 5.0, f * 0.75 % 9.0]
            })
            .collect()
    }

    #[test]
    fn the_repaired_order_is_the_full_sort_on_every_frame() {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        for n in [0, 1, 2, 3, 5, 17, 64, 300] {
            // Grid centres make many exact ties: the tie rule must match too.
            let mut centers: Vec<[f32; 3]> = (0..n)
                .map(|i| {
                    let i = i as f32;
                    [i % 5.0, (i * 3.0) % 4.0, (i * 7.0) % 6.0]
                })
                .collect();
            for (i, c) in centers.iter_mut().enumerate() {
                // A few off-grid centres, so the order is not all ties.
                if i % 3 == 0 {
                    *c = [c[0] + 0.125, c[1] - 0.0625, c[2] + 0.25];
                }
            }
            let mut sorter = Sorter::default();
            let mut order = Vec::new();
            let mut camera = [0.5f32, 1.5, 2.5];
            for frame in 0..400 {
                let got = sorter.sort(&mut order, &centers, camera).to_vec();
                let want = full_sort(&centers, camera);
                assert_eq!(got, want, "n {n} frame {frame} camera {camera:?}");
                // A walk that crosses many quads' planes, then a jump, then a
                // long straight run (mostly ordered pairs).
                camera[0] += rng.f32(0.5) - 0.25;
                camera[1] += rng.f32(0.2) - 0.1;
                camera[2] += if frame % 97 == 0 {
                    40.0
                } else {
                    rng.f32(0.1) - 0.05
                };
            }
        }
    }

    #[test]
    fn a_huge_jump_takes_the_full_sort_and_still_matches() {
        let centers = centers(200);
        let mut sorter = Sorter::default();
        let mut order = Vec::new();
        sorter.sort(&mut order, &centers, [0.0; 3]);
        for camera in [[1e6, -1e6, 1e6], [0.0; 3], [-1e6, 1e6, -1e6]] {
            assert_eq!(
                sorter.sort(&mut order, &centers, camera),
                full_sort(&centers, camera)
            );
        }
    }

    #[test]
    fn cached_viewpoint_handles_negative_and_large_coordinates() {
        let origin = [-30_000_000, -64, 30_000_000];
        let mut state = SortState::new(vec![[0.5; 3]]);
        let mut sorter = Sorter::default();
        let camera = [-29_999_999.5, -63.5, 30_000_000.5];
        assert!(state.update(camera, origin, &mut sorter).is_some());
        assert!(state.update(camera, origin, &mut sorter).is_none());
        assert!(
            state
                .update([-29_999_999.1, -63.1, 30_000_000.9], origin, &mut sorter)
                .is_none()
        );
        assert!(
            state
                .update([-29_999_998.9, -63.1, 30_000_000.9], origin, &mut sorter)
                .is_some()
        );
    }

    #[test]
    fn large_tiles_resort_inside_the_same_section_viewpoint() {
        let mut state = SortState::new(vec![[32.0, 0.0, 0.0], [96.0, 0.0, 0.0]]);
        let mut sorter = Sorter::default();
        assert_eq!(
            state
                .update_lod([48.0, 20.0, 20.0], [0; 3], &mut sorter)
                .unwrap()[0],
            4
        );
        assert!(
            state
                .update_lod([48.5, 20.0, 20.0], [0; 3], &mut sorter)
                .is_none()
        );
        // Both views have positive x/y/z signs relative to the first section,
        // so the section-sized shortcut would incorrectly keep the old order.
        assert_eq!(
            state
                .update_lod([80.0, 20.0, 20.0], [0; 3], &mut sorter)
                .unwrap()[0],
            0
        );
    }

    /// An opt-in timing of the repair against the full sort on one section's
    /// quad list, at the camera steps a walking player makes. Prints one JSON
    /// line per sample, like `mesher::benchmark_padded_reuse`.
    #[test]
    #[ignore = "opt-in microbenchmark; run with --nocapture --test-threads=1"]
    fn benchmark_insertion_sort_against_the_full_sort() {
        let mut rng = Rng(0x2545_F491_4F6C_DD1D);
        for n in [64usize, 256, 1024] {
            let centers: Vec<[f32; 3]> = (0..n)
                .map(|_| [rng.f32(16.0), rng.f32(16.0), rng.f32(16.0)])
                .collect();
            for sample in 0..9 {
                let camera = [sample as f32 * 0.05, 8.0, sample as f32 * 0.03];
                let start = std::time::Instant::now();
                let mut sorter = Sorter::default();
                let mut order = Vec::new();
                for k in 0..2000 {
                    let camera = [camera[0] + k as f32 * 0.004, camera[1], camera[2]];
                    std::hint::black_box(sorter.sort(
                        &mut order,
                        std::hint::black_box(&centers),
                        camera,
                    ));
                }
                let repair = start.elapsed().as_secs_f64() * 1e6 / 2000.0;
                let start = std::time::Instant::now();
                for k in 0..2000 {
                    let camera = [camera[0] + k as f32 * 0.004, camera[1], camera[2]];
                    std::hint::black_box(full_sort(std::hint::black_box(&centers), camera));
                }
                let full = start.elapsed().as_secs_f64() * 1e6 / 2000.0;
                println!(
                    "{{\"quads\":{n},\"sample\":{sample},\"repair_us\":{repair:.3},\"full_us\":{full:.3}}}"
                );
            }
        }
    }
}
