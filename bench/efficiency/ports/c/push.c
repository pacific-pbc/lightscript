/* 1,000,000 pushes to a doubling array, then a sum
 * (bench/efficiency/push.lsc). */
#include <stdio.h>
#include <stdlib.h>
#include "sat.h"

int main(void) {
  long capacity = 0, length = 0;
  long *xs = 0;
  for (long i = 0; i < 1000000; i++) {
    if (length == capacity) {
      capacity = capacity ? capacity * 2 : 4;
      xs = realloc(xs, capacity * sizeof(long));
      if (!xs) return 1;
    }
    xs[length++] = i;
  }
  long total = 0;
  for (long i = 0; i < length; i++) total = sat_add(total, xs[i]);
  printf("%ld\n", total);
  free(xs);
  return 0;
}
