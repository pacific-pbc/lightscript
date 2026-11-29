// The loops of bench/efficiency/value_copy.lsc, written as Go is written:
// each union is an interface with a marker method, `c = u` copies the
// interface value (two words), and passN takes it by value.
package main

import (
	"fmt"
	"math"
	"time"
)

type S0 struct{ n int }

type S1 struct{ a string }

type S4 struct{ a, b, c, d string }

type S16 struct{ a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p string }

type Other struct{ n int }

type U0 interface{ isU0() }

type U1 interface{ isU1() }

type U4 interface{ isU4() }

type U16 interface{ isU16() }

func (S0) isU0()     {}
func (S1) isU1()     {}
func (S4) isU4()     {}
func (S16) isU16()   {}
func (Other) isU0()  {}
func (Other) isU1()  {}
func (Other) isU4()  {}
func (Other) isU16() {}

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

func pass0(u U0) int {
	if _, ok := u.(Other); ok {
		return 0
	}
	return 1
}

func pass1(u U1) int {
	if _, ok := u.(Other); ok {
		return 0
	}
	return 1
}

func pass4(u U4) int {
	if _, ok := u.(Other); ok {
		return 0
	}
	return 1
}

func pass16(u U16) int {
	if _, ok := u.(Other); ok {
		return 0
	}
	return 1
}

// A heap string of its own, so each field has a separate buffer.
func str(n int) string { return fmt.Sprintf("buffer %d", n) }

func copy0(u U0, count int) int64 {
	started := time.Now()
	total := 0
	for i := 0; i < count; i++ {
		c := u
		if _, ok := c.(S0); ok {
			total = satAdd(total, 1)
		}
	}
	fmt.Printf("copy0 total=%d\n", total)
	return time.Since(started).Milliseconds()
}

func copy1(u U1, count int) int64 {
	started := time.Now()
	total := 0
	for i := 0; i < count; i++ {
		c := u
		if _, ok := c.(S1); ok {
			total = satAdd(total, 1)
		}
	}
	fmt.Printf("copy1 total=%d\n", total)
	return time.Since(started).Milliseconds()
}

func copy4(u U4, count int) int64 {
	started := time.Now()
	total := 0
	for i := 0; i < count; i++ {
		c := u
		if _, ok := c.(S4); ok {
			total = satAdd(total, 1)
		}
	}
	fmt.Printf("copy4 total=%d\n", total)
	return time.Since(started).Milliseconds()
}

func copy16(u U16, count int) int64 {
	started := time.Now()
	total := 0
	for i := 0; i < count; i++ {
		c := u
		if _, ok := c.(S16); ok {
			total = satAdd(total, 1)
		}
	}
	fmt.Printf("copy16 total=%d\n", total)
	return time.Since(started).Milliseconds()
}

func call0(u U0, count int) int64 {
	started := time.Now()
	total := 0
	for i := 0; i < count; i++ {
		total = satAdd(total, pass0(u))
	}
	fmt.Printf("call0 total=%d\n", total)
	return time.Since(started).Milliseconds()
}

func call1(u U1, count int) int64 {
	started := time.Now()
	total := 0
	for i := 0; i < count; i++ {
		total = satAdd(total, pass1(u))
	}
	fmt.Printf("call1 total=%d\n", total)
	return time.Since(started).Milliseconds()
}

func call4(u U4, count int) int64 {
	started := time.Now()
	total := 0
	for i := 0; i < count; i++ {
		total = satAdd(total, pass4(u))
	}
	fmt.Printf("call4 total=%d\n", total)
	return time.Since(started).Milliseconds()
}

func call16(u U16, count int) int64 {
	started := time.Now()
	total := 0
	for i := 0; i < count; i++ {
		total = satAdd(total, pass16(u))
	}
	fmt.Printf("call16 total=%d\n", total)
	return time.Since(started).Milliseconds()
}

func main() {
	count := 10_000_000
	var u0 U0 = S0{n: 1}
	var u1 U1 = S1{a: str(1)}
	var u4 U4 = S4{a: str(1), b: str(2), c: str(3), d: str(4)}
	var u16 U16 = S16{
		a: str(1), b: str(2), c: str(3), d: str(4),
		e: str(5), f: str(6), g: str(7), h: str(8),
		i: str(9), j: str(10), k: str(11), l: str(12),
		m: str(13), n: str(14), o: str(15), p: str(16),
	}
	fmt.Printf("copy0_ms=%d\n", copy0(u0, count))
	fmt.Printf("copy1_ms=%d\n", copy1(u1, count))
	fmt.Printf("copy4_ms=%d\n", copy4(u4, count))
	fmt.Printf("copy16_ms=%d\n", copy16(u16, count))
	fmt.Printf("call0_ms=%d\n", call0(u0, count))
	fmt.Printf("call1_ms=%d\n", call1(u1, count))
	fmt.Printf("call4_ms=%d\n", call4(u4, count))
	fmt.Printf("call16_ms=%d\n", call16(u16, count))
}
