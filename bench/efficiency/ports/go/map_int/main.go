// 200,000 inserts, then 200,000 lookups, with int keys, in Go's built-in
// map (bench/efficiency/map_int.lsc).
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

func main() {
	m := map[int]int{}
	for i := 0; i < 200000; i++ {
		m[i] = i
	}
	total := 0
	for i := 0; i < 200000; i++ {
		total = satAdd(total, m[i])
	}
	fmt.Println(total)
}
