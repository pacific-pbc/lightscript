/* 100,000 round trips between two threads over two channels of capacity 1,
 * the replier waiting in a select of two receive arms
 * (bench/efficiency/select_pingpong.lsc). chan.h models select. */
#include <pthread.h>
#include <stdio.h>
#include "chan.h"

static struct chan requests, replies, stop;

static void *pong(void *arg) {
  (void)arg;
  struct chan *arms[2] = {&requests, &stop};
  for (;;) {
    long n;
    int ok;
    int which = chan_select(arms, 2, &n, &ok);
    if (which == 1 || !ok) return 0;
    chan_send(&replies, n);
  }
}

int main(void) {
  chan_init(&requests, 1);
  chan_init(&replies, 1);
  chan_init(&stop, 1);
  pthread_t worker;
  if (pthread_create(&worker, 0, pong, 0)) return 1;
  long i = 0;
  while (i < 100000) {
    chan_send(&requests, i);
    struct chan *arm[1] = {&replies};
    long v;
    int ok;
    chan_select(arm, 1, &v, &ok);
    i++;
  }
  chan_close(&requests);
  pthread_join(worker, 0);
  printf("%ld\n", i);
  return 0;
}
