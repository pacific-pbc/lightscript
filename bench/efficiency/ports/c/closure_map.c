/* 10 rounds of mapping x => x * 2 over 1,000,000 items into a new array,
 * through a function pointer (bench/efficiency/closure_map.lsc). */
#include <stdio.h>
#include <stdlib.h>
#include "sat.h"

static long twice(long x) { return x * 2; }

static long *map(const long *xs, long n, long (*f)(long)) {
  long *out = malloc(n * sizeof(long));
  if (!out) return 0;
  for (long i = 0; i < n; i++) out[i] = f(xs[i]);
  return out;
}

int main(void) {
  long capacity = 0, length = 0;
  long *xs = 0;
  for (long i = 0; i < 1000000; i++) {
    if (length == capacity) {
      capacity = capacity ? capacity * 2 : 4;
      xs = realloc(xs, capacity * sizeof(long));
      if (!xs) return 1;
    }
    xs[length++] = 7;
  }
  long total = 0;
  for (long round = 0; round < 10; round++) {
    long *doubled = map(xs, length, twice);
    if (!doubled) return 1;
    for (long i = 0; i < length; i++) total = sat_add(total, doubled[i]);
    free(doubled);
  }
  printf("%ld\n", total);
  free(xs);
  return 0;
}
