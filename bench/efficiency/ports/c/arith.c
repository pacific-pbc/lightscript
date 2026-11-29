/* 100,000,000 saturating adds (bench/efficiency/arith.lsc). */
#include <stdio.h>
#include "sat.h"

int main(void) {
  long total = 0;
  for (long i = 0; i < 100000000; i++) total = sat_add(total, i);
  printf("%ld\n", total);
  return 0;
}
