/* Saturating 64-bit add, as LightScript's `a.add(b, saturate)`. */
#ifndef SAT_H
#define SAT_H
#include <limits.h>

static inline long sat_add(long a, long b) {
  long r;
  if (__builtin_add_overflow(a, b, &r)) return b > 0 ? LONG_MAX : LONG_MIN;
  return r;
}
#endif
