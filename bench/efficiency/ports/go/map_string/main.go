// 200,000 inserts, then 200,000 lookups, with string keys, in Go's built-in
// map (bench/efficiency/map_string.lsc).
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

func main() {
	m := map[string]int{}
	for i := 0; i < 200000; i++ {
		m["key-"+strconv.Itoa(i)] = i
	}
	total := 0
	for i := 0; i < 200000; i++ {
		total = satAdd(total, m["key-"+strconv.Itoa(i)])
	}
	fmt.Println(total)
}
