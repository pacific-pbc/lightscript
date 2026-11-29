// The loops of bench/efficiency/field_read.lsc, written as Go is written:
// each readN takes its struct by value and reads one field.
package main

import (
	"fmt"
	"math"
	"time"
)

type F0 struct{ n int }

type F4 struct {
	n          int
	a, b, c, d string
}

type F16 struct {
	n                                              int
	a, b, c, d, e, f, g, h, i, j, k, l, m, o, p, q string
}

func satAdd(a, b int) int {
	r := a + b
	if b > 0 && r < a {
		return math.MaxInt
	}
	if b < 0 && r > a {
		return math.MinInt
	}
	return r
}

func str(n int) string { return fmt.Sprintf("buffer %d", n) }

func read0(s F0, count int) int64 {
	started := time.Now()
	total := 0
	for i := 0; i < count; i++ {
		total = satAdd(total, s.n)
	}
	fmt.Printf("read0 total=%d\n", total)
	return time.Since(started).Milliseconds()
}

func read4(s F4, count int) int64 {
	started := time.Now()
	total := 0
	for i := 0; i < count; i++ {
		total = satAdd(total, s.n)
	}
	fmt.Printf("read4 total=%d\n", total)
	return time.Since(started).Milliseconds()
}

func read16(s F16, count int) int64 {
	started := time.Now()
	total := 0
	for i := 0; i < count; i++ {
		total = satAdd(total, s.n)
	}
	fmt.Printf("read16 total=%d\n", total)
	return time.Since(started).Milliseconds()
}

func main() {
	count := 10_000_000
	fmt.Printf("field_read0_ms=%d\n", read0(F0{n: 1}, count))
	fmt.Printf("field_read4_ms=%d\n", read4(F4{n: 1, a: str(1), b: str(2), c: str(3), d: str(4)}, count))
	fmt.Printf("field_read16_ms=%d\n", read16(F16{
		n: 1, a: str(1), b: str(2), c: str(3), d: str(4),
		e: str(5), f: str(6), g: str(7), h: str(8),
		i: str(9), j: str(10), k: str(11), l: str(12),
		m: str(13), o: str(14), p: str(15), q: str(16),
	}, count))
}
