// 100 full copies of an 8 MB slice with slices.Clone, each written and read
// (bench/efficiency/cow_copy.lsc).
package main

import (
	"fmt"
	"math"
	"slices"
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
	var base []int
	for i := 0; i < 1000000; i++ {
		base = append(base, i)
	}
	total := 0
	for round := 0; round < 100; round++ {
		c := slices.Clone(base)
		if len(c) > 0 {
			c[0] = round
			total = satAdd(total, c[0])
		}
		last := 0
		if len(c) > 999999 {
			last = c[999999]
		}
		total = satAdd(total, last)
	}
	fmt.Println(total)
}
