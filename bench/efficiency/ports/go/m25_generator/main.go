// 10,000,000 integers summed through a generator: an iter.Seq, Go's
// range-over-func (bench/efficiency/m25-generator.lsc).
package main

import (
	"fmt"
	"iter"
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

func numbers(limit int) iter.Seq[int] {
	return func(yield func(int) bool) {
		for index := 0; index < limit; index++ {
			if !yield(index) {
				return
			}
		}
	}
}

func main() {
	rounds := satAdd(len(os.Args)-1, 1)
	limit := rounds * 10000000
	total := 0
	for value := range numbers(limit) {
		total = satAdd(total, value)
	}
	fmt.Println(total)
}
