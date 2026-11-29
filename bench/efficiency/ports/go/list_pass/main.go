// Pass a 1,000-item slice 1,000,000 times (bench/efficiency/list_pass.lsc):
// a Go slice passes as its three-word header.
package main

import (
	"fmt"
	"math"
	"time"
)

func first(xs []int) int {
	if len(xs) == 0 {
		return 0
	}
	return xs[0]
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

func main() {
	var xs []int
	for i := 0; i < 1000; i++ {
		xs = append(xs, i)
	}
	started := time.Now()
	total := 0
	for n := 0; n < 1_000_000; n++ {
		total = satAdd(total, first(xs))
	}
	fmt.Printf("total=%d\n", total)
	fmt.Printf("list_pass_ms=%d\n", time.Since(started).Milliseconds())
}
