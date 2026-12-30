/* SPDX-License-Identifier: GPL-2.0-or-later
 *
 * The `qsort` side of shim/stable_sort.h: elements known only by their size.
 */
#include "stable_sort.h"

using bmesh_sys_sort::Byte;

namespace {

void swap_bytes(Byte *a, Byte *b, size_t size)
{
  std::swap_ranges(a, a + size, b);
}

/* A size known when compiling, so that a move is a few instructions. */
template<size_t Size> struct FixedSizeElements {
  static constexpr size_t size()
  {
    return Size;
  }
  static void relocate(Byte *to, const Byte *from)
  {
    std::memcpy(to, from, Size);
  }
  static void swap(Byte *a, Byte *b)
  {
    swap_bytes(a, b, Size);
  }
};

struct AnySizeElements {
  size_t bytes;

  size_t size() const
  {
    return bytes;
  }
  void relocate(Byte *to, const Byte *from) const
  {
    std::memcpy(to, from, bytes);
  }
  void swap(Byte *a, Byte *b) const
  {
    swap_bytes(a, b, bytes);
  }
};

}  // namespace

extern "C" void bms_stable_qsort(void *base,
                                 size_t count,
                                 size_t size,
                                 int (*compare)(const void *, const void *))
{
  if (count < 2 || size == 0) {
    return;
  }
  Byte *run = static_cast<Byte *>(base);
  const auto take_left = [compare](const Byte *left, const Byte *right) {
    return compare(left, right) <= 0;
  };
  const auto sort_as = [&](const auto elements) {
    bmesh_sys_sort::sort_elements(run, count, elements, take_left);
  };

  /* The element sizes the vendored sources sort. */
  switch (size) {
    case 8:
      return sort_as(FixedSizeElements<8>{});
    case 12:
      return sort_as(FixedSizeElements<12>{});
    case 16:
      return sort_as(FixedSizeElements<16>{});
    case 24:
      return sort_as(FixedSizeElements<24>{});
    default:
      return sort_as(AnySizeElements{size});
  }
}
