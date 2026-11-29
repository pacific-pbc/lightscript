// Cost of one count update on this Mac: plain, relaxed atomic, acq_rel atomic.
// Each loop does N increments then N decrements on one uncontended word.
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <time.h>

#define N 100000000L

static double now_ns(void) {
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return t.tv_sec * 1e9 + t.tv_nsec;
}

__attribute__((noinline)) static void plain(volatile int64_t *c) {
  for (long i = 0; i < N; i++) { *c = *c + 1; *c = *c - 1; }
}

__attribute__((noinline)) static void atomic_pair(_Atomic int64_t *c) {
  for (long i = 0; i < N; i++) {
    atomic_fetch_add_explicit(c, 1, memory_order_relaxed);
    atomic_fetch_sub_explicit(c, 1, memory_order_acq_rel);
  }
}

__attribute__((noinline)) static void atomic_relaxed(_Atomic int64_t *c) {
  for (long i = 0; i < N; i++) {
    atomic_fetch_add_explicit(c, 1, memory_order_relaxed);
    atomic_fetch_sub_explicit(c, 1, memory_order_relaxed);
  }
}

int main(void) {
  volatile int64_t p = 1;
  _Atomic int64_t a = 1;
  double t0 = now_ns();
  plain(&p);
  double t1 = now_ns();
  atomic_pair(&a);
  double t2 = now_ns();
  atomic_relaxed(&a);
  double t3 = now_ns();
  printf("plain inc+dec: %.2f ns\n", (t1 - t0) / N);
  printf("atomic relaxed inc + acq_rel dec (lsc today): %.2f ns\n", (t2 - t1) / N);
  printf("atomic relaxed inc + relaxed dec: %.2f ns\n", (t3 - t2) / N);
  printf("check %lld %lld\n", (long long)p, (long long)a);
  return 0;
}
