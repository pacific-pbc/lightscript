/* Baseline for print.lsc with the same system calls: LightScript writes
 * each number and its newline with separate write calls (runtime/print.lsc,
 * @lsc.print_int). This does the same, unbuffered, on the calling thread.
 * The difference from print.lsc is the thread handoff and runtime path. */
#include <stdio.h>
#include <unistd.h>

int main(void) {
  char text[24];
  for (long i = 0; i < 100000; i++) {
    int length = snprintf(text, sizeof text, "%ld", i);
    write(1, text, length);
    write(1, "\n", 1);
  }
  return 0;
}
