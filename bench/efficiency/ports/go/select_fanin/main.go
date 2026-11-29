// 300,000 values from three producer goroutines, each taken by a select
// over three receive arms (bench/efficiency/select_fanin.lsc).
package main

import "fmt"

func produce(ch chan<- int, count int, done chan<- struct{}) {
	for i := 0; i < count; i++ {
		ch <- i
	}
	close(done)
}

func main() {
	a := make(chan int, 16)
	b := make(chan int, 16)
	c := make(chan int, 16)
	da := make(chan struct{})
	db := make(chan struct{})
	dc := make(chan struct{})
	go produce(a, 100000, da)
	go produce(b, 100000, db)
	go produce(c, 100000, dc)
	sum := 0
	for n := 0; n < 300000; n++ {
		select {
		case v := <-a:
			sum += v
		case v := <-b:
			sum += v
		case v := <-c:
			sum += v
		}
	}
	<-da
	<-db
	<-dc
	fmt.Println(sum)
}
