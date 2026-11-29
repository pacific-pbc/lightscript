/* 8 rounds of 200,000 small string allocations on one thread
 * (bench/efficiency/alloc_serial.lsc): malloc, format, measure, free. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "sat.h"

static long churn(long n) {
  (void)n;
  long total = 0;
  for (long i = 0; i < 200000; i++) {
    char *s = malloc(24);
    if (!s) return -1;
    snprintf(s, 24, "%ld", i);
    total = sat_add(total, (long)strlen(s));
    free(s);
  }
  return total;
}

int main(void) {
  long total = 0;
  for (long round = 0; round < 8; round++) total = sat_add(total, churn(round));
  printf("%ld\n", total);
  return 0;
}
