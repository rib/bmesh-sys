/* SPDX-License-Identifier: GPL-2.0-or-later
 *
 * Stub for <fmt/ranges.h>. The fmt library is not vendored: no compiled
 * translation unit formats anything through it. One include reaches this
 * path, in BLI_string_ref.hh, which wants the header only so that it can
 * specialise `fmt::is_range` for StringRef and StringRefNull, opting both
 * out of fmt's range formatting. An explicit specialisation needs the
 * primary template declared and nothing more, so that declaration is the
 * whole of this file: a class template over a candidate type and a
 * character type. It is written from that one use and holds no code from
 * fmt.
 *
 * The template is deliberately left undefined, and nothing else of the
 * header is provided. A source that needs more of it fails to compile,
 * which is the signal that the library itself has to be supplied rather
 * than this stub extended.
 */
#pragma once

namespace fmt
{
    template <typename, typename>
    struct is_range;
} // namespace fmt
