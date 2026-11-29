/* 10,000,000 integers summed by a loop whose limit comes from argc, so it
 * is not a constant (bench/efficiency/m25-while.lsc). */
#include <stdio.h>
#include "sat.h"

int main(int argc, char **argv) {
  (void)argv;
  long rounds = argc; /* the arguments after the program name, plus 1 */
  long limit = rounds * 10000000;
  long total = 0;
  for (long index = 0; index < limit; index++) total = sat_add(total, index);
  printf("%ld\n", total);
  return 0;
}
