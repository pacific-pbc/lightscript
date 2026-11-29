/* 8 threads, each making 200,000 small string allocations at once
 * (bench/efficiency/alloc_parallel.lsc), with glibc malloc's per-thread
 * arenas. */
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "sat.h"

static void *churn(void *arg) {
  long *result = arg;
  long total = 0;
  for (long i = 0; i < 200000; i++) {
    char *s = malloc(24);
    if (!s) {
      *result = -1;
      return 0;
    }
    snprintf(s, 24, "%ld", i);
    total = sat_add(total, (long)strlen(s));
    free(s);
  }
  *result = total;
  return 0;
}

int main(void) {
  pthread_t threads[8];
  long parts[8];
  for (int t = 0; t < 8; t++)
    if (pthread_create(&threads[t], 0, churn, &parts[t])) return 1;
  for (int t = 0; t < 8; t++) pthread_join(threads[t], 0);
  long total = 0;
  for (int t = 0; t < 8; t++) total = sat_add(total, parts[t]);
  printf("%ld\n", total);
  return 0;
}
