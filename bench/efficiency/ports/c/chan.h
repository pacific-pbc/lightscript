/* Bounded channels for the select ports (select_pingpong.c,
 * select_fanin.c). C has no channels or `select`: every channel shares one
 * mutex and one condition variable (a hub), a send waits while its channel
 * is full, and chan_select locks the hub, scans its channels in order for
 * one that holds a value (or is closed), and waits on the condition
 * variable when none does. Every state change broadcasts. That is the
 * smallest correct select over pthreads, not the fastest. */
#ifndef CHAN_H
#define CHAN_H
#include <pthread.h>
#include <stdlib.h>

static pthread_mutex_t hub_mu = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t hub_cv = PTHREAD_COND_INITIALIZER;

struct chan {
  long *buf;
  int cap, head, len, closed;
};

static void chan_init(struct chan *c, int cap) {
  c->buf = malloc(sizeof(long) * cap);
  c->cap = cap;
  c->head = c->len = c->closed = 0;
}

static void chan_send(struct chan *c, long v) {
  pthread_mutex_lock(&hub_mu);
  while (c->len == c->cap) pthread_cond_wait(&hub_cv, &hub_mu);
  c->buf[(c->head + c->len++) % c->cap] = v;
  pthread_cond_broadcast(&hub_cv);
  pthread_mutex_unlock(&hub_mu);
}

static void chan_close(struct chan *c) {
  pthread_mutex_lock(&hub_mu);
  c->closed = 1;
  pthread_cond_broadcast(&hub_cv);
  pthread_mutex_unlock(&hub_mu);
}

/* Waits until one of cs[0..n) holds a value or is closed and empty; takes
 * the value of the first ready channel in order. Returns its index, and
 * sets *ok to 0 when that channel was closed (no value). */
static int chan_select(struct chan **cs, int n, long *v, int *ok) {
  pthread_mutex_lock(&hub_mu);
  for (;;) {
    for (int i = 0; i < n; i++) {
      struct chan *c = cs[i];
      if (c->len > 0) {
        *v = c->buf[c->head];
        c->head = (c->head + 1) % c->cap;
        c->len--;
        *ok = 1;
        pthread_cond_broadcast(&hub_cv);
        pthread_mutex_unlock(&hub_mu);
        return i;
      }
      if (c->closed) {
        *ok = 0;
        pthread_mutex_unlock(&hub_mu);
        return i;
      }
    }
    pthread_cond_wait(&hub_cv, &hub_mu);
  }
}
#endif
