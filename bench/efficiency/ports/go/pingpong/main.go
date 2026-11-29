// 100,000 round trips between two goroutines over two channels of capacity
// 1 (bench/efficiency/pingpong.lsc).
package main

import "fmt"

func pong(requests <-chan int, replies chan<- int, done chan<- struct{}) {
	for n := range requests {
		replies <- n
	}
	close(done)
}

func main() {
	requests := make(chan int, 1)
	replies := make(chan int, 1)
	done := make(chan struct{})
	go pong(requests, replies, done)
	i := 0
	for i < 100000 {
		requests <- i
		<-replies
		i++
	}
	close(requests)
	<-done
	fmt.Println(i)
}
