// bench/efficiency/read_split.lsc in Go as Go is written: os.ReadFile with
// utf8.Valid (one read and a UTF-8 check) and strings.Split, five times
// each; the rows are the medians.
package main

import (
	"fmt"
	"os"
	"slices"
	"strings"
	"time"
	"unicode/utf8"
)

func median(xs []int64) int64 {
	slices.Sort(xs)
	return xs[len(xs)/2]
}

func main() {
	if len(os.Args) < 2 {
		fmt.Fprintln(os.Stderr, "expected input path")
		os.Exit(1)
	}
	path := os.Args[1]
	var readMs, splitMs []int64
	bytes, lines := 0, 0
	for round := 0; round < 5; round++ {
		started := time.Now()
		data, err := os.ReadFile(path)
		if err != nil || !utf8.Valid(data) {
			fmt.Fprintln(os.Stderr, "read failed")
			os.Exit(1)
		}
		source := string(data)
		read := time.Now()
		parts := strings.Split(source, "\n")
		split := time.Now()
		readMs = append(readMs, read.Sub(started).Milliseconds())
		splitMs = append(splitMs, split.Sub(read).Milliseconds())
		bytes = len(source)
		lines = len(parts)
	}
	fmt.Printf("bytes=%d\n", bytes)
	fmt.Printf("lines=%d\n", lines)
	fmt.Printf("read_ms=%d\n", median(readMs))
	fmt.Printf("split_ms=%d\n", median(splitMs))
}
