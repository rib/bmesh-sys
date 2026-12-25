//! Per-element access to `CD_PROP_INT8` and `CD_PROP_STRING` layers.

use bmesh_sys::owned::BMeshOwned;
use bmesh_sys::*;
use std::ffi::{CStr, c_void};
use std::os::raw::c_int;

const INT8: c_int = CdType::Int8 as c_int;
const STRING: c_int = CdType::String as c_int;

/// Two layers of each type, so that every slot has a neighbour that an
/// oversized write would corrupt.
const LAYERS: [(c_int, &CStr); 4] = [
    (STRING, c"string_a"),
    (STRING, c"string_b"),
    (INT8, c"int8_a"),
    (INT8, c"int8_b"),
];

const INT8_VALUES: [i8; 8] = [-128, -1, 0, 1, 127, -77, 42, -2];

/// Distinct per `seed`; the lengths cover empty, short and full, and the bytes
/// include NULs and values above 127.
fn string_value(seed: usize) -> Vec<u8> {
    let length = [0, 1, 7, 128, 254, BMS_STRING_CAP][seed % 6];
    (0..length).map(|i| (seed * 37 + i * 11) as u8).collect()
}

unsafe fn read_int8(elem: *mut c_void, offset: c_int) -> i8 {
    let mut value = 0x55;
    unsafe { bms_elem_get_int8(elem, offset, &mut value) };
    value
}

unsafe fn read_string(elem: *mut c_void, offset: c_int) -> Vec<u8> {
    let mut buffer = [0u8; BMS_STRING_CAP];
    let length =
        unsafe { bms_elem_get_string(elem, offset, buffer.as_mut_ptr(), buffer.len() as c_int) };
    buffer[..length as usize].to_vec()
}

#[test]
fn int8_and_string_layers_round_trip() {
    let bm = BMeshOwned::new();
    let raw = bm.raw();
    let verts = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
    ]
    .map(|co| bm.add_vert(co));
    let face = unsafe { bm.add_face(&verts) };
    let mut corners = vec![unsafe { bms_face_first_loop(face) }];
    while corners.len() < 4 {
        corners.push(unsafe { bms_loop_next(corners[corners.len() - 1]) });
    }

    let domains: [(BmsDomain, Vec<*mut c_void>); 3] = [
        (BmsDomain::Vert, verts.iter().map(|&v| v.cast()).collect()),
        (
            BmsDomain::Edge,
            corners
                .iter()
                .map(|&corner| unsafe { bms_loop_edge(corner) }.cast())
                .collect(),
        ),
        (BmsDomain::Loop, corners.iter().map(|&l| l.cast()).collect()),
    ];

    for (domain, elems) in &domains {
        let domain_code = *domain as c_int;
        let layers_before = unsafe { bms_layer_count(raw, domain_code) };
        for (type_code, name) in LAYERS {
            let offset = unsafe { bms_layer_add_named(raw, domain_code, type_code, name.as_ptr()) };
            assert!(offset >= 0, "adding {name:?} on {domain:?} failed");
        }
        assert_eq!(
            unsafe { bms_layer_count(raw, domain_code) },
            layers_before + LAYERS.len() as c_int
        );

        // Offsets move as layers are added, so look them up once all exist.
        let [string_a, string_b, int8_a, int8_b] = LAYERS.map(|(type_code, name)| {
            let offset =
                unsafe { bms_layer_find_offset_named(raw, domain_code, type_code, name.as_ptr()) };
            assert!(offset >= 0, "{name:?} missing on {domain:?}");
            offset
        });

        for &elem in elems {
            unsafe {
                assert_eq!(read_int8(elem, int8_a), 0);
                assert_eq!(read_string(elem, string_a), b"");
            }
        }

        // Every value goes in before any is read back.
        let seed = |index: usize| index + *domain as usize * 4;
        for (index, &elem) in elems.iter().enumerate() {
            let (value_a, value_b) = (string_value(seed(index)), string_value(seed(index) + 1));
            unsafe {
                bms_elem_set_int8(elem, int8_a, INT8_VALUES[index]);
                bms_elem_set_int8(elem, int8_b, INT8_VALUES[index + 4]);
                for (offset, value) in [(string_a, &value_a), (string_b, &value_b)] {
                    let stored =
                        bms_elem_set_string(elem, offset, value.as_ptr(), value.len() as c_int);
                    assert_eq!(stored as usize, value.len());
                }
            }
        }
        for (index, &elem) in elems.iter().enumerate() {
            unsafe {
                assert_eq!(read_int8(elem, int8_a), INT8_VALUES[index], "{domain:?}");
                assert_eq!(
                    read_int8(elem, int8_b),
                    INT8_VALUES[index + 4],
                    "{domain:?}"
                );
                assert_eq!(read_string(elem, string_a), string_value(seed(index)));
                assert_eq!(read_string(elem, string_b), string_value(seed(index) + 1));
            }
        }

        // An overlong value is cut at the cap and leaves the neighbours alone.
        let elem = elems[0];
        let neighbour = unsafe { read_string(elem, string_b) };
        let overlong: Vec<u8> = (0..BMS_STRING_CAP + 45).map(|i| (i % 251) as u8).collect();
        unsafe {
            let stored =
                bms_elem_set_string(elem, string_a, overlong.as_ptr(), overlong.len() as c_int);
            assert_eq!(stored as usize, BMS_STRING_CAP);
            assert_eq!(read_string(elem, string_a), overlong[..BMS_STRING_CAP]);
            assert_eq!(read_string(elem, string_b), neighbour);
            assert_eq!(read_int8(elem, int8_a), INT8_VALUES[0]);

            // A short caller buffer receives a prefix and the full length.
            let mut short = [0xEEu8; 6];
            let length = bms_elem_get_string(elem, string_a, short.as_mut_ptr(), 4);
            assert_eq!(length as usize, BMS_STRING_CAP);
            assert_eq!(short, [0, 1, 2, 3, 0xEE, 0xEE]);

            // A shorter value replaces the length, and null is an empty value.
            assert_eq!(bms_elem_set_string(elem, string_a, b"xy".as_ptr(), 2), 2);
            assert_eq!(read_string(elem, string_a), b"xy");
            assert_eq!(bms_elem_set_string(elem, string_a, std::ptr::null(), 0), 0);
            assert_eq!(
                bms_elem_get_string(elem, string_a, std::ptr::null_mut(), 0),
                0
            );
        }
    }
}
