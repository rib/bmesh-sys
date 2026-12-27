//! Tests for insetting an explicit list of faces individually.

use bmesh_sys::owned::BMeshOwned;
use bmesh_sys::*;
use std::ffi::c_int;

fn add_quad(bm: &BMeshOwned, x: f32) -> *mut BMFace {
    let verts = [
        [x, 0.0, 0.0],
        [x + 1.0, 0.0, 0.0],
        [x + 1.0, 1.0, 0.0],
        [x, 1.0, 0.0],
    ]
    .map(|co| bm.add_vert(co));
    // Safety: every vert was just created on this mesh.
    let face = unsafe { bm.add_face(&verts) };
    assert!(!face.is_null());
    face
}

type Inset = unsafe extern "C" fn(
    *mut BMesh,
    *mut *mut BMFace,
    c_int,
    bool,
    bool,
    bool,
    f32,
    f32,
    *mut *mut BMFace,
    c_int,
) -> c_int;

/// Runs `inset` with room for 16 output faces and returns the ones written.
fn run(inset: Inset, bm: &BMeshOwned, faces: &mut [*mut BMFace]) -> Vec<*mut BMFace> {
    let mut out = [std::ptr::null_mut(); 16];
    // Safety: `faces` belong to `bm` and `out` has the capacity passed.
    let count = unsafe {
        inset(
            bm.raw(),
            faces.as_mut_ptr(),
            faces.len() as c_int,
            true,
            false,
            false,
            0.2,
            0.1,
            out.as_mut_ptr(),
            out.len() as c_int,
        )
    };
    assert!((0..=16).contains(&count));
    out[..count as usize].to_vec()
}

/// A hidden face in the list is inset; the tag-selected entry skips it.
#[test]
fn hidden_faces_are_inset() {
    for (inset, walls) in [
        (bms_inset_individual_out as Inset, 4),
        (bms_inset_individual_list as Inset, 8),
    ] {
        let bm = BMeshOwned::new();
        let hidden = add_quad(&bm, 0.0);
        let shown = add_quad(&bm, 10.0);
        // Safety: `hidden` is a live face of this mesh.
        unsafe { bms_elem_set_hflag(hidden.cast(), BMS_ELEM_HFLAG_HIDE) };

        let out = run(inset, &bm, &mut [hidden, shown]);
        assert_eq!(out.len(), walls);
        assert!(
            out.iter()
                .all(|&f| !f.is_null() && f != hidden && f != shown)
        );
        assert_eq!(bm.totface(), 2 + walls);
    }
}

/// Faces are inset in list order, so the first listed face's walls are the
/// first created.
#[test]
fn faces_are_inset_in_list_order() {
    for reversed in [false, true] {
        let bm = BMeshOwned::new();
        let near = add_quad(&bm, 0.0);
        let far = add_quad(&bm, 10.0);
        let mut faces = if reversed { [far, near] } else { [near, far] };
        assert_eq!(run(bms_inset_individual_list, &bm, &mut faces).len(), 8);

        let snap = bm.snapshot();
        let wall_is_far: Vec<bool> = (2..10)
            .map(|face| {
                let first_vert = snap.face_verts[snap.face_offsets[face] as usize] as usize;
                snap.verts[first_vert * 3] > 5.0
            })
            .collect();
        let expected: Vec<bool> = (0..8).map(|wall| (wall < 4) == reversed).collect();
        assert_eq!(wall_is_far, expected);
    }
}

/// A face listed twice is inset twice.
#[test]
fn repeated_face_is_inset_per_entry() {
    let bm = BMeshOwned::new();
    let face = add_quad(&bm, 0.0);
    assert_eq!(
        run(bms_inset_individual_list, &bm, &mut [face, face]).len(),
        8
    );
    assert_eq!(bm.totface(), 9);
}

/// With visible faces in mesh order both entries build the same mesh. The
/// non-zero depth relies on the normals each entry computes first.
#[test]
fn visible_faces_match_tag_selected_entry() {
    let [tagged, listed] = [
        bms_inset_individual_out as Inset,
        bms_inset_individual_list as Inset,
    ]
    .map(|inset| {
        let bm = BMeshOwned::new();
        let mut faces = [add_quad(&bm, 0.0), add_quad(&bm, 10.0)];
        assert_eq!(run(inset, &bm, &mut faces).len(), 8);
        bm.snapshot()
    });
    assert_eq!(tagged.verts, listed.verts);
    assert_eq!(tagged.face_offsets, listed.face_offsets);
    assert_eq!(tagged.face_verts, listed.face_verts);
    assert!(
        listed
            .verts
            .chunks_exact(3)
            .any(|co| (co[2] - 0.1).abs() < 1e-6)
    );
}
