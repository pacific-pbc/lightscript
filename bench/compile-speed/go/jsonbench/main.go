// A port of lib/json/tests/benchmark/main.lsc with lib/json's tape parser,
// Doc.items/keys/text and JsonWriter (objectStart, key, raw, end, text).
package main

import (
	"fmt"
	"os"
	"strings"
	"time"
	"unicode/utf8"
)

type JsonError struct {
	At      int
	Message string
}

func (e *JsonError) Error() string { return fmt.Sprintf("%d: %s", e.At, e.Message) }

type node struct {
	tag, start, end, next, count, keyStart, keyEnd int
}

type frame struct {
	node   int
	object bool
	state  int
	count  int
}

type Doc struct {
	source string
	nodes  []node
}

func jsonByte(b string, at int) int {
	if at < 0 || at >= len(b) {
		return 0
	}
	return int(b[at])
}

func jsonSpace(c int) bool { return c == 32 || c == 9 || c == 10 || c == 13 }
func jsonDigit(c int) bool { return c >= 48 && c <= 57 }

func skipSpace(b string, at int) int {
	for at < len(b) && jsonSpace(jsonByte(b, at)) {
		at++
	}
	return at
}

func hex4(b string, start int) (int, *JsonError) {
	v := 0
	for i := 0; i < 4; i++ {
		c := jsonByte(b, start+i)
		var d int
		switch {
		case c >= 48 && c <= 57:
			d = c - 48
		case c >= 65 && c <= 70:
			d = c - 55
		case c >= 97 && c <= 102:
			d = c - 87
		default:
			return 0, &JsonError{start + i, "expected four hexadecimal digits after `\\u`"}
		}
		v = v*16 + d
	}
	return v, nil
}

func scanString(b string, start int) (int, *JsonError) {
	at := start + 1
	for at < len(b) {
		c := jsonByte(b, at)
		if c == 34 {
			return at + 1, nil
		}
		if c < 32 {
			return 0, &JsonError{at, "unescaped control character in string"}
		}
		if c == 92 {
			escapeAt := at
			at++
			if at >= len(b) {
				return 0, &JsonError{at, "unterminated string"}
			}
			e := jsonByte(b, at)
			if e == 117 {
				code, err := hex4(b, at+1)
				if err != nil {
					return 0, err
				}
				at += 5
				if code >= 55296 && code <= 56319 {
					if jsonByte(b, at) != 92 || jsonByte(b, at+1) != 117 {
						return 0, &JsonError{escapeAt, "high surrogate needs a low surrogate"}
					}
					low, err := hex4(b, at+2)
					if err != nil {
						return 0, err
					}
					if low < 56320 || low > 57343 {
						return 0, &JsonError{at, "expected a low surrogate"}
					}
					at += 6
				} else if code >= 56320 && code <= 57343 {
					return 0, &JsonError{escapeAt, "lone low surrogate"}
				}
				continue
			}
			if e != 34 && e != 92 && e != 47 && e != 98 && e != 102 && e != 110 && e != 114 && e != 116 {
				return 0, &JsonError{at, "invalid string escape"}
			}
		}
		at++
	}
	return 0, &JsonError{at, "unterminated string"}
}

func scanNumber(b string, at int) (int, *JsonError) {
	if jsonByte(b, at) == 45 {
		at++
	}
	c := jsonByte(b, at)
	if !jsonDigit(c) {
		return 0, &JsonError{at, "expected a digit"}
	}
	if c == 48 {
		at++
		if jsonDigit(jsonByte(b, at)) {
			return 0, &JsonError{at, "leading zero in number"}
		}
	} else {
		for at < len(b) && jsonDigit(jsonByte(b, at)) {
			at++
		}
	}
	if jsonByte(b, at) == 46 {
		at++
		if !jsonDigit(jsonByte(b, at)) {
			return 0, &JsonError{at, "expected a digit after decimal point"}
		}
		for at < len(b) && jsonDigit(jsonByte(b, at)) {
			at++
		}
	}
	e := jsonByte(b, at)
	if e == 69 || e == 101 {
		at++
		s := jsonByte(b, at)
		if s == 43 || s == 45 {
			at++
		}
		if !jsonDigit(jsonByte(b, at)) {
			return 0, &JsonError{at, "expected an exponent digit"}
		}
		for at < len(b) && jsonDigit(jsonByte(b, at)) {
			at++
		}
	}
	return at, nil
}

func parse(text string) (*Doc, *JsonError) {
	b := text
	nodes := []node{}
	frames := []frame{}
	at := skipSpace(b, 0)
	needValue := true
	keyStart, keyEnd := 0, 0
	var err *JsonError
	for {
		if needValue {
			start := at
			c := jsonByte(b, at)
			tag := 0
			if c == 34 {
				tag = 3
				if at, err = scanString(b, at); err != nil {
					return nil, err
				}
			} else if c == 91 || c == 123 {
				if len(frames) >= 512 {
					return nil, &JsonError{at, "nesting depth exceeds 512"}
				}
				if c == 91 {
					tag = 4
				} else {
					tag = 5
				}
				at++
			} else if c == 45 || jsonDigit(c) {
				tag = 2
				if at, err = scanNumber(b, at); err != nil {
					return nil, err
				}
			} else {
				var lit string
				switch c {
				case 110:
					lit = "null"
				case 116:
					lit = "true"
				case 102:
					lit = "false"
				default:
					return nil, &JsonError{at, "expected a JSON value"}
				}
				for i := 0; i < len(lit); i++ {
					p := at + i
					if p >= len(b) || jsonByte(b, p) != int(lit[i]) {
						return nil, &JsonError{p, "invalid JSON literal"}
					}
				}
				if c == 110 {
					tag = 0
				} else {
					tag = 1
				}
				at += len(lit)
			}
			index := len(nodes)
			nodes = append(nodes, node{tag, start, at, index + 1, 0, keyStart, keyEnd})
			keyStart, keyEnd = 0, 0
			if n := len(frames); n > 0 {
				p := frames[n-1]
				frames[n-1] = frame{p.node, p.object, 1, p.count + 1}
			}
			if tag == 4 || tag == 5 {
				frames = append(frames, frame{index, tag == 5, 0, 0})
			}
			needValue = false
		} else {
			at = skipSpace(b, at)
			n := len(frames)
			if n == 0 {
				if at != len(b) {
					return nil, &JsonError{at, "unexpected text after JSON value"}
				}
				return &Doc{text, nodes}, nil
			}
			f := frames[n-1]
			frames = frames[:n-1]
			close := 93
			if f.object {
				close = 125
			}
			c := jsonByte(b, at)
			if c == close && f.state != 2 {
				at++
				if f.node >= 0 && f.node < len(nodes) {
					nd := nodes[f.node]
					nodes[f.node] = node{nd.tag, nd.start, at, len(nodes), f.count, nd.keyStart, nd.keyEnd}
				}
				continue
			}
			if f.state == 1 {
				if c != 44 {
					if f.object {
						return nil, &JsonError{at, "expected `,` or `}` after an object value"}
					}
					return nil, &JsonError{at, "expected `,` or `]` after a list item"}
				}
				at++
				frames = append(frames, frame{f.node, f.object, 2, f.count})
				continue
			}
			if f.object {
				if c != 34 {
					return nil, &JsonError{at, "expected an object key string"}
				}
				keyStart = at
				if keyEnd, err = scanString(b, at); err != nil {
					return nil, err
				}
				at = skipSpace(b, keyEnd)
				if jsonByte(b, at) != 58 {
					return nil, &JsonError{at, "expected `:` after an object key"}
				}
				at = skipSpace(b, at+1)
			}
			frames = append(frames, f)
			needValue = true
		}
	}
}

// rawFits reports whether text is one JSON value, with only whitespace
// around it, that opens no more than limit containers one inside another:
// exactly when parse accepts it within raw's depth limit. lib/json's
// jsonRawFits: parse's steps with the same scanners and no tape, so raw
// parses only a text this rejects, for its error.
func rawFits(text string, limit int) bool {
	b := text
	// Whether each open container is an object, the innermost last.
	objects := []bool{}
	state := 0
	at := skipSpace(b, 0)
	needValue := true
	for {
		if needValue {
			c := jsonByte(b, at)
			if c == 91 || c == 123 {
				if len(objects) >= limit {
					return false
				}
				objects = append(objects, c == 123)
				state = 0
				at++
			} else {
				var err *JsonError
				switch {
				case c == 34:
					at, err = scanString(b, at)
				case c == 45 || jsonDigit(c):
					at, err = scanNumber(b, at)
				case c == 110 && strings.HasPrefix(b[at:], "null"), c == 116 && strings.HasPrefix(b[at:], "true"):
					at += 4
				case c == 102 && strings.HasPrefix(b[at:], "false"):
					at += 5
				default:
					return false
				}
				if err != nil {
					return false
				}
				state = 1
			}
			needValue = false
		} else {
			at = skipSpace(b, at)
			n := len(objects)
			if n == 0 {
				return at == len(b)
			}
			object := objects[n-1]
			close := 93
			if object {
				close = 125
			}
			c := jsonByte(b, at)
			if c == close && state != 2 {
				at++
				objects = objects[:n-1]
				state = 1
				continue
			}
			if state == 1 {
				if c != 44 {
					return false
				}
				at++
				state = 2
				continue
			}
			if object {
				if c != 34 {
					return false
				}
				end, err := scanString(b, at)
				if err != nil {
					return false
				}
				at = skipSpace(b, end)
				if jsonByte(b, at) != 58 {
					return false
				}
				at = skipSpace(b, at+1)
			}
			needValue = true
		}
	}
}

func scalar(code int) string {
	if code < 0 || code > 0x10FFFF {
		return ""
	}
	var buf [4]byte
	n := utf8.EncodeRune(buf[:], rune(code))
	return string(buf[:n])
}

func decode(source string, start, end int) string {
	at := start + 1
	limit := end - 1
	segment := at
	output := ""
	for at < limit {
		if jsonByte(source, at) != 92 {
			at++
			continue
		}
		output += source[segment:at]
		e := jsonByte(source, at+1)
		at += 2
		if e == 117 {
			code, err := hex4(source, at)
			if err != nil {
				return ""
			}
			at += 4
			s := code
			if code >= 55296 && code <= 56319 {
				low, err := hex4(source, at+2)
				if err != nil {
					return ""
				}
				s = (code-55296)*1024 + (low - 56320) + 65536
				at += 6
			}
			output += scalar(s)
		} else {
			switch e {
			case 34:
				output += "\""
			case 92:
				output += "\\"
			case 47:
				output += "/"
			case 98:
				output += scalar(8)
			case 102:
				output += scalar(12)
			case 110:
				output += "\n"
			case 114:
				output += scalar(13)
			case 116:
				output += "\t"
			}
		}
		segment = at
	}
	return output + source[segment:limit]
}

func (d *Doc) root() int { return 0 }

func (d *Doc) kind(i int) string {
	if i < 0 || i >= len(d.nodes) {
		return "invalid"
	}
	switch d.nodes[i].tag {
	case 0:
		return "null"
	case 1:
		return "bool"
	case 2:
		return "number"
	case 3:
		return "string"
	case 4:
		return "list"
	case 5:
		return "object"
	}
	return "invalid"
}

func (d *Doc) text(i int) string {
	if i < 0 || i >= len(d.nodes) {
		return ""
	}
	n := d.nodes[i]
	return d.source[n.start:n.end]
}

func (d *Doc) items(i int) []int {
	out := []int{}
	if i < 0 || i >= len(d.nodes) {
		return out
	}
	n := d.nodes[i]
	if n.tag != 4 && n.tag != 5 {
		return out
	}
	for c := i + 1; c < n.next; c = d.nodes[c].next {
		out = append(out, c)
	}
	return out
}

func (d *Doc) keys(i int) []string {
	out := []string{}
	if i < 0 || i >= len(d.nodes) {
		return out
	}
	n := d.nodes[i]
	if n.tag != 5 {
		return out
	}
	for c := i + 1; c < n.next; c = d.nodes[c].next {
		it := d.nodes[c]
		out = append(out, decode(d.source, it.keyStart, it.keyEnd))
	}
	return out
}

func quote(s string) string {
	const hex = "0123456789ABCDEF"
	out := "\""
	start := 0
	for i := 0; i < len(s); i++ {
		b := s[i]
		if b < 32 || b == 34 || b == 92 {
			out += s[start:i]
			switch b {
			case 34:
				out += "\\\""
			case 92:
				out += "\\\\"
			case 8:
				out += "\\b"
			case 12:
				out += "\\f"
			case 10:
				out += "\\n"
			case 13:
				out += "\\r"
			case 9:
				out += "\\t"
			default:
				prefix := "\\u001"
				if b < 16 {
					prefix = "\\u000"
				}
				out += prefix + hex[b%16:b%16+1]
			}
			start = i + 1
		}
	}
	return out + s[start:] + "\""
}

type Writer struct {
	output  []byte
	states  []int
	started bool
	failure *JsonError
}

func (w *Writer) fail(m string) {
	if w.failure == nil {
		w.failure = &JsonError{len(w.output), m}
	}
}

func (w *Writer) setState(s int) { w.states[len(w.states)-1] = s }

func (w *Writer) value() bool {
	if w.failure != nil {
		return false
	}
	if len(w.states) == 0 {
		if w.started {
			w.fail("expected exactly one top-level value")
			return false
		}
		w.started = true
		return true
	}
	s := w.states[len(w.states)-1]
	if s == 2 || s == 3 {
		w.fail("expected an object key before a value")
		return false
	}
	if s == 0 {
		w.setState(1)
	}
	if s == 1 {
		w.output = append(w.output, ',')
	}
	if s == 4 {
		w.setState(3)
	}
	return true
}

func (w *Writer) objectStart() {
	if w.failure != nil {
		return
	}
	if len(w.states) >= 512 {
		w.fail("JSON nesting exceeds 512")
		return
	}
	if !w.value() {
		return
	}
	w.output = append(w.output, '{')
	w.states = append(w.states, 2)
}

func (w *Writer) end() {
	if w.failure != nil {
		return
	}
	if len(w.states) == 0 {
		w.fail("cannot end: no container is open")
		return
	}
	s := w.states[len(w.states)-1]
	if s == 4 {
		w.fail("expected a value after the object key")
		return
	}
	if s < 2 {
		w.output = append(w.output, ']')
	} else {
		w.output = append(w.output, '}')
	}
	w.states = w.states[:len(w.states)-1]
}

func (w *Writer) key(k string) {
	if w.failure != nil {
		return
	}
	s := -1
	if len(w.states) > 0 {
		s = w.states[len(w.states)-1]
	}
	if s != 2 && s != 3 {
		w.fail("expected an object ready for a key")
		return
	}
	if s == 3 {
		w.output = append(w.output, ',')
	}
	w.output = append(w.output, quote(k)...)
	w.output = append(w.output, ':')
	w.setState(4)
}

func (w *Writer) raw(text string) {
	if w.failure != nil {
		return
	}
	remaining := 512 - len(w.states)
	// A text that fits is checked by a scan that builds no tape; any other
	// takes the parse below, which names what is wrong.
	if rawFits(text, remaining) {
		if w.value() {
			w.output = append(w.output, text...)
		}
		return
	}
	parsed, err := parse(text)
	if err != nil {
		w.fail(fmt.Sprintf("invalid raw JSON at byte %d: %s", err.At, err.Message))
		return
	}
	ends := []int{}
	index := 0
	for _, n := range parsed.nodes {
		if n.tag == 4 || n.tag == 5 {
			if len(ends) >= remaining {
				w.fail("JSON nesting exceeds 512")
				return
			}
			ends = append(ends, n.next)
		}
		index++
		for len(ends) > 0 && ends[len(ends)-1] == index {
			ends = ends[:len(ends)-1]
		}
	}
	if w.value() {
		w.output = append(w.output, text...)
	}
}

func (w *Writer) text() (string, *JsonError) {
	if w.failure != nil {
		return "", w.failure
	}
	if len(w.states) != 0 {
		return "", &JsonError{len(w.output), "cannot finish: a container is still open"}
	}
	if !w.started {
		return "", &JsonError{0, "expected one JSON value"}
	}
	return string(w.output), nil
}

func copyObject(d *Doc) (string, *JsonError) {
	w := &Writer{}
	w.objectStart()
	children := d.items(d.root())
	index := 0
	for _, k := range d.keys(d.root()) {
		w.key(k)
		child := -1
		if index < len(children) {
			child = children[index]
		}
		w.raw(d.text(child))
		index++
	}
	w.end()
	return w.text()
}

func run() error {
	if len(os.Args) < 3 {
		return fmt.Errorf("expected input path and output path")
	}
	data, err := os.ReadFile(os.Args[1])
	if err != nil {
		return err
	}
	source := string(data)
	lines := strings.Split(source, "\n")
	count := 0
	started := time.Now()
	for _, line := range lines {
		if line != "" {
			d, jerr := parse(line)
			if jerr != nil {
				return jerr
			}
			if d.kind(d.root()) != "object" {
				return fmt.Errorf("expected object")
			}
			count++
		}
	}
	parseMs := time.Since(started).Milliseconds()
	writeStarted := time.Now()
	output := []byte{}
	for _, line := range lines {
		if line != "" {
			d, jerr := parse(line)
			if jerr != nil {
				return jerr
			}
			chunk, jerr := copyObject(d)
			if jerr != nil {
				return jerr
			}
			output = append(output, chunk...)
			output = append(output, '\n')
		}
	}
	writeMs := time.Since(writeStarted).Milliseconds()
	if err := os.WriteFile(os.Args[2], output, 0o644); err != nil {
		return err
	}
	fmt.Printf("bytes=%d\n", len(source))
	fmt.Printf("lines=%d\n", count)
	fmt.Printf("parse_ms=%d\n", parseMs)
	fmt.Printf("parse_write_ms=%d\n", writeMs)
	return nil
}

func main() {
	if err := run(); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
}
