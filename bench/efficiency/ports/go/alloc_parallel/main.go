// 8 goroutines, each making 200,000 small string allocations at once
// (bench/efficiency/alloc_parallel.lsc).
package main

import (
	"fmt"
	"math"
	"strconv"
	"sync"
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
	var parts [8]int
	var wg sync.WaitGroup
	for t := 0; t < 8; t++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			parts[t] = churn(t + 1)
		}()
	}
	wg.Wait()
	total := 0
	for _, part := range parts {
		total = satAdd(total, part)
	}
	fmt.Println(total)
}
