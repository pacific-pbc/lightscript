// 100,000 calls on a counter held by one goroutine, each request carrying
// its reply channel (bench/efficiency/service.lsc): Go's form of an actor.
package main

import (
	"fmt"
	"math"
)

type add struct {
	n     int
	reply chan int
}

func counter(requests <-chan add) {
	count := 0
	for r := range requests {
		r2 := count + r.n
		if r.n > 0 && r2 < count {
			r2 = math.MaxInt
		}
		count = r2
		r.reply <- count
	}
}

func main() {
	requests := make(chan add)
	go counter(requests)
	reply := make(chan int, 1)
	last := 0
	for i := 0; i < 100000; i++ {
		requests <- add{1, reply}
		last = <-reply
	}
	close(requests)
	fmt.Println(last)
}
