// 100,000 round trips between two goroutines over two channels of capacity
// 1, the replier waiting in a select of two receive arms
// (bench/efficiency/select_pingpong.lsc).
package main

import "fmt"

func pong(requests <-chan int, replies chan<- int, stop <-chan int, done chan<- struct{}) {
	open := true
	for open {
		select {
		case n, ok := <-requests:
			if ok {
				replies <- n
			} else {
				open = false
			}
		case <-stop:
			open = false
		}
	}
	close(done)
}

func main() {
	requests := make(chan int, 1)
	replies := make(chan int, 1)
	stop := make(chan int, 1)
	done := make(chan struct{})
	go pong(requests, replies, stop, done)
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
