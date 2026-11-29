# Memory model 101

For a reader who has never used C or Rust. It explains the choice in
"LightScript: the memory model",
which was approved on Sep 27 2026: mutable value
semantics, with an explicit `Shared` for the rare value that many parts of a
program must see.

## Takeaways

1. Every language must decide when a piece of memory is no longer needed.
   There are four common answers: the programmer says so (C), a collector
   finds out later (Go, Java), the compiler proves it (Rust), or a counter
   tracks it (Swift, Python).
2. Each answer costs something different: bugs, pauses and extra memory,
   the programmer's effort, or counting work on every copy.
3. LightScript uses values that behave like numbers: assigning one copies
   it, and the copy is cheap because it is only made on the first write.
   Most programs then need neither a collector nor Rust's rules.
4. The published measurements below support two facts: tracing collectors
   need several times the memory to be fast, and reference counting spends
   a noticeable share of time counting. Value semantics avoids most of both.

## Stack and heap

1. A program keeps short-lived data on the stack: each function call gets
   a slot of memory, and the slot is freed automatically when the call
   returns. This is free and fast, but the size must be known in advance.
2. Data whose size or lifetime is not known in advance, such as a list that
   grows or a string read from a file, goes on the heap: a large pool of
   memory the program asks for and returns piece by piece.
3. The whole question of a memory model is: who returns a heap piece, and
   when? Return it too early and the program reads garbage; too late, or
   never, and memory fills up.

## The four answers

### 1. The programmer frees it (C)

1. The programmer calls `free` when a piece is no longer needed.
2. Fast and predictable when right. When wrong, it causes the bugs behind
   many security holes: using memory after freeing it, or freeing it twice.

### 2. A tracing garbage collector (Go, Java, JavaScript)

1. The program never frees anything. From time to time a collector finds
   every piece still reachable from the program's variables, and frees the
   rest.
2. Safe and easy. The costs:
   1. Pauses: the collector must briefly stop the program. Go cut its pauses
      from about 300 to 400 ms before Go 1.5 (2015) to under 1 ms from
      Go 1.8 (2017) [Go blog, 2018]. Java's ZGC aims for under 1 ms of pause
      [JEP 376, 2020].
   2. Memory: a collector is fast only with room to spare. With 5 times the
      memory, a collector matched the speed of freeing each object at its
      exact last use; with 3 times it was 17% slower, and with twice the
      memory about 70% slower [Hertz and Berger, 2005].
   3. Timing you do not control: Discord's Go service had latency spikes
      about every 2 minutes, when Go forced a collection over a cache of
      tens of millions of entries; the rewrite in Rust had none [Discord,
      2020].

### 3. The compiler proves it (Rust's ownership and borrowing)

1. Every value has exactly one owner. When the owner goes away, the value is
   freed. Other code may "borrow" the value for a while, and the compiler
   checks that no borrow outlives the owner.
2. No runtime cost: the Rust book states that "none of the features of
   ownership will slow down your program while it's running" [Rust book].
3. The cost is the programmer's: the rules take time to learn, and some
   natural programs must be restructured to satisfy them.

### 4. Reference counting (Swift classes, Python)

1. Each heap piece carries a counter of how many variables point to it.
   Every copy of a pointer adds one; every drop subtracts one; at zero the
   piece is freed at once.
2. Predictable, with no pauses. The costs:
   1. The counting itself: Swift client programs were measured spending 32%
      of their time on counting, much of it on the atomic operations that keep
      counts correct across threads [Choi, Shull and Torrellas, 2018].
   2. A naive implementation was 30% slower than a tracing collector;
      careful optimizations closed the gap [Shahriyar, Blackburn and
      Frampton, 2012].
   3. Cycles: two pieces that point at each other never reach zero, so they
      leak unless the programmer marks one pointer as weak.

## Value semantics with copy-on-write (LightScript)

1. A variable holds a value, the way it holds a number. `b = a` gives `b`
   its own copy; changing `b` never changes `a`.
2. Copying a large list on every assignment would be slow, so the copy is
   made only when one of them is first changed ("copy-on-write"). Until
   then both share one buffer. A small counter on the buffer, not on every
   pointer, tells whether a copy is needed.
3. So there are no pointers between values to track. Values are freed when
   their variable goes away, as on the stack. No collector, no pauses, and
   no ownership rules for the programmer to satisfy.
4. What it needs:
   1. The counter on shared buffers: a count per buffer, not per pointer
      copy, and most buffers have only one user.
   2. An explicit `Shared` for the rare value that many parts of a program
      must see and change, such as a cache. `Shared` is reference-counted,
      so its cost and its cycle risk appear only where it is used.
5. Evidence: the researchers behind Hylo (formerly Val) timed Swift, C++,
   Scala and their own compiler on "1344 randomly generated programs". In
   their words: "Swift is the fastest language in the overwhelming majority
   of the benchmarks", and "Swift proved slower than C++ only for programs
   with extremely large number of mutating operations (> 90%)" [Racordon et
   al., 2022, section 7.3, page 21].

## Where each one wins

| Approach | Wins when | Costs |
| --- | --- | --- |
| Programmer frees (C) | every byte and cycle counts, and the code is small and audited | memory-safety bugs |
| Tracing collector (Go, Java) | object graphs are tangled and memory is plentiful | pauses, several times the memory |
| Ownership (Rust) | peak speed and safety together | the programmer's time |
| Reference counting (Swift classes) | predictable freeing matters | counting work, cycles |
| Values with copy-on-write (LightScript, Swift structs) | most data is owned by one place at a time | a count per shared buffer; `Shared` where many places must see one value |

One cross-language study ranked C, Rust, Java, Go and Swift on ten small
benchmarks (time, relative to the fastest): C 1.00, Rust 1.04, Java 1.89,
Go 2.83, Swift 4.20 [Pereira et al., 2017]. It measures how those programs
were written in 2017 as much as the memory models, and a 2024 study found
no energy effect of the language beyond running time [van Kempen et al.,
2024]. It is one data point, not a verdict.

## Sources

1. Go: Rick Hudson, "Getting to Go: The Journey of Go's Garbage Collector",
   Go blog, 2018. https://go.dev/blog/ismmkeynote
2. Java ZGC: JEP 376, 2020. https://openjdk.org/jeps/376
3. Hertz and Berger, "Quantifying the Performance of Garbage Collection vs.
   Explicit Memory Management", OOPSLA 2005. The baseline frees each object
   at its last use, found by an oracle, not by a programmer.
   https://people.cs.umass.edu/~emery/pubs/gcvsmalloc.pdf
4. Discord, "Why Discord is switching from Go to Rust", Feb 2020.
   https://discord.com/blog/why-discord-is-switching-from-go-to-rust
5. The Rust Programming Language, chapter 4.1, "What Is Ownership?".
   https://doc.rust-lang.org/book/ch04-01-what-is-ownership.html
6. Choi, Shull and Torrellas, "Biased Reference Counting", PACT 2018.
   https://iacoma.cs.uiuc.edu/iacoma-papers/pact18.pdf
7. Shahriyar, Blackburn and Frampton, "Down for the Count? Getting Reference
   Counting Back in the Ring", ISMM 2012.
   https://www.steveblackburn.org/pubs/papers/rc-ismm-2012.pdf
8. Racordon, Shabalin, Zheng, Abrahams and Saeta, "Implementation Strategies
   for Mutable Value Semantics", Journal of Object Technology, 2022.
   https://www.jot.fm/issues/issue_2022_02/article2.pdf
9. Pereira et al., "Energy Efficiency across Programming Languages", SLE
   2017. https://greenlab.di.uminho.pt/wp-content/uploads/2017/09/paperSLE.pdf
10. van Kempen, Kwon, Nguyen and Berger, "It's Not Easy Being Green",
    2024. https://arxiv.org/abs/2410.05460
