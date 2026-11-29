// 100,000 iterations of a goroutine A computing one(i) and a continuation
// goroutine B that waits for A and adds 1; main waits for B
// (bench/efficiency/then.lsc). Go has no continuations: B is a goroutine.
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
		first := make(chan int, 1)
		go func() { first <- one(i) }()
		next := make(chan int, 1)
		go func() { next <- satAdd(<-first, 1) }()
		total = satAdd(total, <-next)
	}
	fmt.Println(total)
}
