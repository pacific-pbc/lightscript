// 10,000,000 integers summed by a loop whose limit comes from the argument
// count, so it is not a constant (bench/efficiency/m25-while.lsc).
package main

import (
	"fmt"
	"math"
	"os"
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
	rounds := satAdd(len(os.Args)-1, 1)
	limit := rounds * 10000000
	total := 0
	for index := 0; index < limit; index++ {
		total = satAdd(total, index)
	}
	fmt.Println(total)
}
