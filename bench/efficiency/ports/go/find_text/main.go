// bench/efficiency/find_text.lsc in Go as Go is written: the same
// generated files, then strings.Contains of each part in each file, five
// times; contains_ms is the median. Then 20 searches of 1 MB of "a" for
// 80 bytes of "a" with one "b" in the middle (periodic_ms).
package main

import (
	"fmt"
	"os"
	"sort"
	"strings"
	"time"
)

// The LCG's next state: (s * 1103515245 + 12345) mod 2^31.
func next(s int64) int64 {
	return (s*1103515245 + 12345) & 2147483647
}

func line(a, c int64) string {
	n := a % 1000
	kind := c / 256 % 16
	switch {
	case kind < 3:
		return fmt.Sprintf("import lib/pkg%d/mod.lsc", n)
	case kind == 3:
		return ""
	case kind == 4:
		return fmt.Sprintf("  label = \"café 日本 x\" + s%d", n)
	case kind == 5:
		return fmt.Sprintf("  // see tools/testrunner/case%d.md", n)
	case kind == 6:
		return fmt.Sprintf("  path = \"fixtures/data%d.json\"", n)
	}
	return fmt.Sprintf("  let v%d = compute(v%d, \"text\")", n, n+1)
}

func generate(seed int64, count, lines int) []string {
	files := make([]string, 0, count)
	s := seed
	for f := 0; f < count; f++ {
		out := make([]string, 0, lines)
		for i := 0; i < lines; i++ {
			s = next(s)
			a := s
			s = next(s)
			out = append(out, line(a, s))
		}
		files = append(files, strings.Join(out, "\n"))
	}
	return files
}

func median(xs []int64) int64 {
	sort.Slice(xs, func(i, j int) bool { return xs[i] < xs[j] })
	return xs[len(xs)/2]
}

func main() {
	files := generate(12345+int64(len(os.Args)-1), 500, 300)
	parts := []string{
		"lib/pkg7/mod.lsc",
		"lib/pkg999/mod.lsc",
		"tools/testrunner/case12.md",
		"fixtures/data5.json",
		"fixtures/data1000.json",
		"lib/testrunner/affected.lsc",
		"project-a/apps/main.lsc",
		"日本語",
		"compute(v0,",
		"import lib/pkg42/mod.lsc",
		"testrunner_affected",
		"\"text\")\n  let v999 ",
	}
	bytes := 0
	for _, f := range files {
		bytes += len(f)
	}
	containsMs := []int64{}
	found := 0
	for round := 0; round < 5; round++ {
		started := time.Now()
		hits := 0
		for _, part := range parts {
			for _, text := range files {
				if strings.Contains(text, part) {
					hits++
				}
			}
		}
		containsMs = append(containsMs, time.Since(started).Milliseconds())
		found = hits
	}
	long := strings.Repeat("a", 1000000)
	periodicPart := strings.Repeat("a", 40) + "b" + strings.Repeat("a", 39)
	started := time.Now()
	periodicFound := 0
	for n := 0; n < 20; n++ {
		if strings.Contains(long, periodicPart) {
			periodicFound++
		}
	}
	periodicMs := time.Since(started).Milliseconds()
	fmt.Printf("bytes=%d\n", bytes)
	fmt.Printf("found=%d\n", found)
	fmt.Printf("periodic_found=%d\n", periodicFound)
	fmt.Printf("contains_ms=%d\n", median(containsMs))
	fmt.Printf("periodic_ms=%d\n", periodicMs)
}
