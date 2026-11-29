// 1,000,000 appends of 10 bytes to one string (bench/efficiency/concat.lsc).
// strings.Builder is the idiomatic form: `s += "..."` copies the whole
// string each time, which is quadratic.
package main

import (
	"fmt"
	"strings"
)

func main() {
	var s strings.Builder
	for i := 0; i < 1000000; i++ {
		s.WriteString("0123456789")
	}
	fmt.Println(s.Len())
}
