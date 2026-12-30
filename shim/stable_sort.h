/* SPDX-License-Identifier: GPL-2.0-or-later
 *
 * One stable merge sort for the vendored sources, in place of the C library's
 * `qsort` and the C++ library's `std::sort` and `std::ranges::sort`. Those
 * leave the order of equal elements to each library, so a mesh whose sort keys
 * tie would come out differently from one host to the next.
 *
 * build.rs force-includes this header into every vendored translation unit.
 * It redirects by name lookup, with no macro: the vendored code is written
 * inside `namespace blender`, where the names declared at the end of this file
 * are found before the global ones. System headers, Eigen and everything else
 * outside that namespace keep the library's sorts.
 *
 * Not for a file that says `using namespace blender` at global scope: `std`
 * is ambiguous there, and the compiler says so.
 */
#ifndef BMESH_SYS_STABLE_SORT_H
#define BMESH_SYS_STABLE_SORT_H

#include <algorithm>
#include <cstddef>
#include <cstdlib>
#include <cstring>
#include <functional>
#include <iterator>
#include <memory>
#include <new>
#include <ranges>
#include <utility>

/* Same contract as `qsort`. See shim.h. */
extern "C" void bms_stable_qsort(void *base,
                                 size_t count,
                                 size_t size,
                                 int (*compare)(const void *, const void *));

namespace bmesh_sys_sort {

using Byte = unsigned char;

/* Elements handled as C++ objects of one type. */
template<typename T> struct ObjectElements {
  static constexpr size_t size()
  {
    return sizeof(T);
  }
  static T *at(Byte *address)
  {
    return reinterpret_cast<T *>(address);
  }
  /* Move an element to storage that holds none. */
  static void relocate(Byte *to, Byte *from)
  {
    ::new (static_cast<void *>(to)) T(::std::move(*at(from)));
    at(from)->~T();
  }
  static void swap(Byte *a, Byte *b)
  {
    using ::std::swap;
    swap(*at(a), *at(b));
  }
};

/* Merge two adjacent sorted runs. The left element is taken when `take_left`
 * says so, and each comparison is made once, in the order of the output. The
 * counts alone bound the loops, whatever the comparison answers.
 *
 * `buffer` has room for the left run. If it is null the merge is done in
 * place: the same comparisons and the same result, in quadratic time. */
template<typename Elements, typename TakeLeft>
void merge_runs(Byte *left,
                size_t left_count,
                size_t right_count,
                Byte *buffer,
                const Elements elements,
                TakeLeft &take_left)
{
  const size_t size = elements.size();
  Byte *right = left + left_count * size;

  if (buffer == nullptr) {
    while (left_count > 0 && right_count > 0) {
      if (take_left(left, right)) {
        left_count--;
      }
      else {
        for (Byte *hole = right; hole != left; hole -= size) {
          elements.swap(hole, hole - size);
        }
        right += size;
        right_count--;
      }
      left += size;
    }
    return;
  }

  Byte *out = left;
  for (size_t i = 0; i < left_count; i++) {
    elements.relocate(buffer + i * size, left + i * size);
  }
  left = buffer;
  while (left_count > 0 && right_count > 0) {
    if (take_left(left, right)) {
      elements.relocate(out, left);
      left += size;
      left_count--;
    }
    else {
      elements.relocate(out, right);
      right += size;
      right_count--;
    }
    out += size;
  }
  /* What remains of the right run is already in place. */
  for (; left_count > 0; left_count--) {
    elements.relocate(out, left);
    out += size;
    left += size;
  }
}

template<typename Elements, typename TakeLeft>
void sort_run(
    Byte *run, const size_t count, Byte *buffer, const Elements elements, TakeLeft &take_left)
{
  if (count < 2) {
    return;
  }
  const size_t left_count = count / 2;
  const size_t right_count = count - left_count;
  sort_run(run, left_count, buffer, elements, take_left);
  sort_run(run + left_count * elements.size(), right_count, buffer, elements, take_left);
  merge_runs(run, left_count, right_count, buffer, elements, take_left);
}

/* Bytes of left run that are merged through the stack. */
inline constexpr size_t STACK_BYTES = 1024;

/* Of either buffer, and so the most an element type may ask for. Stated
 * outright because `max_align_t` is less than this on some targets. */
inline constexpr size_t BUFFER_ALIGNMENT = 16;

/* A comparison must not throw: elements are out of place while a merge runs. */
template<typename Elements, typename TakeLeft>
void sort_elements(Byte *run, const size_t count, const Elements elements, TakeLeft take_left) noexcept
{
  if (count < 2) {
    return;
  }
  const size_t buffer_bytes = (count / 2) * elements.size();
  if (buffer_bytes <= STACK_BYTES) {
    alignas(BUFFER_ALIGNMENT) Byte buffer[STACK_BYTES];
    sort_run(run, count, buffer, elements, take_left);
    return;
  }
  /* Null if the allocation fails, which selects the merge in place. */
  constexpr ::std::align_val_t alignment{BUFFER_ALIGNMENT};
  Byte *buffer = static_cast<Byte *>(::operator new(buffer_bytes, alignment, ::std::nothrow));
  sort_run(run, count, buffer, elements, take_left);
  ::operator delete(buffer, alignment);
}

/* Sort by a strict "goes before". The left element is taken unless the right
 * one goes before it. */
template<typename T, typename Before> void sort_objects(T *first, const size_t count, Before &before)
{
  static_assert(alignof(T) <= BUFFER_ALIGNMENT);
  sort_elements(reinterpret_cast<Byte *>(first),
                count,
                ObjectElements<T>{},
                [&before](Byte *left, Byte *right) -> bool {
                  return !::std::invoke(
                      before, *ObjectElements<T>::at(right), *ObjectElements<T>::at(left));
                });
}

}  // namespace bmesh_sys_sort

namespace blender {

inline void qsort(void *base,
                  size_t count,
                  size_t size,
                  int (*compare)(const void *, const void *))
{
  ::bms_stable_qsort(base, count, size, compare);
}

/* Everything in `::std` except the names declared here. */
namespace std {

using namespace ::std;

using ::blender::qsort;

/* These also leave the order of equal elements to the library, and have no
 * replacement here: a call does not compile. */
template<typename... Args> void nth_element(Args &&...) = delete;
template<typename... Args> void partial_sort(Args &&...) = delete;

template<::std::contiguous_iterator Iterator, typename Before = ::std::less<>>
void sort(Iterator first, Iterator last, Before before = {})
{
  ::bmesh_sys_sort::sort_objects(::std::to_address(first), size_t(last - first), before);
}

namespace ranges {

using namespace ::std::ranges;

template<typename... Args> void nth_element(Args &&...) = delete;
template<typename... Args> void partial_sort(Args &&...) = delete;

template<typename Range, typename Before = ::std::ranges::less>
  requires ::std::contiguous_iterator<::std::ranges::iterator_t<Range>>
void sort(Range &&range, Before before = {})
{
  ::bmesh_sys_sort::sort_objects(::std::to_address(::std::ranges::begin(range)),
                                 size_t(::std::ranges::distance(range)),
                                 before);
}

}  // namespace ranges
}  // namespace std
}  // namespace blender

#endif /* BMESH_SYS_STABLE_SORT_H */
