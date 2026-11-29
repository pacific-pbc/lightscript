/* 300,000 values from three producer threads, each taken by a select over
 * three receive arms (bench/efficiency/select_fanin.lsc). chan.h models
 * select. */
#include <pthread.h>
#include <stdio.h>
#include "chan.h"
#include "sat.h"

static struct chan ch[3];

static void *produce(void *arg) {
  struct chan *c = arg;
  for (long i = 0; i < 100000; i++) chan_send(c, i);
  return 0;
}

int main(void) {
  pthread_t t[3];
  struct chan *arms[3];
  for (int k = 0; k < 3; k++) {
    chan_init(&ch[k], 16);
    arms[k] = &ch[k];
  }
  for (int k = 0; k < 3; k++)
    if (pthread_create(&t[k], 0, produce, &ch[k])) return 1;
  long sum = 0;
  for (long n = 0; n < 300000; n++) {
    long v;
    int ok;
    chan_select(arms, 3, &v, &ok);
    sum = sat_add(sum, ok ? v : 0);
  }
  for (int k = 0; k < 3; k++) pthread_join(t[k], 0);
  printf("%ld\n", sum);
  return 0;
}
