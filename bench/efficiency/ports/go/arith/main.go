// 100,000,000 saturating adds (bench/efficiency/arith.lsc).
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
	total := 0
	for i := 0; i < 100000000; i++ {
		total = satAdd(total, i)
	}
	fmt.Println(total)
}
