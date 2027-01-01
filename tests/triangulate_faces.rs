//! Tests for triangulating many faces at once: the mesh-wide routine and the
//! operator with its four outputs.

use bmesh_sys::owned::BMeshOwned;
use bmesh_sys::*;
use std::collections::HashSet;
use std::ffi::{c_int, c_void};
use std::ptr::null_mut;

const SQUARE: [[f32; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [1.0, 0.0, 0.0],
    [1.0, 1.0, 0.0],
    [0.0, 1.0, 0.0],
];
const PENTAGON: [[f32; 3]; 5] = [
    [5.0, 0.0, 0.0],
    [7.0, 0.0, 0.0],
    [8.0, 2.0, 0.0],
    [6.0, 3.0, 0.0],
    [4.0, 2.0, 0.0],
];

fn add_polygon(bm: &BMeshOwned, corners: &[[f32; 3]]) -> (Vec<*mut BMVert>, *mut BMFace) {
    let verts: Vec<_> = corners.iter().map(|&co| bm.add_vert(co)).collect();
    let face = unsafe { bm.add_face(&verts) };
    unsafe { bms_mesh_normals_update(bm.raw()) };
    (verts, face)
}

fn has_flag<T>(elem: *mut T, flag: c_int) -> bool {
    unsafe { bms_elem_hflag(elem as *const c_void) & flag != 0 }
}

fn set_flag<T>(elem: *mut T, flag: c_int) {
    unsafe { bms_elem_set_hflag(elem as *mut c_void, flag) }
}

fn count_flag(flags: &[i32], flag: c_int) -> usize {
    flags.iter().filter(|&&flags| flags & flag != 0).count()
}

fn edge_between(v1: *mut BMVert, v2: *mut BMVert) -> *mut BMEdge {
    let edge = unsafe { bms_edge_exists(v1, v2) };
    assert!(!edge.is_null());
    edge
}

/// The faces reached by walking the mesh from `verts`.
fn live_faces(verts: &[*mut BMVert]) -> HashSet<*mut BMFace> {
    let mut live = HashSet::new();
    for &vert in verts {
        let mut edges = [null_mut(); 16];
        let degree = unsafe { bms_vert_disk_edges(vert, edges.as_mut_ptr(), 16) };
        for &edge in &edges[..degree as usize] {
            let mut faces = [null_mut(); 16];
            let count = unsafe { bms_edge_radial_faces(edge, faces.as_mut_ptr(), 16) };
            live.extend(&faces[..count as usize]);
        }
    }
    live
}

/// The mesh-wide routine; `faces` of `None` is the untagged form.
fn cut(bm: &BMeshOwned, faces: Option<&[*mut BMFace]>, min_vertices: c_int) -> bool {
    let mut listed = faces.unwrap_or_default().to_vec();
    unsafe {
        bms_mesh_triangulate(
            bm.raw(),
            listed.as_mut_ptr(),
            listed.len() as c_int,
            BMS_TRIANGULATE_QUAD_FIXED,
            BMS_TRIANGULATE_NGON_BEAUTY,
            min_vertices,
            faces.is_some(),
        )
    }
}

const ROOM: usize = 16;

/// What the operator wrote, with the lengths it reported.
struct Output {
    faces: [*mut BMFace; ROOM],
    edges: [*mut BMEdge; ROOM],
    map_keys: [*mut BMFace; ROOM],
    map_values: [*mut BMFace; ROOM],
    double_keys: [*mut BMFace; ROOM],
    double_values: [*mut BMFace; ROOM],
    lens: [usize; 4],
}

/// Runs the operator with the given capacities for the face list, edge list,
/// face map and double map, and checks that each buffer is filled up to its
/// capacity and no further.
fn operate_with_caps(bm: &BMeshOwned, faces: &[*mut BMFace], caps: [usize; 4]) -> Output {
    let mut listed = faces.to_vec();
    let mut out = Output {
        faces: [null_mut(); ROOM],
        edges: [null_mut(); ROOM],
        map_keys: [null_mut(); ROOM],
        map_values: [null_mut(); ROOM],
        double_keys: [null_mut(); ROOM],
        double_values: [null_mut(); ROOM],
        lens: [0; 4],
    };
    let mut lens: [c_int; 4] = [-7; 4];
    let [faces_len, edges_len, map_len, double_len] = &mut lens;
    let status = unsafe {
        bms_triangulate_out(
            bm.raw(),
            listed.as_mut_ptr(),
            listed.len() as c_int,
            BMS_TRIANGULATE_QUAD_FIXED,
            BMS_TRIANGULATE_NGON_BEAUTY,
            out.faces.as_mut_ptr(),
            caps[0] as c_int,
            faces_len,
            out.edges.as_mut_ptr(),
            caps[1] as c_int,
            edges_len,
            out.map_keys.as_mut_ptr(),
            out.map_values.as_mut_ptr(),
            caps[2] as c_int,
            map_len,
            out.double_keys.as_mut_ptr(),
            out.double_values.as_mut_ptr(),
            caps[3] as c_int,
            double_len,
        )
    };
    assert_eq!(status, 0);
    out.lens = lens.map(|len| usize::try_from(len).unwrap());
    fn check<T>(buffer: &[*mut T], len: usize, cap: usize) {
        let (written, rest) = buffer.split_at(len.min(cap));
        assert!(written.iter().all(|elem| !elem.is_null()));
        assert!(rest.iter().all(|elem| elem.is_null()));
    }
    check(&out.faces, out.lens[0], caps[0]);
    check(&out.edges, out.lens[1], caps[1]);
    check(&out.map_keys, out.lens[2], caps[2]);
    check(&out.map_values, out.lens[2], caps[2]);
    check(&out.double_keys, out.lens[3], caps[3]);
    check(&out.double_values, out.lens[3], caps[3]);
    out
}

fn operate(bm: &BMeshOwned, faces: &[*mut BMFace]) -> Output {
    operate_with_caps(bm, faces, [ROOM; 4])
}

#[test]
fn both_forms_cut_each_polygon_size() {
    for corners in [&SQUARE[..3], &SQUARE[..], &PENTAGON[..]] {
        let sides = corners.len();
        let cut_counts = (sides - 2, 2 * sides - 3);

        for tagged in [false, true] {
            let bm = BMeshOwned::new();
            let (verts, face) = add_polygon(&bm, corners);
            let listed = [face];
            let faces = tagged.then_some(&listed[..]);
            set_flag(face, BMS_ELEM_HFLAG_TAG);
            for rejected in [3, 0, -1] {
                assert!(!cut(&bm, tagged.then_some(&[][..]), rejected));
            }
            assert!(cut(&bm, faces, sides as c_int + 1));
            assert_eq!((bm.totface(), bm.totedge()), (1, sides));
            assert!(has_flag(face, BMS_ELEM_HFLAG_TAG));
            assert!(cut(&bm, faces, 4));
            assert_eq!((bm.totface(), bm.totedge()), cut_counts);
            assert!(live_faces(&verts).contains(&face));
        }

        let bm = BMeshOwned::new();
        let (verts, face) = add_polygon(&bm, corners);
        let out = operate(&bm, &[face]);
        assert_eq!((bm.totface(), bm.totedge()), cut_counts);
        let mapped = if sides == 3 { 0 } else { sides - 2 };
        assert_eq!(out.lens, [sides - 2, sides - 3, mapped, 0]);
        let listed: HashSet<_> = out.faces[..sides - 2].iter().copied().collect();
        assert_eq!(listed, live_faces(&verts));
        assert!(listed.contains(&face));
        if mapped > 0 {
            assert_eq!(listed, out.map_keys[..mapped].iter().copied().collect());
        }
        assert!(out.map_values[..mapped].iter().all(|&from| from == face));
    }
}

#[test]
fn bad_face_arrays_are_rejected_only_when_read() {
    let bm = BMeshOwned::new();
    add_polygon(&bm, &SQUARE);
    let run = |faces_len, tag_only| unsafe {
        bms_mesh_triangulate(bm.raw(), null_mut(), faces_len, 0, 0, 4, tag_only)
    };
    assert!(!run(-1, true) && !run(1, true));
    assert!(run(0, true));
    assert_eq!(bm.totface(), 1);
    assert!(run(1, false));
    assert_eq!(bm.totface(), 2);
}

#[test]
fn tags_select_the_faces_and_mark_the_results() {
    let shifted = |by: f32| SQUARE.map(|[x, y, z]| [x + by, y, z]);
    let build = || {
        let bm = BMeshOwned::new();
        let (_, wanted) = add_polygon(&bm, &SQUARE);
        let (verts, other) = add_polygon(&bm, &shifted(3.0));
        set_flag(other, BMS_ELEM_HFLAG_TAG);
        let edge = edge_between(verts[0], verts[1]);
        set_flag(edge, BMS_ELEM_HFLAG_TAG);
        (bm, wanted, other, edge)
    };
    let tag_counts = |bm: &BMeshOwned| {
        let snapshot = bm.snapshot();
        (
            count_flag(&snapshot.face_hflags, BMS_ELEM_HFLAG_TAG),
            count_flag(&snapshot.edge_hflags, BMS_ELEM_HFLAG_TAG),
        )
    };

    let (bm, wanted, other, edge) = build();
    assert!(cut(&bm, Some(&[wanted]), 4));
    assert_eq!(bm.totface(), 3);
    assert!(has_flag(wanted, BMS_ELEM_HFLAG_TAG) && !has_flag(other, BMS_ELEM_HFLAG_TAG));
    assert!(has_flag(edge, BMS_ELEM_HFLAG_TAG));
    assert_eq!(tag_counts(&bm), (2, 2));

    let (bm, wanted, other, _) = build();
    assert!(cut(&bm, None, 4));
    assert_eq!(bm.totface(), 4);
    assert!(!has_flag(wanted, BMS_ELEM_HFLAG_TAG) && has_flag(other, BMS_ELEM_HFLAG_TAG));
    assert_eq!(tag_counts(&bm), (2, 1));

    let (bm, wanted, other, edge) = build();
    assert_eq!(operate(&bm, &[wanted]).lens, [2, 1, 2, 0]);
    assert_eq!(bm.totface(), 3);
    assert!(!has_flag(other, BMS_ELEM_HFLAG_TAG) && !has_flag(edge, BMS_ELEM_HFLAG_TAG));
    assert_eq!(tag_counts(&bm), (2, 1));
}

/// The cut makes triangles 0-1-2 and 0-2-3, and the second takes over the
/// quad's handle.
#[test]
fn coincident_triangle_is_deleted_by_one_form_and_kept_by_the_other() {
    for (corners, on_input_handle) in [
        ([0, 1, 2], false),
        ([2, 1, 0], false),
        ([0, 2, 3], true),
        ([3, 2, 0], true),
    ] {
        for hidden in [false, true] {
            let build = || {
                let bm = BMeshOwned::new();
                let (verts, quad) = add_polygon(&bm, &SQUARE);
                let existing = unsafe { bm.add_face(&corners.map(|corner| verts[corner])) };
                unsafe {
                    bms_mesh_normals_update(bm.raw());
                    bms_face_set_mat_nr(quad, 7);
                    bms_face_set_mat_nr(existing, 5);
                }
                if hidden {
                    set_flag(quad, BMS_ELEM_HFLAG_HIDE);
                    set_flag(existing, BMS_ELEM_HFLAG_HIDE);
                }
                (bm, verts, quad, existing)
            };

            let (bm, verts, quad, existing) = build();
            assert!(cut(&bm, None, 4));
            assert_eq!((bm.totface(), bm.totedge()), (2, 5));
            let mut materials = bm.snapshot().face_mat_nr;
            materials.sort();
            assert_eq!(materials, [5, 7]);
            let live = live_faces(&verts);
            assert!(live.contains(&existing));
            assert_eq!(live.contains(&quad), !on_input_handle);

            let (bm, verts, quad, existing) = build();
            let out = operate(&bm, &[quad]);
            assert_eq!((bm.totface(), bm.totedge()), (3, 5));
            assert_eq!(out.lens, [if hidden { 0 } else { 2 }, 0, 2, 1]);
            assert!(!out.faces.contains(&existing) && !out.map_keys.contains(&existing));
            assert_ne!(out.double_keys[0], existing);
            assert!(out.map_keys.contains(&out.double_keys[0]));
            assert_eq!(out.double_keys[0] == quad, on_input_handle);
            assert_eq!(out.double_values[0], quad);
            assert!(live_faces(&verts).contains(&quad));
        }
    }
}

#[test]
fn hidden_faces_and_wire_edges_in_the_outputs() {
    let bm = BMeshOwned::new();
    let (verts, quad) = add_polygon(&bm, &SQUARE);
    set_flag(quad, BMS_ELEM_HFLAG_HIDE);
    let out = operate(&bm, &[quad]);
    assert_eq!(out.lens, [0, 1, 2, 0]);
    assert_eq!(out.edges[0], edge_between(verts[0], verts[2]));
    assert!(!has_flag(out.edges[0], BMS_ELEM_HFLAG_HIDE));
    let flags = bm.snapshot().face_hflags;
    assert_eq!(count_flag(&flags, BMS_ELEM_HFLAG_HIDE), 2);
    assert_eq!(count_flag(&flags, BMS_ELEM_HFLAG_TAG), 2);

    for hidden in [false, true] {
        let bm = BMeshOwned::new();
        let (verts, quad) = add_polygon(&bm, &SQUARE);
        let wire = unsafe { bm.add_edge(verts[0], verts[2]) };
        if hidden {
            set_flag(wire, BMS_ELEM_HFLAG_HIDE);
        }
        let out = operate(&bm, &[quad]);
        assert_eq!(out.lens, [2, usize::from(!hidden), 2, 0]);
        assert_eq!(out.edges.contains(&wire), !hidden);
        assert_eq!(bm.totedge(), 5);
    }
}

#[test]
fn only_the_operator_refreshes_normals_and_neither_selects() {
    for operator in [false, true] {
        let bm = BMeshOwned::new();
        let mut bent = SQUARE;
        bent[2][2] = 1.0;
        let (verts, quad) = add_polygon(&bm, &bent);
        let (_, apart) = add_polygon(&bm, &PENTAGON[..3]);
        let read_vert_normals = || {
            let mut normals = vec![0.0f32; 3 * bm.totvert()];
            let cap = normals.len() as c_int;
            unsafe { bms_vert_normals_read(bm.raw(), normals.as_mut_ptr(), cap) };
            normals
        };
        let read_face_normals = || bm.snapshot_with_normals().face_normals.unwrap();

        let (mut quad_normal, stale) = ([0.0f32; 3], [1.0f32, 0.0, 0.0]);
        unsafe {
            bms_mesh_normals_update_all(bm.raw());
            bms_face_no(quad, quad_normal.as_mut_ptr());
            bms_face_no_set(apart, stale.as_ptr());
            for &vert in &verts {
                bms_vert_select_set(bm.raw(), vert, true);
            }
        }
        set_flag(quad, BMS_ELEM_HFLAG_SELECT);
        let vert_normals_before = read_vert_normals();

        if operator {
            operate(&bm, &[quad]);
        } else {
            assert!(cut(&bm, Some(&[quad]), 4));
        }
        assert_eq!(bm.totface(), 3);

        let snapshot = bm.snapshot();
        assert_eq!(count_flag(&snapshot.face_hflags, BMS_ELEM_HFLAG_SELECT), 0);
        assert_eq!(count_flag(&snapshot.edge_hflags, BMS_ELEM_HFLAG_SELECT), 0);
        assert!(verts.iter().all(|&v| has_flag(v, BMS_ELEM_HFLAG_SELECT)));

        let (face_normals, vert_normals) = (read_face_normals(), read_vert_normals());
        unsafe { bms_mesh_normals_update_all(bm.raw()) };
        if operator {
            assert_eq!(face_normals, read_face_normals());
            assert_eq!(vert_normals, read_vert_normals());
            assert_ne!(vert_normals, vert_normals_before);
        } else {
            let kept = |normal: [f32; 3]| face_normals.chunks(3).filter(|&n| n == normal).count();
            assert_eq!((kept(quad_normal), kept(stale)), (2, 1));
            assert_eq!(vert_normals, vert_normals_before);
            assert_ne!(vert_normals, read_vert_normals());
        }
    }
}

/// A pentagon, and a quad with a triangle already on half of it.
fn pentagon_and_covered_quad() -> (BMeshOwned, [*mut BMFace; 2]) {
    let bm = BMeshOwned::new();
    let (_, pentagon) = add_polygon(&bm, &PENTAGON);
    let (verts, quad) = add_polygon(&bm, &SQUARE);
    unsafe { bm.add_face(&verts[..3]) };
    (bm, [quad, pentagon])
}

#[test]
fn short_buffers_get_full_lengths_and_no_overrun() {
    for caps in [[ROOM; 4], [1; 4], [3, 1, 4, 0], [0; 4]] {
        let (bm, faces) = pentagon_and_covered_quad();
        assert_eq!(operate_with_caps(&bm, &faces, caps).lens, [5, 2, 5, 1]);
    }

    let (bm, mut faces) = pentagon_and_covered_quad();
    let (none_f, none_e, no_len) = (null_mut(), null_mut(), null_mut());
    let status = unsafe {
        bms_triangulate_out(
            bm.raw(),
            faces.as_mut_ptr(),
            2,
            BMS_TRIANGULATE_QUAD_FIXED,
            BMS_TRIANGULATE_NGON_EARCLIP,
            none_f,
            0,
            no_len,
            none_e,
            0,
            no_len,
            none_f,
            none_f,
            0,
            no_len,
            none_f,
            none_f,
            0,
            no_len,
        )
    };
    assert_eq!((status, bm.totface()), (0, 6));
}

#[test]
fn lists_follow_mesh_order_whatever_the_input_order() {
    for reversed in [false, true] {
        let bm = BMeshOwned::new();
        let (_, pentagon) = add_polygon(&bm, &PENTAGON);
        let (_, quad) = add_polygon(&bm, &SQUARE);
        let mut faces = [pentagon, quad];
        if reversed {
            faces.reverse();
        }
        let out = operate(&bm, &faces);
        assert_eq!(out.lens, [5, 3, 5, 0]);

        for (rank, &face) in out.faces[..5].iter().enumerate() {
            unsafe { bms_face_set_mat_nr(face, rank as i16) };
        }
        assert_eq!(bm.snapshot().face_mat_nr, [0, 1, 2, 3, 4]);

        let places = out.edges[..3].iter().map(|&edge| {
            set_flag(edge, BMS_ELEM_HFLAG_SEAM);
            let flags = bm.snapshot().edge_hflags;
            unsafe { bms_elem_clear_hflag(edge as *mut c_void, BMS_ELEM_HFLAG_SEAM) };
            flags.iter().position(|&f| f & BMS_ELEM_HFLAG_SEAM != 0)
        });
        assert!(places.collect::<Vec<_>>().is_sorted_by(|a, b| a < b));
    }
}
