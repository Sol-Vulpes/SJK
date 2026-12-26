//! Refine crowded candidate lists without changing the shared importance field.
//! A child excludes only sources with zero support or importance below a
//! conservative minimum throughout that child. Source summation order survives.
//! The children's lists are found on several threads and stored by one in the order of
//! the cells, so the table is the one a single thread makes.
use super::{LampSet, selection};
use glam::{IVec3, Vec3};
use std::sync::atomic::{AtomicUsize, Ordering};
#[path = "lamp_grid_lists.rs"]
mod lists;

const CROWDED: usize = 64;
const MAX_CELLS: usize = 4 * 1024 * 1024;
const MAX_REFERENCES: usize = 64 * 1024 * 1024;
pub(super) const BRANCH: u32 = 1 << 31;

pub(super) fn apply(set: &mut LampSet) {
    apply_with_lists(
        set,
        std::env::var("SJK_LAMP_LIST_DEDUP").as_deref() != Ok("0"),
    );
}
fn apply_with_lists(set: &mut LampSet, deduplicate: bool) {
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .saturating_sub(1)
        .clamp(1, 8);
    apply_on(set, deduplicate, workers);
}

/// A crowded cell: its place in the root table and its list.
#[derive(Clone, Copy)]
struct Crowded<'a> {
    index: usize,
    source: &'a [u32],
}

/// The lists of a crowded cell's children, one after the other, each with its place among
/// them and its hash ([`lists::Lists::hash`]).
struct Split {
    ids: Vec<u32>,
    children: Vec<([u32; 2], u64)>,
}

fn apply_on(set: &mut LampSet, deduplicate: bool, workers: usize) {
    let counts = IVec3::from_array(set.counts.map(|v| v as i32));
    let roots = set
        .counts
        .into_iter()
        .map(|v| v as usize)
        .product::<usize>();
    if roots == 0
        || set.cells.len() != roots
        || set.thresholds.len()
            != set
                .counts
                .into_iter()
                .map(|v| v as usize + 1)
                .product::<usize>()
    {
        return;
    }
    if set.cells.iter().all(|entry| entry[1] as usize <= CROWDED) {
        return;
    }
    let side = if std::env::var("SJK_LAMP_REFINEMENT_SIDE").as_deref() == Ok("2") {
        2usize
    } else {
        4
    };
    let child_count = side * side * side;
    let old = std::mem::take(&mut set.cell_lamps);
    let mut cells = std::mem::take(&mut set.cells);

    let mut references = lists::Lists::new(old.len().min(MAX_REFERENCES), deduplicate);
    let mut order: Vec<_> = (0..roots).collect();
    order.sort_unstable_by_key(|&index| std::cmp::Reverse(cells[index][1]));
    let order: Vec<Crowded> = order
        .into_iter()
        .map(|index| {
            let [first, count] = cells[index];
            Crowded {
                index,
                source: &old[first as usize..(first + count) as usize],
            }
        })
        .collect();
    let crowded = order.partition_point(|cell| cell.source.len() > CROWDED);
    let mut remaining = old.len();
    let mut refined = 0;
    let set_ref = &*set;
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        // The splits come in any order and wait here for their turn. The channel holds the
        // threads back when storing falls behind.
        let (sender, receiver) = std::sync::mpsc::sync_channel::<(usize, Split)>(workers * 2);
        for _ in 0..workers.min(crowded) {
            let (sender, order, next) = (sender.clone(), &order, &next);
            scope.spawn(move || {
                loop {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&cell) = order[..crowded].get(at) else {
                        return;
                    };
                    if sender
                        .send((at, split(set_ref, counts, cell, side)))
                        .is_err()
                    {
                        return;
                    }
                }
            });
        }
        drop(sender);
        let mut early = std::collections::HashMap::new();
        for (at, &Crowded { index, source }) in order.iter().enumerate() {
            remaining -= source.len();
            let mut taken = None;
            if at < crowded {
                let split = loop {
                    if let Some(split) = early.remove(&at) {
                        break split;
                    }
                    let (done, split) = receiver.recv().expect("a lamp grid worker");
                    early.insert(done, split);
                };
                // Avoid increasing lookup/storage cost for lists that barely get shorter.
                // Reserve space for all remaining original lists before accepting a split.
                let accepted = split.ids.len() * 5 < source.len() * child_count * 4
                    && references.len()
                        + references.additional(&split.ids, &split.children)
                        + remaining
                        <= MAX_REFERENCES
                    && cells.len() + child_count <= MAX_CELLS;
                taken = accepted.then_some(split);
            }
            if let Some(split) = taken {
                let first_child = cells.len() as u32;
                cells[index] = [first_child, BRANCH | side as u32];
                for &([offset, count], hash) in &split.children {
                    let list = &split.ids[offset as usize..(offset + count) as usize];
                    cells.push([references.insert_hashed(list, hash), count]);
                }
                refined += 1;
            } else {
                cells[index] = [references.insert(source), source.len() as u32];
            }
        }
    });
    set.cells = cells;
    crate::log::progress(format_args!(
        "Refined lamp grid: {refined} crowded cells, {} -> {} references",
        old.len(),
        references.len()
    ));
    // A/B builds retain a second root table and original lists in the same buffer.
    // Switching one uniform offset then compares identical shaders and settled GI.

    set.cell_lamps = references.finish();
}

/// The lists of `cell`'s `side`³ children.
fn split(set: &LampSet, counts: IVec3, cell: Crowded, side: usize) -> Split {
    let index = cell.index as i32;
    let at = IVec3::new(
        index % counts.x,
        index / counts.x % counts.y,
        index / (counts.x * counts.y),
    );
    let lower = (at + set.origin).as_vec3() * set.cell;
    let spacing = set.cell / side as f32;
    let mut ids = Vec::new();
    let children = (0..side * side * side)
        .map(|child| {
            let c = Vec3::new(
                (child % side) as f32,
                (child / side % side) as f32,
                (child / (side * side)) as f32,
            );
            let low = lower + c * spacing;
            let guard = low.abs().max_element() * f32::EPSILON * 32. + 0.01;
            let support_low = low - guard;
            let support_size = spacing + guard * 2.;
            let minimum = child_minimum(set, at, c / side as f32, (c + 1.) / side as f32);
            let start = ids.len();
            for &id in cell.source {
                let lamp = &set.lamps[id as usize];
                if !super::grid::touches(lamp, support_low, support_size) {
                    continue;
                }
                let distance = lamp
                    .position
                    .distance_squared(lamp.position.clamp(support_low, support_low + support_size));
                let window = (1. - distance / (lamp.radius * lamp.radius)).max(0.);
                let upper =
                    selection::upper_bound(lamp, support_low, support_size) * window * window;
                // Roundoff margins cover the CPU bound and shader arithmetic.
                if upper * 1.00001 + 1e-12 >= minimum {
                    ids.push(id);
                }
            }
            let hash = lists::Lists::hash(&ids[start..]);
            ([start as u32, (ids.len() - start) as u32], hash)
        })
        .collect();
    Split { ids, children }
}

// A smooth trilinear field is monotone on each axis inside a parent cell, so its
// minimum in a rectangular child is attained at one of the child's eight corners.
fn child_minimum(set: &LampSet, at: IVec3, low: Vec3, high: Vec3) -> f32 {
    let dims = IVec3::from_array(set.counts.map(|v| v as i32 + 1));
    let mut nodes = [0.; 8];
    for (i, node) in nodes.iter_mut().enumerate() {
        let p = at + IVec3::new((i & 1) as i32, ((i >> 1) & 1) as i32, ((i >> 2) & 1) as i32);
        *node = set.thresholds[(p.x + (p.y + p.z * dims.y) * dims.x) as usize];
    }
    let mut minimum = f32::INFINITY;
    for corner in 0..8 {
        let t = Vec3::new(
            if corner & 1 == 0 { low.x } else { high.x },
            if corner & 2 == 0 { low.y } else { high.y },
            if corner & 4 == 0 { low.z } else { high.z },
        );
        let t = t * t * (Vec3::splat(3.) - 2. * t);
        let mut value = 0.;
        for (i, &node) in nodes.iter().enumerate() {
            let weight = if i & 1 == 0 { 1. - t.x } else { t.x };
            let weight = weight * if i & 2 == 0 { 1. - t.y } else { t.y };
            let weight = weight * if i & 4 == 0 { 1. - t.z } else { t.z };
            value += node * weight;
        }
        minimum = minimum.min(value);
    }
    minimum * 0.99999
}

#[cfg(test)]
mod tests {
    use super::super::{Fixture, Lamp, grid};
    use super::*;

    #[test]
    fn any_number_of_threads_makes_the_same_table() {
        // A crowd of lamps in one corner and a few far off.
        let lamps: Vec<Lamp> = (0..400u32)
            .map(|index| {
                let spread = if index % 10 == 0 { 40. } else { 3. };
                let at = [index * 7 % 97, index * 13 % 89, index * 29 % 83];
                Lamp {
                    position: Vec3::from_array(at.map(|v| v as f32)) * spread,
                    normal: Vec3::Z,
                    color: [1., 0.8, 0.6],
                    power: 200. + (index % 17) as f32 * 90.,
                    radius: 150. + (index % 11) as f32 * 40.,
                    axis_u: Vec3::X * 4.,
                    axis_v: Vec3::Y * 4.,
                    fixture: Fixture::None,
                }
            })
            .collect();
        let made = |workers| {
            let mut set = grid::unrefined(lamps.clone());
            apply_on(&mut set, true, workers);
            (set.cells, set.cell_lamps)
        };
        let one = made(1);
        assert!(one.0.iter().any(|cell| cell[1] & BRANCH != 0), "refined");
        for workers in [2, 8] {
            assert!(made(workers) == one, "{workers} threads");
        }
    }
}
