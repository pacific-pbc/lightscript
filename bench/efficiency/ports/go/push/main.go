// 1,000,000 appends to a slice, then a sum (bench/efficiency/push.lsc).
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
	var xs []int
	for i := 0; i < 1000000; i++ {
		xs = append(xs, i)
	}
	total := 0
	for _, value := range xs {
		total = satAdd(total, value)
	}
	fmt.Println(total)
}
