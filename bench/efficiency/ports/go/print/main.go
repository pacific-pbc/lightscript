// 100,000 lines through fmt.Println, Go's default print: one write per line
// (bench/efficiency/print.lsc).
package main

import "fmt"

func main() {
	for i := 0; i < 100000; i++ {
		fmt.Println(i)
	}
}
