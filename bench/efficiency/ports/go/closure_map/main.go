// 10 rounds of mapping x => x * 2 over 1,000,000 items into a new slice,
// through a generic Map with a closure (bench/efficiency/closure_map.lsc).
package main

import (
	"fmt"
	"math"
)

// satAdd is LightScript's `a.add(b, saturate)`: Go has no saturating add.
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

func Map[T, U any](xs []T, f func(T) U) []U {
	out := make([]U, len(xs))
	for i, x := range xs {
		out[i] = f(x)
	}
	return out
}

func main() {
	var xs []int
	for i := 0; i < 1000000; i++ {
		xs = append(xs, 7)
	}
	total := 0
	for round := 0; round < 10; round++ {
		doubled := Map(xs, func(x int) int { return x * 2 })
		for _, d := range doubled {
			total = satAdd(total, d)
		}
	}
	fmt.Println(total)
}
