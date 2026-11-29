// 8 rounds of 200,000 small string allocations on one goroutine
// (bench/efficiency/alloc_serial.lsc).
package main

import (
	"fmt"
	"math"
	"strconv"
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

func churn(n int) int {
	total := 0
	for i := 0; i < 200000; i++ {
		s := strconv.Itoa(i)
		total = satAdd(total, len(s))
	}
	return total
}

func main() {
	total := 0
	for round := 0; round < 8; round++ {
		total = satAdd(total, churn(round))
	}
	fmt.Println(total)
}
