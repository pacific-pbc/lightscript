/* 100,000 threads, each started and joined in turn
 * (bench/efficiency/spawn.lsc). C has no green threads: an OS thread per
 * task. */
#include <pthread.h>
#include <stdio.h>
#include "sat.h"

struct job {
  long n, result;
};

static void *one(void *arg) {
  struct job *j = arg;
  j->result = j->n;
  return 0;
}

int main(void) {
  long total = 0;
  for (long i = 0; i < 100000; i++) {
    struct job j = {i, 0};
    pthread_t t;
    if (pthread_create(&t, 0, one, &j)) return 1;
    pthread_join(t, 0);
    total = sat_add(total, j.result);
  }
  printf("%ld\n", total);
  return 0;
}
