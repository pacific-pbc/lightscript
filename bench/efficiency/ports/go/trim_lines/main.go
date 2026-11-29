// bench/efficiency/trim_lines.lsc in Go as Go is written: the same
// generated text, strings.Split, then strings.TrimSpace and
// strings.HasPrefix on each line, five times each; the rows are the
// medians. TrimSpace strips Unicode White_Space at both ends, as lsc's trim
// does: it is strings.TrimFunc(s, unicode.IsSpace) behind an ASCII fast
// path, and unicode.IsSpace is the White_Space property.
//
// The non-ASCII text is spelled as UTF-8 bytes, so the source stays ASCII
// (Go refuses a literal U+FEFF in a file): \xc3\xa9 is U+00E9,
// \xe6\x97\xa5\xe6\x9c\xac U+65E5 U+672C, \xe2\x80\x8b U+200B,
// \xe3\x80\x80 U+3000, \xef\xbb\xbf U+FEFF, \xc2\xa0 U+00A0,
// \xe2\x80\x83 U+2003 and \xc2\x85 U+0085.
package main

import (
	"fmt"
	"os"
	"slices"
	"strings"
	"time"
)

func median(xs []int64) int64 {
	slices.Sort(xs)
	return xs[len(xs)/2]
}

// The LCG's next state: (s * 1103515245 + 12345) mod 2^31.
func next(s int64) int64 {
	return (s*1103515245 + 12345) & 2147483647
}

func body(a, c int64) string {
	n := a % 100000
	switch c / 256 % 20 {
	case 0, 1:
		return fmt.Sprintf("import pkg/mod%d", n)
	case 2:
		return fmt.Sprintf("import\tnot/counted%d", n)
	case 3:
		return ""
	case 4:
		return fmt.Sprintf("label = \"caf\xc3\xa9 \xe6\x97\xa5\xe6\x9c\xac\xe2\x80\x8b\xe3\x80\x80x\" + s%d", n)
	case 5:
		return fmt.Sprintf("\xef\xbb\xbfimport hidden%d", n)
	case 6:
		return fmt.Sprintf("// import %d", n)
	}
	return fmt.Sprintf("let v%d = compute(v%d, \"text\")", n, n+1)
}

func generate(seed int64, count int) string {
	leads := []string{"", "  ", "    ", "\t", "\t\t", " \t ", "\xe3\x80\x80", "\xc2\xa0\xe2\x80\x83"}
	trails := []string{"", " ", "   ", "\t", " \t", "\xc2\xa0", "\xe3\x80\x80\xc2\x85", " \r"}
	lines := make([]string, 0, count)
	s := seed
	for i := 0; i < count; i++ {
		s = next(s)
		a := s
		s = next(s)
		b := s
		s = next(s)
		c := s
		lines = append(lines, leads[a/256%8]+body(a, c)+trails[b/256%8])
	}
	return strings.Join(lines, "\n")
}

func main() {
	text := generate(12345+int64(len(os.Args)-1), 850000)
	var splitMs, trimMs, totalMs []int64
	lines, imports, trimmed := 0, 0, 0
	for round := 0; round < 5; round++ {
		started := time.Now()
		parts := strings.Split(text, "\n")
		split := time.Now()
		found, kept := 0, 0
		for _, line := range parts {
			t := strings.TrimSpace(line)
			if strings.HasPrefix(t, "import ") {
				found++
			}
			kept += len(t)
		}
		done := time.Now()
		splitMs = append(splitMs, split.Sub(started).Milliseconds())
		trimMs = append(trimMs, done.Sub(split).Milliseconds())
		totalMs = append(totalMs, done.Sub(started).Milliseconds())
		lines = len(parts)
		imports = found
		trimmed = kept
	}
	fmt.Printf("bytes=%d\n", len(text))
	fmt.Printf("lines=%d\n", lines)
	fmt.Printf("imports=%d\n", imports)
	fmt.Printf("trimmed_bytes=%d\n", trimmed)
	fmt.Printf("split_ms=%d\n", median(splitMs))
	fmt.Printf("trim_ms=%d\n", median(trimMs))
	fmt.Printf("total_ms=%d\n", median(totalMs))
}
