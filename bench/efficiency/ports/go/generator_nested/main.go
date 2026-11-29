// 10,000,000 integers through nested generators, each an iter.Seq, Go's
// range-over-func, as m25_generator's is, with a `continue` and a `break`
// in the inner loop (bench/efficiency/generator_nested.lsc).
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
	outer := rounds * 1000
	total := 0
	for a := range numbers(outer) {
		for b := range numbers(10001) {
			if b == 10000 {
				break
			}
			if b&7 == 3 {
				continue
			}
			total = satAdd(total, a^b)
		}
	}
	fmt.Println(total)
}
