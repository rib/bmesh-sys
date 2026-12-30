//! Holds `bms_stable_qsort` to its rule: split at `n / 2`, sort the halves,
//! and merge them taking the left element when the comparison is `<= 0`.

use bmesh_sys::bms_stable_qsort;
use std::ffi::{c_int, c_void};

const MAX_COUNT: usize = 160;

/// An element of `WORDS` 32-bit words: its key, its index in the input, and
/// filler that must travel with them.
type Element<const WORDS: usize> = [u32; WORDS];

type Compare = unsafe extern "C" fn(*const c_void, *const c_void) -> c_int;

unsafe fn key_and_index(element: *const c_void) -> (u32, u32) {
    let words = element.cast::<u32>();
    unsafe { (*words, *words.add(1)) }
}

unsafe extern "C" fn ascending(a: *const c_void, b: *const c_void) -> c_int {
    let (a, b) = unsafe { (key_and_index(a).0, key_and_index(b).0) };
    a.cmp(&b) as c_int
}

/// Not an ordering: it never answers that the first element goes first.
unsafe extern "C" fn never_first(a: *const c_void, b: *const c_void) -> c_int {
    let (a, b) = unsafe { (key_and_index(a).0, key_and_index(b).0) };
    if a > b { 0 } else { 1 }
}

/// Not an ordering: each key goes before the next one of three, in a circle.
unsafe extern "C" fn circular(a: *const c_void, b: *const c_void) -> c_int {
    let (a, b) = unsafe { (key_and_index(a).0, key_and_index(b).0) };
    match (3 + b % 3 - a % 3) % 3 {
        0 => 0,
        1 => -1,
        _ => 1,
    }
}

/// Not an ordering: an arbitrary answer for each pair of elements.
unsafe extern "C" fn arbitrary(a: *const c_void, b: *const c_void) -> c_int {
    let ((a_key, a_index), (b_key, b_index)) = unsafe { (key_and_index(a), key_and_index(b)) };
    let mixed = (a_key ^ a_index.rotate_left(9))
        .wrapping_mul(0x9E37_79B1)
        .wrapping_add(b_key ^ b_index.rotate_left(17))
        .wrapping_mul(0x85EB_CA77);
    (mixed >> 13) as c_int % 3 - 1
}

/// The rule, written over lists.
fn by_the_rule<const WORDS: usize>(
    items: &[Element<WORDS>],
    compare: Compare,
) -> Vec<Element<WORDS>> {
    if items.len() < 2 {
        return items.to_vec();
    }
    let (left, right) = items.split_at(items.len() / 2);
    let left = by_the_rule(left, compare);
    let right = by_the_rule(right, compare);
    let (mut left, mut right) = (left.iter().peekable(), right.iter().peekable());
    let mut merged = Vec::with_capacity(items.len());
    while let (Some(l), Some(r)) = (left.peek(), right.peek()) {
        let l = std::ptr::from_ref::<Element<WORDS>>(l).cast();
        let r = std::ptr::from_ref::<Element<WORDS>>(r).cast();
        let source = if unsafe { compare(l, r) } <= 0 {
            &mut left
        } else {
            &mut right
        };
        merged.extend(source.next());
    }
    merged.extend(left);
    merged.extend(right);
    merged
}

/// `count` elements with keys below `key_count`, from a small generator.
fn input<const WORDS: usize>(count: usize, key_count: u32) -> Vec<Element<WORDS>> {
    let mut state = (count as u32).wrapping_mul(0x9E37_79B1) ^ key_count;
    (0..count as u32)
        .map(|index| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let mut element = [index ^ 0xA5A5_A5A5; WORDS];
            element[0] = (state >> 16) % key_count;
            element[1] = index;
            element
        })
        .collect()
}

/// Sorts through the FFI, between two elements that must not be touched.
fn sorted<const WORDS: usize>(items: &[Element<WORDS>], compare: Compare) -> Vec<Element<WORDS>> {
    let guard = [0xDEAD_BEEF; WORDS];
    let mut buffer = vec![guard];
    buffer.extend_from_slice(items);
    buffer.push(guard);
    unsafe {
        bms_stable_qsort(
            buffer.as_mut_ptr().add(1).cast(),
            items.len(),
            size_of::<Element<WORDS>>(),
            Some(compare),
        );
    }
    assert_eq!(buffer.first(), Some(&guard));
    assert_eq!(buffer.last(), Some(&guard));
    buffer[1..=items.len()].to_vec()
}

fn check_element_size<const WORDS: usize>() {
    for count in 1..=MAX_COUNT {
        // All tied, a few keys, and nearly all distinct.
        for key_count in [1, 5, 60_000] {
            let items = input::<WORDS>(count, key_count);
            for (name, compare) in [
                ("ascending", ascending as Compare),
                ("never_first", never_first),
                ("circular", circular),
                ("arbitrary", arbitrary),
            ] {
                assert_eq!(
                    sorted(&items, compare),
                    by_the_rule(&items, compare),
                    "{name}: {count} elements of {WORDS} words, {key_count} keys"
                );
            }

            // What the rule comes to for the first two comparisons.
            let mut stable = items.clone();
            stable.sort_by_key(|element| element[0]);
            assert_eq!(sorted(&items, ascending), stable);
            let mut later_first = items.clone();
            later_first.sort_by(|a, b| (b[0], b[1]).cmp(&(a[0], a[1])));
            assert_eq!(sorted(&items, never_first), later_first);
        }
    }
}

/// Element sizes with a specialised path, and two without.
#[test]
fn stable_qsort_follows_the_merge_rule() {
    check_element_size::<2>();
    check_element_size::<3>();
    check_element_size::<4>();
    check_element_size::<5>();
    check_element_size::<6>();
    check_element_size::<16>();
}

#[test]
fn stable_qsort_leaves_nothing_to_sort_alone() {
    unsafe { bms_stable_qsort(std::ptr::null_mut(), 0, 8, Some(ascending)) };
    let mut one = [7u32, 0];
    unsafe { bms_stable_qsort(one.as_mut_ptr().cast(), 1, 8, Some(ascending)) };
    assert_eq!(one, [7, 0]);
}
