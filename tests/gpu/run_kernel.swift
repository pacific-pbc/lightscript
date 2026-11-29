// Compiles an `lsc msl` file with Metal, and runs one of its kernels. No
// test runs it until the GPU milestone (the project plan, part 3, item 4.6)
// brings the device tests back to tests/g1_gpu.rs; it needs no lsc runtime.
// It binds buffers as docs/g1-gpu.md ("Lowering to MSL")
// states: each parameter after the thread index in its own slot, in order,
// then the buffer lengths, then the fault flag. It compiles with
// `MTLCompileOptions.mathMode = .safe`, as tools/gpu-g0/measure.swift does.
//
// usage: run_kernel compile <file.metal>    (and build each kernel's pipeline)
//        run_kernel run <file.metal> <kernel> <threads> <argument>...
//
// An argument is one of:
//   f32:1.5,0x7fc00000  a buffer of float32 values, decimal or raw bits;
//   i32:..  u32:..  i64:..  u64:..  a buffer of integers (none: empty);
//   zf32:4  zi32:4  ...  a zero-filled buffer of 4 elements;
//   sf32:2.5  si32:-3  su32:7  a scalar.
// A buffer argument may end in `@<n>`: the length the kernel is told, in
// place of its element count, to test the entry check of a buffer longer
// than 2^31 - 1 without one.
// It prints `buffer <k>: v,v,...` for each buffer, floats as hex bits, then
// `fault: <word>` and `fault kind: <kind>`: the lowest kind whose bit is set
// in the fault word (WritePastEnd 1, ScalarOutOfRange 2, BufferTooLong 3;
// src/lower_gpu.rs), or `none`. With no Metal device it prints "no Metal
// device" and exits 2.

import Foundation
import Metal

func fail(_ message: String, _ status: Int32 = 1) -> Never {
  print(message)
  exit(status)
}

let arguments = CommandLine.arguments
guard arguments.count >= 3 else { fail("usage: run_kernel compile|run <file.metal> ...") }
guard let device = MTLCreateSystemDefaultDevice() else { fail("no Metal device", 2) }
guard let source = try? String(contentsOfFile: arguments[2], encoding: .utf8) else {
  fail("cannot read \(arguments[2])")
}
let options = MTLCompileOptions()
options.mathMode = .safe
let library: MTLLibrary
do {
  library = try device.makeLibrary(source: source, options: options)
} catch {
  fail("compile error: \(error)")
}
if arguments[1] == "compile" {
  // A pipeline for each kernel, so the GPU compiler runs too.
  for name in library.functionNames.sorted() {
    do {
      _ = try device.makeComputePipelineState(function: library.makeFunction(name: name)!)
    } catch {
      fail("pipeline error in \(name): \(error)")
    }
  }
  print("compiled: \(library.functionNames.sorted().joined(separator: " "))")
  exit(0)
}
guard arguments[1] == "run", arguments.count >= 5, let threads = Int(arguments[4]), threads > 0 else {
  fail("usage: run_kernel run <file.metal> <kernel> <threads> <argument>...")
}
guard let function = library.makeFunction(name: arguments[3]) else { fail("no kernel \(arguments[3])") }
let pipeline = try! device.makeComputePipelineState(function: function)

func size(_ kind: String) -> Int { kind.hasSuffix("64") ? 8 : 4 }

func encode(_ kind: String, _ text: String) -> [UInt8] {
  func bytes<T>(_ value: T) -> [UInt8] { withUnsafeBytes(of: value) { Array($0) } }
  switch kind {
  case "f32":
    if text.hasPrefix("0x"), let bits = UInt32(text.dropFirst(2), radix: 16) { return bytes(bits) }
    guard let value = Float(text) else { fail("bad float32 \(text)") }
    return bytes(value.bitPattern)
  case "i32": return bytes(Int32(text)!)
  case "u32": return bytes(UInt32(text)!)
  case "i64": return bytes(Int64(text)!)
  case "u64": return bytes(UInt64(text)!)
  default: fail("unknown type \(kind)")
  }
}

struct Bound {
  let buffer: MTLBuffer
  let kind: String
  let count: Int
  let isBuffer: Bool
}

var bound: [Bound] = []
var lengths: [UInt32] = []
for argument in arguments[5...] {
  guard let colon = argument.firstIndex(of: ":") else { fail("bad argument \(argument)") }
  var tag = String(argument[..<colon])
  var rest = String(argument[argument.index(after: colon)...])
  var told: UInt32? = nil
  if let at = rest.firstIndex(of: "@") {
    guard let n = UInt32(rest[rest.index(after: at)...]) else { fail("bad length in \(argument)") }
    told = n
    rest = String(rest[..<at])
  }
  var data: [UInt8]
  var count: Int
  var isBuffer = true
  if tag.hasPrefix("z") {
    tag.removeFirst()
    count = Int(rest)!
    data = [UInt8](repeating: 0, count: count * size(tag))
  } else if tag.hasPrefix("s") {
    tag.removeFirst()
    data = encode(tag, rest)
    count = 1
    isBuffer = false
  } else {
    let values = rest.isEmpty ? [] : rest.split(separator: ",").map(String.init)
    data = values.flatMap { encode(tag, $0) }
    count = values.count
  }
  if isBuffer { lengths.append(told ?? UInt32(count)) }
  // Metal has no empty buffer: an empty one has one unused element.
  let storage = data.isEmpty ? [UInt8](repeating: 0, count: size(tag)) : data
  let buffer = device.makeBuffer(bytes: storage, length: storage.count, options: .storageModeShared)!
  bound.append(Bound(buffer: buffer, kind: tag, count: count, isBuffer: isBuffer))
}
let lengthValues = lengths.isEmpty ? [UInt32(0)] : lengths
let lengthBuffer = device.makeBuffer(
  bytes: lengthValues, length: lengthValues.count * 4, options: .storageModeShared)!
var zero: UInt32 = 0
let faultBuffer = device.makeBuffer(bytes: &zero, length: 4, options: .storageModeShared)!

let queue = device.makeCommandQueue()!
let commands = queue.makeCommandBuffer()!
let encoder = commands.makeComputeCommandEncoder()!
encoder.setComputePipelineState(pipeline)
for (slot, b) in bound.enumerated() {
  encoder.setBuffer(b.buffer, offset: 0, index: slot)
}
encoder.setBuffer(lengthBuffer, offset: 0, index: bound.count)
encoder.setBuffer(faultBuffer, offset: 0, index: bound.count + 1)
let width = min(pipeline.maxTotalThreadsPerThreadgroup, threads)
encoder.dispatchThreads(
  MTLSize(width: threads, height: 1, depth: 1),
  threadsPerThreadgroup: MTLSize(width: width, height: 1, depth: 1))
encoder.endEncoding()
commands.commit()
commands.waitUntilCompleted()
if let error = commands.error { fail("run error: \(error)") }

for (k, b) in bound.enumerated() where b.isBuffer {
  let p = b.buffer.contents()
  let values: [String] = (0..<b.count).map { i in
    switch b.kind {
    case "f32": return String(format: "0x%08x", p.load(fromByteOffset: i * 4, as: UInt32.self))
    case "i32": return String(p.load(fromByteOffset: i * 4, as: Int32.self))
    case "u32": return String(p.load(fromByteOffset: i * 4, as: UInt32.self))
    case "i64": return String(p.load(fromByteOffset: i * 8, as: Int64.self))
    default: return String(p.load(fromByteOffset: i * 8, as: UInt64.self))
    }
  }
  print("buffer \(k): \(values.joined(separator: ","))")
}
let word = faultBuffer.contents().load(as: UInt32.self)
print("fault: \(word)")
let kinds = [(1, "WritePastEnd"), (2, "ScalarOutOfRange"), (3, "BufferTooLong")]
// A plain loop: an older Swift on CI read `kinds.first { ... }` inside the
// interpolation as the `first` property and printed "Optional(nil)".
var faultKind = "none"
for (bit, name) in kinds where word & (1 << bit) != 0 {
  faultKind = name
  break
}
print("fault kind: \(faultKind)")
