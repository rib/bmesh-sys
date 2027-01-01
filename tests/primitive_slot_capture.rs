//! Tests for reading the sphere primitives' created-vertex output slots.

use bmesh_sys::owned::BMeshOwned;
use bmesh_sys::*;
use std::ffi::c_int;
use std::ptr::null_mut;

const IDENTITY: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// Runs `build` on a mesh already holding one vertex, and checks that the slot
/// lists exactly the `expected` new vertices, in mesh order, that a short buffer
/// is filled without overrun, and that each call builds another sphere.
fn check_capture(
    expected: usize,
    capacity: usize,
    build: impl Fn(*mut BMesh, *mut *mut BMVert, c_int) -> c_int,
) {
    let bm = BMeshOwned::new();
    let existing = bm.add_vert([9.0, 9.0, 9.0]);

    let mut verts = vec![null_mut(); capacity];
    let total = build(bm.raw(), verts.as_mut_ptr(), capacity as c_int);
    assert_eq!(total as usize, expected);
    assert!(expected <= capacity);
    assert!(verts[expected..].iter().all(|vert| vert.is_null()));
    verts.truncate(expected);
    assert!(!verts.contains(&existing));
    assert_eq!(bm.totvert(), 1 + expected);

    let positions: Vec<f32> = verts
        .iter()
        .flat_map(|&vert| {
            let mut co = [0.0f32; 3];
            unsafe { bms_vert_co(vert, co.as_mut_ptr()) };
            co
        })
        .collect();
    assert_eq!(positions, bm.snapshot().verts[3..]);

    let mut short = [null_mut(); 4];
    assert_eq!(build(bm.raw(), short.as_mut_ptr(), 3), total);
    assert!(short[..3].iter().all(|vert| !vert.is_null()));
    assert!(short[3].is_null());
    assert_eq!(bm.totvert(), 1 + 2 * expected);

    assert_eq!(build(bm.raw(), null_mut(), 0), total);
    assert_eq!(bm.totvert(), 1 + 3 * expected);
}

#[test]
fn uvsphere_reports_created_verts() {
    for (u_segments, v_segments) in [(3, 2), (8, 6), (32, 16)] {
        let expected = u_segments * (v_segments - 1) + 2;
        let capacity = (u_segments + 1) * (v_segments + 1);
        check_capture(expected, capacity, |bm, out_buf, out_cap| unsafe {
            bms_create_uvsphere_out(
                bm,
                u_segments as c_int,
                v_segments as c_int,
                1.0,
                IDENTITY.as_ptr(),
                false,
                out_buf,
                out_cap,
            )
        });
    }
}

#[test]
fn uvsphere_low_counts_fit_the_documented_buffer() {
    for u_segments in 0..4i32 {
        for v_segments in 0..4i32 {
            let bm = BMeshOwned::new();
            let total = unsafe {
                bms_create_uvsphere_out(
                    bm.raw(),
                    u_segments,
                    v_segments,
                    1.0,
                    IDENTITY.as_ptr(),
                    false,
                    null_mut(),
                    0,
                )
            };
            let bound = (u_segments.max(1) + 1) * (v_segments.max(1) + 1);
            assert!(
                (1..=bound).contains(&total),
                "{u_segments}x{v_segments}: {total} of {bound}"
            );
            assert_eq!(total as usize, bm.totvert());
        }
    }
}

#[test]
fn icosphere_reports_created_verts() {
    for subdivisions in 0..5i32 {
        let expected = 10 * 4usize.pow((subdivisions.max(1) - 1) as u32) + 2;
        check_capture(expected, expected, |bm, out_buf, out_cap| unsafe {
            bms_create_icosphere_out(
                bm,
                subdivisions,
                1.0,
                IDENTITY.as_ptr(),
                false,
                out_buf,
                out_cap,
            )
        });
    }
}
