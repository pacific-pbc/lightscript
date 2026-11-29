/* 100,000 iterations of a thread A computing one(i) and a continuation
 * thread B that joins A and adds 1; main joins B
 * (bench/efficiency/then.lsc). OS threads, as C has no green threads. */
#include <pthread.h>
#include <stdio.h>
#include "sat.h"

struct job {
  long n, result;
  pthread_t first;
};

static void *one(void *arg) {
  struct job *j = arg;
  j->result = j->n;
  return 0;
}

static void *next(void *arg) {
  struct job *j = arg;
  pthread_join(j->first, 0);
  j->result = sat_add(j->result, 1);
  return 0;
}

int main(void) {
  long total = 0;
  for (long i = 0; i < 100000; i++) {
    struct job j = {i, 0, 0};
    pthread_t second;
    if (pthread_create(&j.first, 0, one, &j)) return 1;
    if (pthread_create(&second, 0, next, &j)) return 1;
    pthread_join(second, 0);
    total = sat_add(total, j.result);
  }
  printf("%ld\n", total);
  return 0;
}
