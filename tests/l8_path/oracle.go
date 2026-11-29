// Go's path and path/filepath as an oracle for lsc/path (docs/l8-path.md):
// for each line of the corpus on standard input, the answers lsc/path
// should give, in the form tests/l8_path/answers.lsc prints them. Go is
// not on every machine that runs the tests, so its answers are kept in
// tests/l8_path/go.txt; tests/l8_path.rs checks that file against this
// program where `go` is on PATH. Write it from the repository root with
//   go run tests/l8_path/oracle.go < tests/l8_path/corpus.txt > tests/l8_path/go.txt
// Each answer is Go's, moved by the differences lsc/path documents:
//  1. `dir` ignores trailing slashes, as POSIX dirname does: Go's `Dir`
//     of the path without them;
//  2. `ext` is empty for a name whose only dot is its first character
//     (`.bashrc`), and for `..`, where Go's `Ext` gives the whole name;
//     and `ext` reads the last element as `Base` gives it, so `a.dir/` has
//     `.dir`;
//  3. `join` with no non-empty part is `.`, where Go's `Join` gives "";
//  4. Go has no `stem`, `split` or `within`: `stem` is `Base` without the
//     extension, `split` the elements of `Clean`, and `within(c, p)` holds
//     when `filepath.Rel(p, c)` does not start with `..`. Where `Rel`
//     fails, Go gives no answer for `within` (`<any>`).
package main

import (
	"bufio"
	"fmt"
	"os"
	"path"
	"path/filepath"
	"strings"
)

func dir(p string) string {
	t := strings.TrimRight(p, "/")
	if t == "" {
		return path.Clean(p)
	}
	return path.Dir(t)
}

func ext(p string) string {
	b := path.Base(p)
	if b == ".." || strings.LastIndex(b, ".") == 0 {
		return ""
	}
	return path.Ext(b)
}

func split(p string) string {
	c := path.Clean(p)
	if c == "/" {
		return "/"
	}
	if strings.HasPrefix(c, "/") {
		return "/|" + strings.ReplaceAll(c[1:], "/", "|")
	}
	return strings.ReplaceAll(c, "/", "|")
}

func main() {
	in := bufio.NewScanner(os.Stdin)
	out := bufio.NewWriter(os.Stdout)
	defer out.Flush()
	for in.Scan() {
		line := in.Text()
		if line == "" {
			continue
		}
		fields := strings.Split(line, "\t")
		if fields[0] == "u" {
			p := fields[1]
			b := path.Base(p)
			e := ext(p)
			fmt.Fprintf(out, "u\t%s\t%s\t%s\t%s\t%s\t%s\t%t\t%s\n",
				p, path.Clean(p), dir(p), b, e, b[:len(b)-len(e)], path.IsAbs(p), split(p))
			continue
		}
		a, b := fields[1], fields[2]
		joined := path.Join(a, b)
		if joined == "" {
			joined = "."
		}
		relative := "<null>"
		if r, err := filepath.Rel(a, b); err == nil {
			relative = r
		}
		within := "<any>"
		if r, err := filepath.Rel(b, a); err == nil {
			within = fmt.Sprint(r != ".." && !strings.HasPrefix(r, "../"))
		}
		fmt.Fprintf(out, "p\t%s\t%s\t%s\t%s\t%s\n", a, b, joined, relative, within)
	}
}
