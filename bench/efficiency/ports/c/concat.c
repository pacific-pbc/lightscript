/* 1,000,000 appends of 10 bytes to one doubling buffer
 * (bench/efficiency/concat.lsc). */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(void) {
  size_t capacity = 0, length = 0;
  char *s = 0;
  for (long i = 0; i < 1000000; i++) {
    if (length + 10 > capacity) {
      capacity = capacity ? capacity * 2 : 16;
      s = realloc(s, capacity);
      if (!s) return 1;
    }
    memcpy(s + length, "0123456789", 10);
    length += 10;
  }
  printf("%zu\n", length);
  free(s);
  return 0;
}
