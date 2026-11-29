// The loops of bench/efficiency/small_eq.lsc, written as Go is written:
// `==` where Go allows it (a struct of a string), and Equal methods with
// slices.Equal where it does not (Go cannot `==` a struct holding a slice).
// Each pass compares xs[k] with ys[k] for k = i & 1, as the lsc program
// does, so no compiler can hoist the compare out of the loop.
package main

import (
	"fmt"
	"math"
	"slices"
	"time"
)

type Name struct{ text string }

type Units struct{ units []string }

type Empty struct{ units []string }

type Two struct{ n int }

type Part interface{ isPart() }

func (Units) isPart() {}
func (Two) isPart()   {}

func (a Units) Equal(b Units) bool { return slices.Equal(a.units, b.units) }

func (a Empty) Equal(b Empty) bool { return slices.Equal(a.units, b.units) }

func partEqual(x, y Part) bool {
	switch a := x.(type) {
	case Units:
		b, ok := y.(Units)
		return ok && a.Equal(b)
	case Two:
		b, ok := y.(Two)
		return ok && a == b
	}
	return false
}

func satAdd(a, b int) int {
	r := a + b
	if b > 0 && r < a {
		return math.MaxInt
	}
	if b < 0 && r > a {
		return math.MinInt
	}
	return r
}

func str(n int) string { return fmt.Sprintf("unit %d", n) }

func eqName(xs, ys []Name, count int) int64 {
	started := time.Now()
	total := 0
	for i := 0; i < count; i++ {
		k := i & 1
		if xs[k] == ys[k] {
			total = satAdd(total, 1)
		}
	}
	fmt.Printf("name total=%d\n", total)
	return time.Since(started).Milliseconds()
}

func eqEmpty(xs, ys []Empty, count int) int64 {
	started := time.Now()
	total := 0
	for i := 0; i < count; i++ {
		k := i & 1
		if xs[k].Equal(ys[k]) {
			total = satAdd(total, 1)
		}
	}
	fmt.Printf("empty total=%d\n", total)
	return time.Since(started).Milliseconds()
}

func eqUnits(xs, ys []Units, count int) int64 {
	started := time.Now()
	total := 0
	for i := 0; i < count; i++ {
		k := i & 1
		if xs[k].Equal(ys[k]) {
			total = satAdd(total, 1)
		}
	}
	fmt.Printf("units total=%d\n", total)
	return time.Since(started).Milliseconds()
}

func eqPart(xs, ys []Part, count int) int64 {
	started := time.Now()
	total := 0
	for i := 0; i < count; i++ {
		k := i & 1
		if partEqual(xs[k], ys[k]) {
			total = satAdd(total, 1)
		}
	}
	fmt.Printf("part total=%d\n", total)
	return time.Since(started).Milliseconds()
}

func first(xs []string) string {
	if len(xs) == 0 {
		return ""
	}
	return xs[0]
}

func eqByHand(xs, ys []Units, count int) int64 {
	started := time.Now()
	total := 0
	for i := 0; i < count; i++ {
		k := i & 1
		x, y := xs[k], ys[k]
		same := len(x.units) == len(y.units) && first(x.units) == first(y.units)
		if same {
			total = satAdd(total, 1)
		}
	}
	fmt.Printf("byhand total=%d\n", total)
	return time.Since(started).Milliseconds()
}

// Two separate values, equal to each other: one of xs or ys.
func names() []Name { return []Name{{str(1)}, {str(1)}} }

func empties() []Empty { return []Empty{{[]string{}}, {[]string{}}} }

func units() []Units { return []Units{{[]string{str(1)}}, {[]string{str(1)}}} }

func parts() []Part { return []Part{Units{[]string{str(1)}}, Units{[]string{str(1)}}} }

func main() {
	count := 10_000_000
	fmt.Printf("eq_name_ms=%d\n", eqName(names(), names(), count))
	fmt.Printf("eq_empty_list_ms=%d\n", eqEmpty(empties(), empties(), count))
	fmt.Printf("eq_one_unit_list_ms=%d\n", eqUnits(units(), units(), count))
	fmt.Printf("eq_union_one_unit_ms=%d\n", eqPart(parts(), parts(), count))
	fmt.Printf("eq_by_hand_ms=%d\n", eqByHand(units(), units(), count))
}
