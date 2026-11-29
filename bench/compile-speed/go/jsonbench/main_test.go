// rawFits must accept exactly what parse accepts within the depth limit, as
// lib/json/rawfits.test.lsc checks for jsonRawFits. `go test` in this
// folder runs these.
package main

import (
	"strings"
	"testing"
)

func nesting(depth int) string {
	return strings.Repeat("[", depth) + strings.Repeat("]", depth)
}

func TestRawFitsAcceptsWhatParseAccepts(t *testing.T) {
	for _, text := range []string{
		" 1 ",
		"\"a\\\"b\"",
		"true",
		"false",
		"null",
		"-12.5e+3",
		"2.5",
		"0",
		"[]",
		"{}",
		" [ [1, 2] , {\"ok\" : true, \"nil\":null} ] ",
		"{\"a\\\"b\":1}",
		"{\"id\":7,\"nested\":[[1,2],{\"ok\":true,\"nil\":null}],\"small\":1e-7}",
	} {
		if _, err := parse(text); err != nil {
			t.Errorf("parse rejects %q: %v", text, err)
		}
		if !rawFits(text, 512) {
			t.Errorf("not accepted: %q", text)
		}
	}
}

func TestRawFitsRejectsWhatParseRejects(t *testing.T) {
	for _, text := range []string{"tru", "1 2", "\"a", "01", "[1,]", "{\"a\":[1]]", "[{\"a\":1}}", "{\"a\\x\":1}", ""} {
		if _, err := parse(text); err == nil {
			t.Errorf("parse accepts %q", text)
		}
		if rawFits(text, 512) {
			t.Errorf("accepted: %q", text)
		}
	}
}

func TestRawFitsHoldsContainersToTheLimit(t *testing.T) {
	if !rawFits(nesting(3), 3) || rawFits(nesting(4), 3) || !rawFits(nesting(512), 512) || rawFits(nesting(513), 512) {
		t.Error("depth limit not held")
	}
}
