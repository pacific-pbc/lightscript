/* Baseline for print.lsc: 100,000 lines through buffered stdio. */
#include <stdio.h>

int main(void) {
  for (long i = 0; i < 100000; i++) printf("%ld\n", i);
  return 0;
}
