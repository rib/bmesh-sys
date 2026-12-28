//! Tests for reading operators' face output slots and for the stored face
//! normal accessors.

use bmesh_sys::owned::BMeshOwned;
use bmesh_sys::*;
use std::ffi::c_int;
use std::ptr::null_mut;

fn add_face(bm: &BMeshOwned, verts: &[*mut BMVert]) -> *mut BMFace {
    // Safety: every caller passes verts created on this same mesh.
    let face = unsafe { bm.add_face(verts) };
    assert!(!face.is_null());
    face
}

/// A quad with one reflex corner, which can only be cut into two triangles.
fn dart() -> (BMeshOwned, *mut BMFace) {
    let bm = BMeshOwned::new();
    let verts = [
        [0.0, 0.0, 0.0],
        [2.0, 1.0, 0.0],
        [0.0, 2.0, 0.0],
        [0.5, 1.0, 0.0],
    ]
    .map(|co| bm.add_vert(co));
    let face = add_face(&bm, &verts);
    unsafe { bms_mesh_normals_update(bm.raw()) };
    (bm, face)
}

#[test]
fn face_normal_is_stored_verbatim() {
    let (bm, face) = dart();
    let mut read = [9.0f32; 3];
    unsafe { bms_face_no(face, read.as_mut_ptr()) };
    assert_eq!(read, [0.0, 0.0, 1.0]);

    for written in [[0.0f32; 3], [3.0, -4.0, 0.5]] {
        unsafe {
            bms_face_no_set(face, written.as_ptr());
            bms_face_no(face, read.as_mut_ptr());
        }
        assert_eq!(read, written);
        assert_eq!(
            bm.snapshot_with_normals().face_normals.unwrap(),
            written.to_vec()
        );
    }

    unsafe {
        bms_mesh_normals_update(bm.raw());
        bms_face_no(face, read.as_mut_ptr());
    }
    assert_eq!(read, [0.0, 0.0, 1.0]);
}

#[test]
fn connect_verts_concave_reports_both_slots() {
    let (bm, face) = dart();
    let mut faces = [face];
    let mut out_edges = [null_mut::<BMEdge>(); 4];
    let mut out_faces = [null_mut::<BMFace>(); 4];
    let (mut edges_len, mut faces_len): (c_int, c_int) = (-7, -7);
    let status = unsafe {
        bms_connect_verts_concave_geom_out(
            bm.raw(),
            faces.as_mut_ptr(),
            1,
            out_edges.as_mut_ptr(),
            4,
            &mut edges_len,
            out_faces.as_mut_ptr(),
            4,
            &mut faces_len,
        )
    };
    assert_eq!((status, edges_len, faces_len), (0, 1, 2));
    assert_eq!((bm.totedge(), bm.totface()), (5, 2));
    assert!(!out_edges[0].is_null() && out_edges[1].is_null());
    assert!(!out_faces[0].is_null() && !out_faces[1].is_null());
    assert_ne!(out_faces[0], out_faces[1]);
    assert!(out_faces[2].is_null());
}

#[test]
fn connect_verts_concave_truncates_each_slot_separately() {
    let (bm, face) = dart();
    let mut faces = [face];
    let mut out_faces = [null_mut::<BMFace>(); 2];
    let (mut edges_len, mut faces_len): (c_int, c_int) = (-7, -7);
    let status = unsafe {
        bms_connect_verts_concave_geom_out(
            bm.raw(),
            faces.as_mut_ptr(),
            1,
            null_mut(),
            0,
            &mut edges_len,
            out_faces.as_mut_ptr(),
            1,
            &mut faces_len,
        )
    };
    assert_eq!((status, edges_len, faces_len), (0, 1, 2));
    assert!(!out_faces[0].is_null() && out_faces[1].is_null());
}

/// The operator merges the two quads yet leaves `region.out` empty.
#[test]
fn dissolve_edges_leaves_region_slot_empty() {
    let bm = BMeshOwned::new();
    let verts = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 1.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
    ]
    .map(|co| bm.add_vert(co));
    add_face(&bm, &[verts[0], verts[1], verts[4], verts[5]]);
    add_face(&bm, &[verts[1], verts[2], verts[3], verts[4]]);
    let shared = unsafe { bms_edge_create(bm.raw(), verts[1], verts[4], true) };
    assert_eq!(bm.totedge(), 7);

    let mut edges = [shared];
    let mut out = [null_mut::<BMFace>(); 4];
    let total = unsafe {
        bms_dissolve_edges_out(
            bm.raw(),
            edges.as_mut_ptr(),
            1,
            false,
            false,
            std::f32::consts::PI,
            out.as_mut_ptr(),
            4,
        )
    };
    assert_eq!((bm.totface(), bm.totedge()), (1, 6));
    assert_eq!(total, 0);
    assert!(out.iter().all(|face| face.is_null()));
}
