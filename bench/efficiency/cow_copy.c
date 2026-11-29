/* Baseline for cow_copy.lsc: the same work with memcpy.
 * The source grows by doubling, as a LightScript list does. Each round
 * copies into a fresh buffer, writes element 0, and reads elements 0 and
 * n - 1. The empty asm statement makes each copy observable, so clang
 * cannot drop or shorten it. The checksum matches cow_copy.lsc. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(void) {
  long n = 1000000, capacity = 0, length = 0;
  long *base = 0;
  for (long i = 0; i < n; i++) {
    if (length == capacity) {
      capacity = capacity ? capacity * 2 : 4;
      base = realloc(base, capacity * sizeof(long));
    }
    base[length++] = i;
  }
  long total = 0;
  for (long round = 0; round < 100; round++) {
    long *copy = malloc(length * sizeof(long));
    memcpy(copy, base, length * sizeof(long));
    __asm__ volatile("" : : "r"(copy) : "memory");
    copy[0] = round;
    total += copy[0];
    total += copy[n - 1];
    free(copy);
  }
  printf("%ld\n", total);
  return 0;
}
