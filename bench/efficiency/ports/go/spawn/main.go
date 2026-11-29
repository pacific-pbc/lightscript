// 100,000 goroutines, each started and waited in turn through a channel
// (bench/efficiency/spawn.lsc).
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

func one(n int) int { return n }

func main() {
	total := 0
	for i := 0; i < 100000; i++ {
		done := make(chan int, 1)
		go func() { done <- one(i) }()
		total = satAdd(total, <-done)
	}
	fmt.Println(total)
}
