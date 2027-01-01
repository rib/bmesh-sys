//! Tests for the whole-mesh and single-face tessellation calls.

use bmesh_sys::owned::BMeshOwned;
use bmesh_sys::*;
use std::ffi::c_int;
use std::ptr::null_mut;

type Triple = [*mut BMLoop; 3];
type WholeMesh = unsafe extern "C" fn(*mut BMesh, *mut Triple);

const SQUARE: [[f32; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [1.0, 0.0, 0.0],
    [1.0, 1.0, 0.0],
    [0.0, 1.0, 0.0],
];
/// Concave at corner 3, so only the 1-3 diagonal lies inside.
const DART: [[f32; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [2.0, 1.0, 0.0],
    [0.0, 2.0, 0.0],
    [0.5, 1.0, 0.0],
];
/// Much shorter across corners 0-2 than across 1-3.
const RHOMBUS: [[f32; 3]; 4] = [
    [0.0, -1.0, 0.0],
    [3.0, 0.0, 0.0],
    [0.0, 1.0, 0.0],
    [-3.0, 0.0, 0.0],
];
/// Concave at corner 3.
const ARROW: [[f32; 3]; 5] = [
    [0.0, 0.0, 0.0],
    [2.0, 0.0, 0.0],
    [2.0, 2.0, 0.0],
    [1.0, 0.5, 0.0],
    [0.0, 2.0, 0.0],
];
const ACROSS_0_2: [[usize; 3]; 2] = [[0, 1, 2], [0, 2, 3]];
const ACROSS_1_3: [[usize; 3]; 2] = [[0, 1, 3], [1, 2, 3]];

struct Polygon {
    bm: BMeshOwned,
    verts: Vec<*mut BMVert>,
    face: *mut BMFace,
}

impl Polygon {
    fn new(corners: &[[f32; 3]]) -> Self {
        let bm = BMeshOwned::new();
        let verts: Vec<_> = corners.iter().map(|&co| bm.add_vert(co)).collect();
        let face = unsafe { bm.add_face(&verts) };
        unsafe { bms_mesh_normals_update(bm.raw()) };
        Self { bm, verts, face }
    }

    fn with_normal(corners: &[[f32; 3]], normal: [f32; 3]) -> Self {
        let polygon = Self::new(corners);
        unsafe { bms_face_no_set(polygon.face, normal.as_ptr()) };
        polygon
    }

    fn normal(&self) -> [f32; 3] {
        let mut normal = [0.0; 3];
        unsafe { bms_face_no(self.face, normal.as_mut_ptr()) };
        normal
    }

    /// Triples as corner numbers of the one face.
    fn corners(&self, triples: &[Triple]) -> Vec<[usize; 3]> {
        let corner = |l| {
            assert_eq!(unsafe { bms_loop_face(l) }, self.face);
            let vert = unsafe { bms_loop_vert(l) };
            self.verts.iter().position(|&v| v == vert).unwrap()
        };
        triples.iter().map(|triple| triple.map(corner)).collect()
    }

    fn whole(&self, tessellate: WholeMesh) -> Vec<[usize; 3]> {
        let count = unsafe { bms_mesh_calc_looptri_count(self.bm.raw()) } as usize;
        let mut triples = vec![[null_mut(); 3]; count + 1];
        unsafe { tessellate(self.bm.raw(), triples.as_mut_ptr()) };
        assert_eq!(triples.pop(), Some([null_mut(); 3]));
        self.corners(&triples)
    }

    fn single(&self, use_fixed_quad: bool) -> Vec<[usize; 3]> {
        let mut triples = [[null_mut(); 3]; 8];
        let count = unsafe {
            bms_face_calc_tessellation(self.face, use_fixed_quad, triples.as_mut_ptr(), 8)
        } as usize;
        assert_eq!(count, self.verts.len() - 2);
        assert!(triples[count..].iter().flatten().all(|l| l.is_null()));
        self.corners(&triples[..count])
    }
}

/// The triangles without regard to their order or starting corner.
fn unordered(mut triangles: Vec<[usize; 3]>) -> Vec<[usize; 3]> {
    triangles.iter_mut().for_each(|triangle| triangle.sort());
    triangles.sort();
    triangles
}

#[test]
fn quads_split_by_position_or_by_beauty() {
    for (corners, default, beauty) in [
        (&SQUARE, ACROSS_0_2, ACROSS_1_3),
        (&DART, ACROSS_1_3, ACROSS_1_3),
        (&RHOMBUS, ACROSS_0_2, ACROSS_0_2),
    ] {
        let quad = Polygon::new(corners);
        assert_eq!(quad.whole(bms_mesh_calc_tessellation), default);
        assert_eq!(quad.whole(bms_mesh_calc_tessellation_with_normals), default);
        assert_eq!(quad.whole(bms_mesh_calc_tessellation_beauty), beauty);
    }

    // Seen edge-on neither split is usable, which shows that the beauty
    // variant reads the stored normal. It does not replace it.
    let edge_on = [1.0, 0.0, 0.0];
    let quad = Polygon::with_normal(&RHOMBUS, edge_on);
    assert_eq!(quad.whole(bms_mesh_calc_tessellation_beauty), ACROSS_1_3);
    assert_eq!(quad.normal(), edge_on);
}

#[test]
fn only_the_refreshing_call_stores_normals() {
    // Off by less than the library's own tolerance for a current normal.
    let nearly = [5e-5, 0.0, 1.0];
    for corners in [&SQUARE[..3], &SQUARE[..], &ARROW[..]] {
        let polygon = Polygon::with_normal(corners, nearly);
        let plain = polygon.whole(bms_mesh_calc_tessellation);
        assert_eq!(polygon.normal(), nearly);
        let refreshed = polygon.whole(bms_mesh_calc_tessellation_with_normals);
        assert_eq!(polygon.normal(), [0.0, 0.0, 1.0]);
        assert_eq!(plain, refreshed);

        let stale = Polygon::with_normal(corners, [1.0, 0.0, 0.0]);
        let refreshed = stale.whole(bms_mesh_calc_tessellation_with_normals);
        assert_eq!(stale.normal(), [0.0, 0.0, 1.0]);
        assert_eq!(plain, refreshed);
    }
}

#[test]
fn single_face_concave_quad_with_and_without_the_fixed_split() {
    let dart = Polygon::new(&DART);
    assert_eq!(dart.single(true), ACROSS_0_2);
    assert_eq!(unordered(dart.single(false)), ACROSS_1_3);

    // Seen from behind, the concave corner looks convex: only the form
    // without the option reads the stored normal.
    let behind = [0.0, 0.0, -1.0];
    let dart = Polygon::with_normal(&DART, behind);
    assert_eq!(dart.single(true), ACROSS_0_2);
    assert_eq!(unordered(dart.single(false)), ACROSS_0_2);
    assert_eq!(dart.normal(), behind);

    for corners in [&SQUARE[..3], &ARROW[..]] {
        let polygon = Polygon::new(corners);
        let whole = polygon.whole(bms_mesh_calc_tessellation);
        assert_eq!(polygon.single(true), whole);
        assert_eq!(polygon.single(false), whole);
    }
}

#[test]
fn single_face_short_buffer() {
    let arrow = Polygon::new(&ARROW);
    let full = arrow.single(false);
    for cap in 0..3 {
        let mut triples = [[null_mut(); 3]; 3];
        let out = if cap == 0 {
            null_mut()
        } else {
            triples.as_mut_ptr()
        };
        let count = unsafe { bms_face_calc_tessellation(arrow.face, false, out, cap as c_int) };
        assert_eq!(count, 3);
        assert_eq!(arrow.corners(&triples[..cap]), full[..cap]);
        assert!(triples[cap..].iter().flatten().all(|l| l.is_null()));
    }
}

/// Pins the documented size limit of the two default variants.
#[test]
fn default_variants_write_nothing_from_1024_faces() {
    for faces in [1023, 1024] {
        let bm = BMeshOwned::new();
        for _ in 0..faces {
            let verts = [SQUARE[0], SQUARE[1], SQUARE[2]].map(|co| bm.add_vert(co));
            unsafe { bm.add_face(&verts) };
        }
        let written = |tessellate: WholeMesh| {
            let mut triples = vec![[null_mut(); 3]; faces];
            unsafe { tessellate(bm.raw(), triples.as_mut_ptr()) };
            triples.iter().filter(|triple| !triple[0].is_null()).count()
        };
        let default = if faces < 1024 { faces } else { 0 };
        assert_eq!(written(bms_mesh_calc_tessellation_with_normals), default);
        let normals = bm.snapshot_with_normals().face_normals.unwrap();
        assert_eq!(normals.iter().filter(|&&n| n == 1.0).count(), default);
        unsafe { bms_mesh_normals_update(bm.raw()) };
        assert_eq!(written(bms_mesh_calc_tessellation), default);
        assert_eq!(written(bms_mesh_calc_tessellation_beauty), faces);
    }
}
