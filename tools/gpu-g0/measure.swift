// GPU compute G0 measurements: does Metal, with fast math off, give the same
// bits as the CPU for float32 + - * / and sqrt; does it run 64-bit integer
// arithmetic; and how many ULPs do its transcendental functions differ from a
// correctly rounded reference.
//
// Run: swiftc -O tools/gpu-g0/measure.swift -o /tmp/measure && /tmp/measure
// It prints one line per measurement. It needs a Metal device; without one it
// says so and exits 2.

import Foundation
import Metal

let source = """
#include <metal_stdlib>
#pragma METAL fp math_mode(safe)
#pragma METAL fp contract(off)
using namespace metal;

kernel void arith(device const uint *a [[buffer(0)]],
                  device const uint *b [[buffer(1)]],
                  device uint *out [[buffer(2)]],
                  uint i [[thread_position_in_grid]]) {
  float x = as_type<float>(a[i]);
  float y = as_type<float>(b[i]);
  out[i * 5 + 0] = as_type<uint>(x + y);
  out[i * 5 + 1] = as_type<uint>(x - y);
  out[i * 5 + 2] = as_type<uint>(x * y);
  out[i * 5 + 3] = as_type<uint>(x / y);
  out[i * 5 + 4] = as_type<uint>(precise::sqrt(x));
}

kernel void wide(device const ulong *a [[buffer(0)]],
                 device const ulong *b [[buffer(1)]],
                 device ulong *out [[buffer(2)]],
                 uint i [[thread_position_in_grid]]) {
  ulong x = a[i];
  ulong y = b[i];
  out[i * 4 + 0] = x + y;
  out[i * 4 + 1] = x * y;
  out[i * 4 + 2] = x ^ (y >> 7);
  out[i * 4 + 3] = (y == 0) ? 0 : x / y;
}

kernel void trans(device const uint *a [[buffer(0)]],
                  device const uint *b [[buffer(1)]],
                  device uint *out [[buffer(2)]],
                  uint i [[thread_position_in_grid]]) {
  float x = as_type<float>(a[i]);
  float y = as_type<float>(b[i]);
  out[i * 10 + 0] = as_type<uint>(precise::sin(x));
  out[i * 10 + 1] = as_type<uint>(precise::cos(x));
  out[i * 10 + 2] = as_type<uint>(precise::tan(x));
  out[i * 10 + 3] = as_type<uint>(precise::exp(x));
  out[i * 10 + 4] = as_type<uint>(precise::exp2(x));
  out[i * 10 + 5] = as_type<uint>(precise::log(x));
  out[i * 10 + 6] = as_type<uint>(precise::log2(x));
  out[i * 10 + 7] = as_type<uint>(precise::pow(x, y));
  out[i * 10 + 8] = as_type<uint>(precise::atan2(x, y));
  out[i * 10 + 9] = as_type<uint>(precise::sqrt(x * x + y * y)); // MSL has no hypot
}
"""

guard let device = MTLCreateSystemDefaultDevice() else {
  print("no Metal device")
  exit(2)
}
print("device: \(device.name)")
for family in [MTLGPUFamily.apple7, .apple8, .apple9, .apple10] {
  print("supports \(family): \(device.supportsFamily(family))")
}

let options = MTLCompileOptions()
options.mathMode = .safe
let library = try device.makeLibrary(source: source, options: options)
let queue = device.makeCommandQueue()!

func run<T, U>(_ name: String, _ a: [T], _ b: [T], outPerItem: Int, _: U.Type) -> [U] {
  let pipeline = try! device.makeComputePipelineState(function: library.makeFunction(name: name)!)
  let n = a.count
  let ba = device.makeBuffer(bytes: a, length: n * MemoryLayout<T>.stride)!
  let bb = device.makeBuffer(bytes: b, length: n * MemoryLayout<T>.stride)!
  let bo = device.makeBuffer(length: n * outPerItem * MemoryLayout<U>.stride)!
  let cmd = queue.makeCommandBuffer()!
  let enc = cmd.makeComputeCommandEncoder()!
  enc.setComputePipelineState(pipeline)
  enc.setBuffer(ba, offset: 0, index: 0)
  enc.setBuffer(bb, offset: 0, index: 1)
  enc.setBuffer(bo, offset: 0, index: 2)
  enc.dispatchThreads(MTLSize(width: n, height: 1, depth: 1),
                      threadsPerThreadgroup: MTLSize(width: min(pipeline.maxTotalThreadsPerThreadgroup, 256), height: 1, depth: 1))
  enc.endEncoding()
  cmd.commit()
  cmd.waitUntilCompleted()
  if let error = cmd.error { print("\(name) failed: \(error)"); exit(1) }
  let p = bo.contents().bindMemory(to: U.self, capacity: n * outPerItem)
  return Array(UnsafeBufferPointer(start: p, count: n * outPerItem))
}

// Deterministic inputs: every float class (normal, subnormal, zero, inf, NaN)
// from raw bit patterns, plus ordinary values in a common range.
var state: UInt64 = 0x9E3779B97F4A7C15
func next() -> UInt64 {
  state ^= state << 13; state ^= state >> 7; state ^= state << 17
  return state
}
let n = 1 << 22
var a = [UInt32](repeating: 0, count: n)
var b = [UInt32](repeating: 0, count: n)
for i in 0..<n {
  if i % 2 == 0 {
    a[i] = UInt32(truncatingIfNeeded: next()); b[i] = UInt32(truncatingIfNeeded: next())
  } else {
    a[i] = Float(Double(next() % 2_000_001) / 1000.0 - 1000.0).bitPattern
    b[i] = Float(Double(next() % 2_000_001) / 1000.0 - 1000.0).bitPattern
  }
}

func isSubnormal(_ bits: UInt32) -> Bool { (bits & 0x7F80_0000) == 0 && (bits & 0x007F_FFFF) != 0 }

// 1. Arithmetic.
let ar = run("arith", a, b, outPerItem: 5, UInt32.self)
let names = ["+", "-", "*", "/", "sqrt"]
for op in 0..<5 {
  var exact = 0, nanBoth = 0, differ = 0, differSub = 0
  var example = ""
  for i in 0..<n {
    let x = Float(bitPattern: a[i]), y = Float(bitPattern: b[i])
    let c: Float = [x + y, x - y, x * y, x / y, x.squareRoot()][op]
    let g = ar[i * 5 + op]
    if g == c.bitPattern { exact += 1 }
    else if c.isNaN && Float(bitPattern: g).isNaN { nanBoth += 1 }
    else {
      differ += 1
      if isSubnormal(a[i]) || isSubnormal(b[i]) || isSubnormal(c.bitPattern) { differSub += 1 }
      if example.isEmpty { example = String(format: " e.g. x=%08x y=%08x cpu=%08x gpu=%08x", a[i], b[i], c.bitPattern, g) }
    }
  }
  print("float32 \(names[op]): \(exact) identical, \(nanBoth) NaN on both (payload differs), \(differ) differ (\(differSub) of them involve a subnormal) of \(n)\(example)")
}

// 2. 64-bit integers.
let wa = (0..<(1 << 16)).map { _ in next() }
let wb = (0..<(1 << 16)).map { _ in next() >> (next() % 64) }
let wr = run("wide", wa, wb, outPerItem: 4, UInt64.self)
var wideDiffer = 0
for i in 0..<wa.count {
  let x = wa[i], y = wb[i]
  let c: [UInt64] = [x &+ y, x &* y, x ^ (y >> 7), y == 0 ? 0 : x / y]
  for j in 0..<4 where wr[i * 4 + j] != c[j] { wideDiffer += 1 }
}
print("uint64 + * ^>> /: \(wa.count * 4 - wideDiffer) identical, \(wideDiffer) differ of \(wa.count * 4)")

// 3. Transcendentals: ULP error against a correctly rounded reference, the
// Double result rounded to Float, for both the GPU and the CPU's libm.
func ulps(_ got: Float, _ want: Float) -> UInt64 {
  if got.bitPattern == want.bitPattern { return 0 }
  if got.isNaN && want.isNaN { return 0 }
  if got.isNaN || want.isNaN { return UInt64.max }
  func ordered(_ f: Float) -> Int64 {
    let bits = Int64(Int32(bitPattern: f.bitPattern))
    return bits < 0 ? Int64(Int32.min) - bits : bits
  }
  return UInt64(abs(ordered(got) - ordered(want)))
}
let tr = run("trans", a, b, outPerItem: 10, UInt32.self)
let tnames = ["sin", "cos", "tan", "exp", "exp2", "log", "log2", "pow", "atan2", "hypot (MSL has none: sqrt(x*x+y*y))"]
for f in 0..<10 {
  var gpuMax: UInt64 = 0, cpuMax: UInt64 = 0, gpuNanMismatch = 0, normalMax: UInt64 = 0, normalNan = 0
  var normalMaxIn = ""
  var gpuMaxIn = ""
  for i in 0..<n {
    let x = Float(bitPattern: a[i]), y = Float(bitPattern: b[i])
    let dx = Double(x), dy = Double(y)
    let ref: Double = [sin(dx), cos(dx), tan(dx), exp(dx), exp2(dx), log(dx), log2(dx), pow(dx, dy), atan2(dx, dy), hypot(dx, dy)][f]
    let want = Float(ref)
    let cpu: Float = [sinf(x), cosf(x), tanf(x), expf(x), exp2f(x), logf(x), log2f(x), powf(x, y), atan2f(x, y), hypotf(x, y)][f]
    let gpu = Float(bitPattern: tr[i * 10 + f])
    let ge = ulps(gpu, want), ce = ulps(cpu, want)
    if ge == UInt64.max { gpuNanMismatch += 1 } else if ge > gpuMax { gpuMax = ge; gpuMaxIn = String(format: " at x=%08x y=%08x", a[i], b[i]) }
    // The normal range: no subnormal input, reference or GPU result.
    if !isSubnormal(a[i]) && !isSubnormal(b[i]) && !isSubnormal(want.bitPattern) && !isSubnormal(gpu.bitPattern) {
      if ge == UInt64.max { normalNan += 1 } else if ge > normalMax { normalMax = ge; normalMaxIn = String(format: " at x=%08x y=%08x", a[i], b[i]) }
    }
    if ce != UInt64.max && ce > cpuMax { cpuMax = ce }
  }
  print("\(tnames[f]): GPU max \(gpuMax) ULP\(gpuMaxIn); normal range only: GPU max \(normalMax) ULP\(normalMaxIn), NaN-vs-number \(normalNan); CPU libm max \(cpuMax) ULP; all NaN-vs-number \(gpuNanMismatch) of \(n)")
}
