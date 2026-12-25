//! Holds the C++ library's assertions to the cargo profile.

use bmesh_sys::bms_assertions_enabled;

/// The vendored assertions are compiled in under `dev` and `test`, and left
/// out under `release` and `bench`. `debug_assertions` stands in for the
/// profile, so a profile that overrides that setting is outside this test.
#[test]
fn cpp_assertions_follow_the_build_profile() {
    let compiled_in = unsafe { bms_assertions_enabled() };
    assert_eq!(compiled_in, cfg!(debug_assertions));
}
