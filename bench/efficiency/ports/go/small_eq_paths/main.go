// Structural == on small values, 2,000,000 times each
// (bench/efficiency/small_eq_paths.lsc), written as Go is written:
// slices.Equal for paths, an Equal method for the struct. Each pass compares
// xs[k] with ys[k] for k = i & 1, as the lsc program does, so no compiler
// can hoist the compare out of the loop.
package main

import (
	"fmt"
	"math"
	"slices"
	"time"
)

type Spot struct {
	depth int
	key   string
	path  []int
}

func (a Spot) Equal(b Spot) bool {
	return a.depth == b.depth && a.key == b.key && slices.Equal(a.path, b.path)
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

// A path of `length` items, built by appends, so two calls give two buffers.
func path(length, last int) []int {
	var out []int
	for i := 1; i < length; i++ {
		out = append(out, i)
	}
	return append(out, last)
}

// Two separate paths, equal to each other.
func paths(length, last int) [][]int {
	return [][]int{path(length, last), path(length, last)}
}

func eqPaths(name string, xs, ys [][]int, count int) {
	started := time.Now()
	total := 0
	for i := 0; i < count; i++ {
		k := i & 1
		if slices.Equal(xs[k], ys[k]) {
			total = satAdd(total, 1)
		}
	}
	ms := time.Since(started).Milliseconds()
	fmt.Printf("%s true=%d ms=%d\n", name, total, ms)
}

func eqSpots(name string, xs, ys []Spot, count int) {
	started := time.Now()
	total := 0
	for i := 0; i < count; i++ {
		k := i & 1
		if xs[k].Equal(ys[k]) {
			total = satAdd(total, 1)
		}
	}
	ms := time.Since(started).Milliseconds()
	fmt.Printf("%s true=%d ms=%d\n", name, total, ms)
}

func main() {
	count := 2_000_000
	eqPaths("path1_equal", paths(1, 9), paths(1, 9), count)
	eqPaths("path2_equal", paths(2, 9), paths(2, 9), count)
	eqPaths("path4_equal", paths(4, 9), paths(4, 9), count)
	eqPaths("path8_equal", paths(8, 9), paths(8, 9), count)
	eqPaths("path8_last_differs", paths(8, 9), paths(8, 7), count)
	shared := paths(8, 9)
	eqPaths("path8_same_buffer", shared, shared, count)
	k1, k2 := "k", "ke"
	eqSpots(
		"spot_equal",
		[]Spot{{3, k1 + "ey", path(4, 9)}, {3, k1 + "ey", path(4, 9)}},
		[]Spot{{3, k2 + "y", path(4, 9)}, {3, k2 + "y", path(4, 9)}},
		count,
	)
}
