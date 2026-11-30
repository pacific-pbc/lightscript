// ---------------------------------------------------------------------
// The `math` functions on the node target (Q11, S1-10): `sin`, `cos`,
// `tan`, `atan2`, `exp`, `exp2`, `log`, `log2`, `log10`, `pow` and
// `hypot`, at both widths, as runtime/math.lsc's ports of musl compute
// them on native (Linux and macOS), so a program prints the same bits on
// every target. Each function here follows its runtime/math.lsc function
// line for line, in the same operations and the same order: IEEE 754
// makes `+`, `-`, `*`, `/` and `sqrt` exact or correctly rounded, V8 never
// fuses a multiply and an add, and a float32 operation is the float64 one
// rounded once by `$fround`, which gives the correctly rounded float32
// result for each of those operations. No function calls V8's own `Math`
// transcendentals: tests/golden_node.rs poisons them.
//
// A float64's bits are two uint32 words, read and written through a
// private `Float64Array` and `Uint32Array` that share one buffer
// (`$f64Hi` and `$f64Lo` from jsgen-runtime-bytes.js give the words'
// order), and runtime/math.lsc's uint64 arithmetic is done on the words.
// The Arm routines' tables are runtime/math.lsc's own, as hex text;
// tests/node_math.rs holds this file's copy to them. A NaN result's sign
// and payload are not part of the contract: x86_64 and arm64 make
// different NaNs, and V8 may make a NaN quiet or canonical.
//
// `entry::add_math` adds this file only to a build that calls one of its
// `$musl...` entry points. Every typed array is made here at load, and
// each is read and written only by index.
//
// Sources: runtime/math.lsc's, which names each musl file and commit.
// Those files come from musl (https://git.musl-libc.org/cgit/musl), from
// FreeBSD's msun (sin, cos, tan, atan2, log10 and their float versions)
// and from Arm's optimized-routines (exp, exp2, log, log2, pow and their
// float versions). This file carries their notices as runtime/math.lsc
// does, and as each emitted module that includes it carries them too;
// tests/node_math.rs holds the two copies to each other.
//
// FreeBSD msun's notices, as each of those files carries them:
//
// Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
//
// Developed at SunPro, a Sun Microsystems, Inc. business.
// Permission to use, copy, modify, and distribute this
// software is freely granted, provided that this notice
// is preserved.
//
// Copyright 2004 Sun Microsystems, Inc.  All Rights Reserved.
// (__tan.c)
//
// Permission to use, copy, modify, and distribute this
// software is freely granted, provided that this notice
// is preserved.
//
// Conversion to float by Ian Lance Taylor, Cygnus Support, ian@cygnus.com.
// (sinf.c, cosf.c, tanf.c, __sindf.c, __cosdf.c, __tandf.c,
// __rem_pio2f.c, atan2f.c and atanf.c)
// Optimized by Bruce D. Evans. (sinf.c, cosf.c, tanf.c, __sindf.c,
// __tandf.c and __rem_pio2.c)
// Debugged and optimized by Bruce D. Evans. (__cosdf.c and __rem_pio2f.c)
//
// Arm's notices, under the MIT licence whose text follows musl's
// copyright line below:
//
// Copyright (c) 2018, Arm Limited. (exp.c, exp2.c, log.c, log2.c, pow.c
// and their _data.c files)
// Copyright (c) 2017-2018, Arm Limited. (expf.c, exp2f.c, logf.c,
// log2f.c, powf.c and their _data.c files)
// SPDX-License-Identifier: MIT
//
// musl's licence (musl/COPYRIGHT):
//
// Copyright © 2005-2020 Rich Felker, et al.
//
// Permission is hereby granted, free of charge, to any person obtaining
// a copy of this software and associated documentation files (the
// "Software"), to deal in the Software without restriction, including
// without limitation the rights to use, copy, modify, merge, publish,
// distribute, sublicense, and/or sell copies of the Software, and to
// permit persons to whom the Software is furnished to do so, subject to
// the following conditions:
//
// The above copyright notice and this permission notice shall be
// included in all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
// EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
// MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
// IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
// CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT,
// TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE
// SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
// ---------------------------------------------------------------------

// Captured here: jsgen-runtime-caps.js's capture is in a program's runtime
// only, and a library build calls these functions too.
const $muslInt32ArrayCtor = globalThis.Int32Array;
const $muslD = new $Float64ArrayCtor(1);
const $muslW = new $Uint32ArrayCtor($muslD.buffer);
const $muslF = new $Float32ArrayCtor(1);
const $muslFW = new $Uint32ArrayCtor($muslF.buffer);

// The high word of x, as musl's GET_HIGH_WORD (`highWord`).
function $muslHigh(x) {
  $muslD[0] = x;
  return $muslW[$f64Hi];
}

// The low word of x, as musl's GET_LOW_WORD (`lowWord`).
function $muslLow(x) {
  $muslD[0] = x;
  return $muslW[$f64Lo];
}

// The float64 of two words, as musl's INSERT_WORDS (`fromWords`).
function $muslWords(high, low) {
  $muslW[$f64Hi] = high;
  $muslW[$f64Lo] = low;
  return $muslD[0];
}

// A float32's bits, and back.
function $muslBitsf(x) {
  $muslF[0] = x;
  return $muslFW[0];
}

function $muslFromBitsf(u) {
  $muslFW[0] = u;
  return $muslF[0];
}

// Whether the uint64 a (two words) is at least the uint64 b.
function $muslAtLeast(aHigh, aLow, bHigh, bLow) {
  return aHigh > bHigh || (aHigh === bHigh && aLow >= bLow);
}

// `count` uint32 words from `text`, 8 hex digits each, high digit first.
function $muslHexWords(text, count) {
  const out = new $Uint32ArrayCtor(count);
  for (let i = 0; i < count; i++) {
    let v = 0;
    for (let j = 0; j < 8; j++) {
      const c = $codePointAt(text, i * 8 + j);
      v = v * 16 + (c <= 0x39 ? c - 0x30 : c - 0x57);
    }
    out[i] = v;
  }
  return out;
}

// A table of `count` float64s from `text`, 16 hex digits of bits each,
// high digit first, as runtime/math.lsc's `rt.table(uint64, ...)`.
function $muslTable(text, count) {
  const words = $muslHexWords(text, count * 2);
  const table = new $Float64ArrayCtor(count);
  const halves = new $Uint32ArrayCtor(table.buffer);
  for (let i = 0; i < count; i++) {
    halves[i * 2 + $f64Hi] = words[i * 2];
    halves[i * 2 + $f64Lo] = words[i * 2 + 1];
  }
  return table;
}

// ---------------------------------------------------------------------
// ldexp: musl's scalbn.c (`scaled`), for __rem_pio2_large.

function $muslScaled(x, n0) {
  let y = x;
  let n = n0;
  if (n > 1023) {
    y = y * 8.98846567431158e307;
    n = n - 1023;
    if (n > 1023) {
      y = y * 8.98846567431158e307;
      n = n - 1023;
      if (n > 1023) n = 1023;
    }
  } else if (n < -1022) {
    y = y * 2.004168360008973e-292;
    n = n + 969;
    if (n < -1022) {
      y = y * 2.004168360008973e-292;
      n = n + 969;
      if (n < -1022) n = -1022;
    }
  }
  return y * $muslWords((0x3ff + n) << 20, 0);
}

// ---------------------------------------------------------------------
// The error results (`overflow`, `underflow`, `divideByZero`, `invalid`
// and their float versions).

function $muslOverflow(negative) {
  const y = 3.105036184601418e231;
  return (negative ? -y : y) * y;
}

function $muslUnderflow(negative) {
  const y = 1.2882297539194267e-231;
  return (negative ? -y : y) * y;
}

function $muslDivideByZero(negative) {
  return (negative ? -1.0 : 1.0) / 0.0;
}

function $muslInvalid(x) {
  return (x - x) / (x - x);
}

const $muslOverflowfY = $fround(1.5845633e29);
const $muslUnderflowfY = $fround(2.524355e-29);

function $muslOverflowf(negative) {
  const y = $muslOverflowfY;
  return $fround((negative ? -y : y) * y);
}

function $muslUnderflowf(negative) {
  const y = $muslUnderflowfY;
  return $fround((negative ? -y : y) * y);
}

function $muslDivideByZerof(negative) {
  return $fround((negative ? -1.0 : 1.0) / 0.0);
}

function $muslInvalidf(x) {
  return $fround($fround(x - x) / $fround(x - x));
}

// ---------------------------------------------------------------------
// sin, cos and tan: musl's sin.c, cos.c, tan.c, __sin.c, __cos.c,
// __tan.c, __rem_pio2.c and __rem_pio2_large.c.

// The integer value of an integral x with |x| < 2^51, as C's (int32_t)
// conversion (`integral`).
function $muslIntegral(x) {
  return $muslLow(x + 6755399441055744.0) | 0;
}

// x with its low word 0 (`highPart`).
function $muslHighPart(x) {
  return $muslWords($muslHigh(x), 0);
}

// `kernelSin`
function $muslKernelSin(x, y, hasTail) {
  const s1 = -1.66666666666666324348e-1;
  const s2 = 8.33333333332248946124e-3;
  const s3 = -1.98412698298579493134e-4;
  const s4 = 2.75573137070700676789e-6;
  const s5 = -2.50507602534068634195e-8;
  const s6 = 1.58969099521155010221e-10;
  const z = x * x;
  const w = z * z;
  const r = s2 + z * (s3 + z * s4) + z * w * (s5 + z * s6);
  const v = z * x;
  if (!hasTail) return x + v * (s1 + z * r);
  return x - (z * (0.5 * y - v * r) - y - v * s1);
}

// `kernelCos`
function $muslKernelCos(x, y) {
  const c1 = 4.16666666666666019037e-2;
  const c2 = -1.38888888888741095749e-3;
  const c3 = 2.48015872894767294178e-5;
  const c4 = -2.75573143513906633035e-7;
  const c5 = 2.0875723212981748279e-9;
  const c6 = -1.13596475577881948265e-11;
  const z = x * x;
  const w = z * z;
  const r = z * (c1 + z * (c2 + z * c3)) + w * w * (c4 + z * (c5 + z * c6));
  const hz = 0.5 * z;
  const oneLess = 1.0 - hz;
  return oneLess + (1.0 - oneLess - hz + (z * r - x * y));
}

// `kernelTan`
function $muslKernelTan(x0, y0, odd) {
  const t0 = 3.33333333333334091986e-1;
  const t1 = 1.33333333333201242699e-1;
  const t2 = 5.39682539762260521377e-2;
  const t3 = 2.18694882948595424599e-2;
  const t4 = 8.86323982359930005737e-3;
  const t5 = 3.59207910759131235356e-3;
  const t6 = 1.45620945432529025516e-3;
  const t7 = 5.88041240820264096874e-4;
  const t8 = 2.46463134818469906812e-4;
  const t9 = 7.817944429395570923e-5;
  const t10 = 7.14072491382608190305e-5;
  const t11 = -1.85586374855275456654e-5;
  const t12 = 2.59073051863633712884e-5;
  const pio4 = 7.85398163397448278999e-1;
  const pio4lo = 3.06161699786838301793e-17;
  const hx = $muslHigh(x0);
  const big = (hx & 0x7fffffff) >= 0x3fe59428;
  const negative = hx >>> 31 !== 0;
  let x = x0;
  let y = y0;
  if (big) {
    if (negative) {
      x = -x;
      y = -y;
    }
    x = pio4 - x + (pio4lo - y);
    y = 0.0;
  }
  const z = x * x;
  const w = z * z;
  const r = t1 + w * (t3 + w * (t5 + w * (t7 + w * (t9 + w * t11))));
  const v = z * (t2 + w * (t4 + w * (t6 + w * (t8 + w * (t10 + w * t12)))));
  const s = z * x;
  const rest = y + z * (s * (r + v) + y) + s * t0;
  const sum = x + rest;
  if (big) {
    const sign = odd ? -1.0 : 1.0;
    const value = sign - 2.0 * (x + (rest - (sum * sum) / (sum + sign)));
    return negative ? -value : value;
  }
  if (!odd) return sum;
  const sum0 = $muslHighPart(sum);
  const tail = rest - (sum0 - x);
  const a = -1.0 / sum;
  const a0 = $muslHighPart(a);
  return a0 + a * (1.0 + a0 * sum0 + a0 * tail);
}

// What `remPio2`, `remPio2f` and `remPio2Large` give: n, y0 and y1.
let $muslRemN = 0;
let $muslRemY0 = 0.0;
let $muslRemY1 = 0.0;

// `remPio2`: x as n * pi/2 + (y0 + y1), with |y0 + y1| <= pi/4, for
// |x| > pi/4.
function $muslRemPio2(x) {
  const toint = 6755399441055744.0;
  const pio4 = 7.853981633974483e-1;
  const invpio2 = 6.36619772367581382433e-1;
  const pio2_1 = 1.57079632673412561417;
  const pio2_1t = 6.07710050650619224932e-11;
  const pio2_2 = 6.0771005063039659766e-11;
  const pio2_2t = 2.02226624879595063154e-21;
  const pio2_3 = 2.0222662487111664558e-21;
  const pio2_3t = 8.47842766036889956997e-32;
  const high = $muslHigh(x);
  const low = $muslLow(x);
  const negative = high >>> 31 !== 0;
  const ix = high & 0x7fffffff;
  let z;
  let y0;
  if (ix <= 0x400f6a7a) {
    if ((ix & 0xfffff) !== 0x921fb) {
      if (ix <= 0x4002d97c) {
        if (!negative) {
          z = x - pio2_1;
          y0 = z - pio2_1t;
          return $muslRemSet(1, y0, z - y0 - pio2_1t);
        }
        z = x + pio2_1;
        y0 = z + pio2_1t;
        return $muslRemSet(-1, y0, z - y0 + pio2_1t);
      }
      if (!negative) {
        z = x - 2.0 * pio2_1;
        y0 = z - 2.0 * pio2_1t;
        return $muslRemSet(2, y0, z - y0 - 2.0 * pio2_1t);
      }
      z = x + 2.0 * pio2_1;
      y0 = z + 2.0 * pio2_1t;
      return $muslRemSet(-2, y0, z - y0 + 2.0 * pio2_1t);
    }
  } else if (ix <= 0x401c463b) {
    if (ix <= 0x4015fdbc) {
      if (ix !== 0x4012d97c) {
        if (!negative) {
          z = x - 3.0 * pio2_1;
          y0 = z - 3.0 * pio2_1t;
          return $muslRemSet(3, y0, z - y0 - 3.0 * pio2_1t);
        }
        z = x + 3.0 * pio2_1;
        y0 = z + 3.0 * pio2_1t;
        return $muslRemSet(-3, y0, z - y0 + 3.0 * pio2_1t);
      }
    } else if (ix !== 0x401921fb) {
      if (!negative) {
        z = x - 4.0 * pio2_1;
        y0 = z - 4.0 * pio2_1t;
        return $muslRemSet(4, y0, z - y0 - 4.0 * pio2_1t);
      }
      z = x + 4.0 * pio2_1;
      y0 = z + 4.0 * pio2_1t;
      return $muslRemSet(-4, y0, z - y0 + 4.0 * pio2_1t);
    }
  }
  // |x| ~< 2^20 * (pi/2), medium size.
  if (ix < 0x413921fb) {
    let f = x * invpio2 + toint - toint;
    let n = $muslIntegral(f);
    let r = x - f * pio2_1;
    let w = f * pio2_1t;
    if (r - w < -pio4) {
      n = n - 1;
      f = f - 1.0;
      r = x - f * pio2_1;
      w = f * pio2_1t;
    } else if (r - w > pio4) {
      n = n + 1;
      f = f + 1.0;
      r = x - f * pio2_1;
      w = f * pio2_1t;
    }
    y0 = r - w;
    const ex = ix >>> 20;
    let ey = ($muslHigh(y0) >>> 20) & 0x7ff;
    if (ex - ey > 16) {
      let t = r;
      w = f * pio2_2;
      r = t - w;
      w = f * pio2_2t - (t - r - w);
      y0 = r - w;
      ey = ($muslHigh(y0) >>> 20) & 0x7ff;
      if (ex - ey > 49) {
        t = r;
        w = f * pio2_3;
        r = t - w;
        w = f * pio2_3t - (t - r - w);
        y0 = r - w;
      }
    }
    return $muslRemSet(n, y0, r - y0 - w);
  }
  // inf or NaN
  if (ix >= 0x7ff00000) {
    return $muslRemSet(0, x - x, x - x);
  }
  // All other, large arguments: z = scalbn(|x|, 23 - ilogb(x)), in three
  // 24-bit pieces.
  const tx = $muslPieces;
  z = $muslWords((high & 0xfffff) | 0x41600000, low);
  let i = 0;
  while (i < 2) {
    const piece = $MathTrunc(z);
    tx[i] = piece;
    z = (z - piece) * 16777216.0;
    i = i + 1;
  }
  tx[2] = z;
  while (tx[i] === 0.0) i = i - 1;
  $muslRemPio2Large(tx, (ix >>> 20) - 1046, i + 1, true);
  if (negative) {
    return $muslRemSet(0 - $muslRemN, -$muslRemY0, -$muslRemY1);
  }
}

function $muslRemSet(n, y0, y1) {
  $muslRemN = n;
  $muslRemY0 = y0;
  $muslRemY1 = y1;
}

// `remPio2Large`'s inputs and its scratch arrays (`rt.scratch`), which
// each call writes before it reads them.
const $muslPieces = new $Float64ArrayCtor(3);
const $muslF20 = new $Float64ArrayCtor(20);
const $muslFq20 = new $Float64ArrayCtor(20);
const $muslQ20 = new $Float64ArrayCtor(20);
const $muslIq20 = new $muslInt32ArrayCtor(20);

// `remPio2Large`: x * 2/pi mod 1 as y0 + y1, and the low three bits of
// its integer part, for x = sum of x[i] * 2^(e0 - 24i), i < nx.
function $muslRemPio2Large(x, e0, nx, double) {
  const f = $muslF20;
  const fq = $muslFq20;
  const q = $muslQ20;
  const iq = $muslIq20;
  const ipio2 = $muslTwoOverPi;
  const pio2 = $muslPiOverTwo;
  const jk = double ? 4 : 3;
  const jp = jk;
  const jx = nx - 1;
  let jv = $MathTrunc((e0 - 3) / 24);
  if (jv < 0) jv = 0;
  let q0 = e0 - (jv + 1) * 24;
  let j = jv - jx;
  const m = jx + jk;
  let i = 0;
  while (i <= m) {
    f[i] = j < 0 ? 0.0 : ipio2[j];
    i = i + 1;
    j = j + 1;
  }
  i = 0;
  while (i <= jk) {
    let fw = 0.0;
    j = 0;
    while (j <= jx) {
      fw = fw + x[j] * f[jx + i - j];
      j = j + 1;
    }
    q[i] = fw;
    i = i + 1;
  }
  let jz = jk;
  let n = 0;
  let ih = 0;
  let z = 0.0;
  for (;;) {
    // Distill q into iq, reversed.
    i = 0;
    j = jz;
    z = q[jz];
    while (j > 0) {
      const fw = $MathTrunc(5.9604644775390625e-8 * z);
      iq[i] = $muslIntegral($MathTrunc(z - 16777216.0 * fw));
      z = q[j - 1] + fw;
      i = i + 1;
      j = j - 1;
    }
    z = $muslScaled(z, q0);
    z = z - 8.0 * $mathFloor(z * 0.125);
    n = $muslIntegral($MathTrunc(z));
    z = z - n;
    ih = 0;
    if (q0 > 0) {
      const last = jz - 1;
      const top = iq[last] >> (24 - q0);
      n = n + top;
      iq[last] = iq[last] - (top << (24 - q0));
      ih = iq[last] >> (23 - q0);
    } else if (q0 === 0) {
      ih = iq[jz - 1] >> 23;
    } else if (z >= 0.5) {
      ih = 2;
    }
    let carry = 0;
    if (ih > 0) {
      n = n + 1;
      i = 0;
      while (i < jz) {
        const word = iq[i];
        if (carry === 0) {
          if (word !== 0) {
            carry = 1;
            iq[i] = 0x1000000 - word;
          }
        } else {
          iq[i] = 0xffffff - word;
        }
        i = i + 1;
      }
      if (q0 === 1) {
        iq[jz - 1] = iq[jz - 1] & 0x7fffff;
      } else if (q0 === 2) {
        iq[jz - 1] = iq[jz - 1] & 0x3fffff;
      }
      if (ih === 2) {
        z = 1.0 - z;
        if (carry !== 0) z = z - $muslScaled(1.0, q0);
      }
    }
    // Recompute, if needed.
    if (z !== 0.0) break;
    let any = 0;
    i = jz - 1;
    while (i >= jk) {
      any = any | iq[i];
      i = i - 1;
    }
    if (any !== 0) break;
    let k = 1;
    while (iq[jk - k] === 0) k = k + 1;
    i = jz + 1;
    while (i <= jz + k) {
      f[jx + i] = ipio2[jv + i];
      let fw = 0.0;
      j = 0;
      while (j <= jx) {
        fw = fw + x[j] * f[jx + i - j];
        j = j + 1;
      }
      q[i] = fw;
      i = i + 1;
    }
    jz = jz + k;
  }
  // Chop off the zero terms.
  if (z === 0.0) {
    jz = jz - 1;
    q0 = q0 - 24;
    while (iq[jz] === 0) {
      jz = jz - 1;
      q0 = q0 - 24;
    }
  } else {
    z = $muslScaled(z, -q0);
    if (z >= 16777216.0) {
      const fw = $MathTrunc(5.9604644775390625e-8 * z);
      iq[jz] = $muslIntegral($MathTrunc(z - 16777216.0 * fw));
      jz = jz + 1;
      q0 = q0 + 24;
      iq[jz] = $muslIntegral(fw);
    } else {
      iq[jz] = $muslIntegral($MathTrunc(z));
    }
  }
  let fw = $muslScaled(1.0, q0);
  i = jz;
  while (i >= 0) {
    q[i] = fw * iq[i];
    fw = fw * 5.9604644775390625e-8;
    i = i - 1;
  }
  i = jz;
  while (i >= 0) {
    fw = 0.0;
    let k = 0;
    while (k <= jp && k <= jz - i) {
      fw = fw + pio2[k] * q[i + k];
      k = k + 1;
    }
    fq[jz - i] = fw;
    i = i - 1;
  }
  fw = 0.0;
  i = jz;
  while (i >= 0) {
    fw = fw + fq[i];
    i = i - 1;
  }
  const y0 = ih === 0 ? fw : -fw;
  if (!double) return $muslRemSet(n & 7, y0, 0.0);
  fw = fq[0] - fw;
  i = 1;
  while (i <= jz) {
    fw = fw + fq[i];
    i = i + 1;
  }
  return $muslRemSet(n & 7, y0, ih === 0 ? fw : -fw);
}

function $muslSin(x) {
  const ix = $muslHigh(x) & 0x7fffffff;
  if (ix <= 0x3fe921fb) {
    if (ix < 0x3e500000) return x;
    return $muslKernelSin(x, 0.0, false);
  }
  if (ix >= 0x7ff00000) return x - x;
  $muslRemPio2(x);
  const y0 = $muslRemY0;
  const y1 = $muslRemY1;
  const quadrant = $muslRemN & 3;
  if (quadrant === 0) return $muslKernelSin(y0, y1, true);
  if (quadrant === 1) return $muslKernelCos(y0, y1);
  if (quadrant === 2) return -$muslKernelSin(y0, y1, true);
  return -$muslKernelCos(y0, y1);
}

function $muslCos(x) {
  const ix = $muslHigh(x) & 0x7fffffff;
  if (ix <= 0x3fe921fb) {
    if (ix < 0x3e46a09e) return 1.0;
    return $muslKernelCos(x, 0.0);
  }
  if (ix >= 0x7ff00000) return x - x;
  $muslRemPio2(x);
  const y0 = $muslRemY0;
  const y1 = $muslRemY1;
  const quadrant = $muslRemN & 3;
  if (quadrant === 0) return $muslKernelCos(y0, y1);
  if (quadrant === 1) return -$muslKernelSin(y0, y1, true);
  if (quadrant === 2) return -$muslKernelCos(y0, y1);
  return $muslKernelSin(y0, y1, true);
}

function $muslTan(x) {
  const ix = $muslHigh(x) & 0x7fffffff;
  if (ix <= 0x3fe921fb) {
    if (ix < 0x3e400000) return x;
    return $muslKernelTan(x, 0.0, false);
  }
  if (ix >= 0x7ff00000) return x - x;
  $muslRemPio2(x);
  return $muslKernelTan($muslRemY0, $muslRemY1, ($muslRemN & 1) !== 0);
}

// ---------------------------------------------------------------------
// sinf, cosf and tanf: musl's sinf.c, cosf.c, tanf.c, __sindf.c,
// __cosdf.c, __tandf.c and __rem_pio2f.c. Each works in float64 and
// rounds once at the end.

// `kernelSindf`
function $muslKernelSindf(x) {
  const s1 = -1.6666666641626524e-1;
  const s2 = 8.333329385889463e-3;
  const s3 = -1.9839334836096632e-4;
  const s4 = 2.718311493989822e-6;
  const z = x * x;
  const w = z * z;
  const r = s3 + z * s4;
  const s = z * x;
  return $fround(x + s * (s1 + z * s2) + s * w * r);
}

// `kernelCosdf`
function $muslKernelCosdf(x) {
  const c0 = -4.99999997251031e-1;
  const c1 = 4.166662332373906e-2;
  const c2 = -1.388676377460993e-3;
  const c3 = 2.439044879627741e-5;
  const z = x * x;
  const w = z * z;
  const r = c2 + z * c3;
  return $fround(1.0 + z * c0 + w * c1 + w * z * r);
}

// `kernelTandf`
function $muslKernelTandf(x, odd) {
  const t0 = 3.333313950307914e-1;
  const t1 = 1.3339200271297674e-1;
  const t2 = 5.338123784456704e-2;
  const t3 = 2.4528318116654728e-2;
  const t4 = 2.974357433599673e-3;
  const t5 = 9.465647849436732e-3;
  const z = x * x;
  const r = t4 + z * t5;
  const t = t2 + z * t3;
  const w = z * z;
  const s = z * x;
  const u = t0 + z * t1;
  const sum = x + s * u + s * w * (t + w * r);
  return $fround(odd ? -1.0 / sum : sum);
}

// `remPio2f`: x as n * pi/2 + y, with |y| <= pi/4; y is a float64, in
// `$muslRemY0`.
function $muslRemPio2f(x) {
  const toint = 6755399441055744.0;
  const pio4 = 7.853981852531433e-1;
  const invpio2 = 6.36619772367581382433e-1;
  const pio2_1 = 1.5707963109016418457;
  const pio2_1t = 1.58932547735281966916e-8;
  const u = $muslBitsf(x);
  const ix = u & 0x7fffffff;
  const wide = x;
  if (ix < 0x4dc90fdb) {
    let f = wide * invpio2 + toint - toint;
    let n = $muslIntegral(f);
    let y = wide - f * pio2_1 - f * pio2_1t;
    if (y < -pio4) {
      n = n - 1;
      f = f - 1.0;
      y = wide - f * pio2_1 - f * pio2_1t;
    } else if (y > pio4) {
      n = n + 1;
      f = f + 1.0;
      y = wide - f * pio2_1 - f * pio2_1t;
    }
    return $muslRemSet(n, y, 0.0);
  }
  if (ix >= 0x7f800000) {
    return $muslRemSet(0, $fround(x - x), 0.0);
  }
  // Scale x into [2^23, 2^24 - 1]; e0 = ilogb(|x|) - 23, positive.
  const e0 = (ix >>> 23) - 150;
  const tx = $muslPieces;
  tx[0] = $muslFromBitsf((ix - (e0 << 23)) >>> 0);
  $muslRemPio2Large(tx, e0, 1, false);
  if (u >>> 31 !== 0) return $muslRemSet(0 - $muslRemN, -$muslRemY0, 0.0);
}

function $muslSinf(x) {
  const s1pio2 = 1.5707963267948966;
  const s2pio2 = 3.141592653589793;
  const s3pio2 = 4.71238898038469;
  const s4pio2 = 6.283185307179586;
  const u = $muslBitsf(x);
  const negative = u >>> 31 !== 0;
  const ix = u & 0x7fffffff;
  const wide = x;
  if (ix <= 0x3f490fda) {
    if (ix < 0x39800000) return x;
    return $muslKernelSindf(wide);
  }
  if (ix <= 0x407b53d1) {
    if (ix <= 0x4016cbe3) {
      if (negative) return -$muslKernelCosdf(wide + s1pio2);
      return $muslKernelCosdf(wide - s1pio2);
    }
    return $muslKernelSindf(negative ? -(wide + s2pio2) : -(wide - s2pio2));
  }
  if (ix <= 0x40e231d5) {
    if (ix <= 0x40afeddf) {
      if (negative) return $muslKernelCosdf(wide + s3pio2);
      return -$muslKernelCosdf(wide - s3pio2);
    }
    return $muslKernelSindf(negative ? wide + s4pio2 : wide - s4pio2);
  }
  if (ix >= 0x7f800000) return $fround(x - x);
  $muslRemPio2f(x);
  const y = $muslRemY0;
  const quadrant = $muslRemN & 3;
  if (quadrant === 0) return $muslKernelSindf(y);
  if (quadrant === 1) return $muslKernelCosdf(y);
  if (quadrant === 2) return $muslKernelSindf(-y);
  return -$muslKernelCosdf(y);
}

function $muslCosf(x) {
  const c1pio2 = 1.5707963267948966;
  const c2pio2 = 3.141592653589793;
  const c3pio2 = 4.71238898038469;
  const c4pio2 = 6.283185307179586;
  const u = $muslBitsf(x);
  const negative = u >>> 31 !== 0;
  const ix = u & 0x7fffffff;
  const wide = x;
  if (ix <= 0x3f490fda) {
    if (ix < 0x39800000) return 1.0;
    return $muslKernelCosdf(wide);
  }
  if (ix <= 0x407b53d1) {
    if (ix > 0x4016cbe3) {
      return -$muslKernelCosdf(negative ? wide + c2pio2 : wide - c2pio2);
    }
    if (negative) return $muslKernelSindf(wide + c1pio2);
    return $muslKernelSindf(c1pio2 - wide);
  }
  if (ix <= 0x40e231d5) {
    if (ix > 0x40afeddf) {
      return $muslKernelCosdf(negative ? wide + c4pio2 : wide - c4pio2);
    }
    if (negative) return $muslKernelSindf(-wide - c3pio2);
    return $muslKernelSindf(wide - c3pio2);
  }
  if (ix >= 0x7f800000) return $fround(x - x);
  $muslRemPio2f(x);
  const y = $muslRemY0;
  const quadrant = $muslRemN & 3;
  if (quadrant === 0) return $muslKernelCosdf(y);
  if (quadrant === 1) return $muslKernelSindf(-y);
  if (quadrant === 2) return -$muslKernelCosdf(y);
  return $muslKernelSindf(y);
}

function $muslTanf(x) {
  const t1pio2 = 1.5707963267948966;
  const t2pio2 = 3.141592653589793;
  const t3pio2 = 4.71238898038469;
  const t4pio2 = 6.283185307179586;
  const u = $muslBitsf(x);
  const negative = u >>> 31 !== 0;
  const ix = u & 0x7fffffff;
  const wide = x;
  if (ix <= 0x3f490fda) {
    if (ix < 0x39800000) return x;
    return $muslKernelTandf(wide, false);
  }
  if (ix <= 0x407b53d1) {
    if (ix <= 0x4016cbe3) {
      return $muslKernelTandf(negative ? wide + t1pio2 : wide - t1pio2, true);
    }
    return $muslKernelTandf(negative ? wide + t2pio2 : wide - t2pio2, false);
  }
  if (ix <= 0x40e231d5) {
    if (ix <= 0x40afeddf) {
      return $muslKernelTandf(negative ? wide + t3pio2 : wide - t3pio2, true);
    }
    return $muslKernelTandf(negative ? wide + t4pio2 : wide - t4pio2, false);
  }
  if (ix >= 0x7f800000) return $fround(x - x);
  $muslRemPio2f(x);
  return $muslKernelTandf($muslRemY0, ($muslRemN & 1) !== 0);
}

// ---------------------------------------------------------------------
// atan2: musl's atan2.c and atan.c, and atan2f.c and atanf.c.

// `arcTan`
function $muslArcTan(x0) {
  const atanhi0 = 4.63647609000806093515e-1;
  const atanhi1 = 7.85398163397448278999e-1;
  const atanhi2 = 9.82793723247329054082e-1;
  const atanhi3 = 1.570796326794896558;
  const atanlo0 = 2.26987774529616870924e-17;
  const atanlo1 = 3.06161699786838301793e-17;
  const atanlo2 = 1.39033110312309984516e-17;
  const atanlo3 = 6.12323399573676603587e-17;
  const at0 = 3.33333333333329318027e-1;
  const at1 = -1.99999999998764832476e-1;
  const at2 = 1.42857142725034663711e-1;
  const at3 = -1.1111110405462355788e-1;
  const at4 = 9.09088713343650656196e-2;
  const at5 = -7.69187620504482999495e-2;
  const at6 = 6.66107313738753120669e-2;
  const at7 = -5.83357013379057348645e-2;
  const at8 = 4.97687799461593236017e-2;
  const at9 = -3.6531572744216915527e-2;
  const at10 = 1.62858201153657823623e-2;
  const hx = $muslHigh(x0);
  const negative = hx >>> 31 !== 0;
  const ix = hx & 0x7fffffff;
  let x = x0;
  let id = -1;
  if (ix >= 0x44100000) {
    if (x !== x) return x;
    const z = atanhi3 + 7.52316384526264e-37;
    return negative ? -z : z;
  }
  if (ix < 0x3fdc0000) {
    if (ix < 0x3e400000) return x;
  } else {
    x = $mathAbs(x);
    if (ix < 0x3ff30000) {
      if (ix < 0x3fe60000) {
        id = 0;
        x = (2.0 * x - 1.0) / (2.0 + x);
      } else {
        id = 1;
        x = (x - 1.0) / (x + 1.0);
      }
    } else if (ix < 0x40038000) {
      id = 2;
      x = (x - 1.5) / (1.0 + 1.5 * x);
    } else {
      id = 3;
      x = -1.0 / x;
    }
  }
  const z = x * x;
  const w = z * z;
  const s1 = z * (at0 + w * (at2 + w * (at4 + w * (at6 + w * (at8 + w * at10)))));
  const s2 = w * (at1 + w * (at3 + w * (at5 + w * (at7 + w * at9))));
  if (id < 0) return x - x * (s1 + s2);
  const hi = id === 0 ? atanhi0 : id === 1 ? atanhi1 : id === 2 ? atanhi2 : atanhi3;
  const lo = id === 0 ? atanlo0 : id === 1 ? atanlo1 : id === 2 ? atanlo2 : atanlo3;
  const result = hi - (x * (s1 + s2) - lo - x);
  return negative ? -result : result;
}

function $muslAtan2(y, x) {
  const pi = 3.141592653589793116;
  const pi_lo = 1.2246467991473531772e-16;
  if (x !== x || y !== y) return x + y;
  let ix = $muslHigh(x);
  const lx = $muslLow(x);
  let iy = $muslHigh(y);
  const ly = $muslLow(y);
  if (ix === 0x3ff00000 && lx === 0) return $muslArcTan(y);
  const m = ((iy >>> 31) & 1) | ((ix >>> 30) & 2);
  ix = ix & 0x7fffffff;
  iy = iy & 0x7fffffff;
  if (iy === 0 && ly === 0) {
    if (m <= 1) return y;
    return m === 2 ? pi : -pi;
  }
  if (ix === 0 && lx === 0) return (m & 1) !== 0 ? -pi / 2.0 : pi / 2.0;
  if (ix === 0x7ff00000) {
    if (iy === 0x7ff00000) {
      if (m === 0) return pi / 4.0;
      if (m === 1) return -pi / 4.0;
      if (m === 2) return (3.0 * pi) / 4.0;
      return (-3.0 * pi) / 4.0;
    }
    if (m === 0) return 0.0;
    if (m === 1) return -0.0;
    if (m === 2) return pi;
    return -pi;
  }
  if (ix + 0x4000000 < iy || iy === 0x7ff00000) return (m & 1) !== 0 ? -pi / 2.0 : pi / 2.0;
  const z = (m & 2) !== 0 && iy + 0x4000000 < ix ? 0.0 : $muslArcTan($mathAbs(y / x));
  if (m === 0) return z;
  if (m === 1) return -z;
  if (m === 2) return pi - (z - pi_lo);
  return z - pi_lo - pi;
}

const $muslAtanhi0f = $fround(4.6364760399e-1);
const $muslAtanhi1f = $fround(7.8539812565e-1);
const $muslAtanhi2f = $fround(9.8279368877e-1);
const $muslAtanhi3f = $fround(1.5707962513);
const $muslAtanlo0f = $fround(5.012158244e-9);
const $muslAtanlo1f = $fround(3.7748947079e-8);
const $muslAtanlo2f = $fround(3.447321717e-8);
const $muslAtanlo3f = $fround(7.5497894159e-8);
const $muslAt0f = $fround(3.3333328366e-1);
const $muslAt1f = $fround(-1.9999158382e-1);
const $muslAt2f = $fround(1.4253635705e-1);
const $muslAt3f = $fround(-1.0648017377e-1);
const $muslAt4f = $fround(6.1687607318e-2);
const $muslAtanTinyf = $fround(7.523164e-37);

// `arcTanf`: every operation in float32.
function $muslArcTanf(x0) {
  const u = $muslBitsf(x0);
  const negative = u >>> 31 !== 0;
  const ix = u & 0x7fffffff;
  let x = x0;
  let id = -1;
  if (ix >= 0x4c800000) {
    if (x !== x) return x;
    const z = $fround($muslAtanhi3f + $muslAtanTinyf);
    return negative ? -z : z;
  }
  if (ix < 0x3ee00000) {
    if (ix < 0x39800000) return x;
  } else {
    x = $mathAbs(x);
    if (ix < 0x3f980000) {
      if (ix < 0x3f300000) {
        id = 0;
        x = $fround($fround($fround(2.0 * x) - 1.0) / $fround(2.0 + x));
      } else {
        id = 1;
        x = $fround($fround(x - 1.0) / $fround(x + 1.0));
      }
    } else if (ix < 0x401c0000) {
      id = 2;
      x = $fround($fround(x - 1.5) / $fround(1.0 + $fround(1.5 * x)));
    } else {
      id = 3;
      x = $fround(-1.0 / x);
    }
  }
  const z = $fround(x * x);
  const w = $fround(z * z);
  const s1 = $fround(z * $fround($muslAt0f + $fround(w * $fround($muslAt2f + $fround(w * $muslAt4f)))));
  const s2 = $fround(w * $fround($muslAt1f + $fround(w * $muslAt3f)));
  if (id < 0) return $fround(x - $fround(x * $fround(s1 + s2)));
  const hi = id === 0 ? $muslAtanhi0f : id === 1 ? $muslAtanhi1f : id === 2 ? $muslAtanhi2f : $muslAtanhi3f;
  const lo = id === 0 ? $muslAtanlo0f : id === 1 ? $muslAtanlo1f : id === 2 ? $muslAtanlo2f : $muslAtanlo3f;
  const result = $fround(hi - $fround($fround($fround(x * $fround(s1 + s2)) - lo) - x));
  return negative ? -result : result;
}

const $muslPif = $fround(3.141592741);
const $muslPiLof = $fround(-8.7422776573e-8);

function $muslAtan2f(y, x) {
  const pi = $muslPif;
  const pi_lo = $muslPiLof;
  if (x !== x || y !== y) return $fround(x + y);
  let ix = $muslBitsf(x);
  let iy = $muslBitsf(y);
  if (ix === 0x3f800000) return $muslArcTanf(y);
  const m = ((iy >>> 31) & 1) | ((ix >>> 30) & 2);
  ix = ix & 0x7fffffff;
  iy = iy & 0x7fffffff;
  if (iy === 0) {
    if (m <= 1) return y;
    return m === 2 ? pi : -pi;
  }
  if (ix === 0) return (m & 1) !== 0 ? $fround(-pi / 2.0) : $fround(pi / 2.0);
  if (ix === 0x7f800000) {
    if (iy === 0x7f800000) {
      if (m === 0) return $fround(pi / 4.0);
      if (m === 1) return $fround(-pi / 4.0);
      if (m === 2) return $fround($fround(3.0 * pi) / 4.0);
      return $fround($fround(-3.0 * pi) / 4.0);
    }
    if (m === 0) return 0.0;
    if (m === 1) return -0.0;
    if (m === 2) return pi;
    return -pi;
  }
  if (ix + 0xd000000 < iy || iy === 0x7f800000) {
    return (m & 1) !== 0 ? $fround(-pi / 2.0) : $fround(pi / 2.0);
  }
  const z = (m & 2) !== 0 && iy + 0xd000000 < ix ? 0.0 : $muslArcTanf($mathAbs($fround(y / x)));
  if (m === 0) return z;
  if (m === 1) return -z;
  if (m === 2) return $fround(pi - $fround(z - pi_lo));
  return $fround($fround(z - pi_lo) - pi);
}

// ---------------------------------------------------------------------
// hypot: musl's hypot.c and hypotf.c.

// x * x as hi + lo, exactly (`square`), in `$muslSquareHi` and
// `$muslSquareLo`.
let $muslSquareHi = 0.0;
let $muslSquareLo = 0.0;

function $muslSquare(x) {
  const split = 134217729.0;
  const xc = x * split;
  const xh = x - xc + xc;
  const xl = x - xh;
  const hi = x * x;
  $muslSquareHi = hi;
  $muslSquareLo = xh * xh - hi + 2.0 * xh * xl + xl * xl;
}

function $muslHypot(x0, y0) {
  let xHigh = $muslHigh(x0) & 0x7fffffff;
  let xLow = $muslLow(x0);
  let yHigh = $muslHigh(y0) & 0x7fffffff;
  let yLow = $muslLow(y0);
  // |x| >= |y|
  if (xHigh < yHigh || (xHigh === yHigh && xLow < yLow)) {
    const th = xHigh;
    const tl = xLow;
    xHigh = yHigh;
    xLow = yLow;
    yHigh = th;
    yLow = tl;
  }
  const ex = xHigh >>> 20;
  const ey = yHigh >>> 20;
  let x = $muslWords(xHigh, xLow);
  let y = $muslWords(yHigh, yLow);
  if (ey === 0x7ff) return y;
  if (ex === 0x7ff || (yHigh === 0 && yLow === 0)) return x;
  if (ex - ey > 64) return x + y;
  let z = 1.0;
  if (ex > 0x5fd) {
    z = 5.260135901548374e210;
    x = x * 1.90109156629516e-211;
    y = y * 1.90109156629516e-211;
  } else if (ey < 0x23d) {
    z = 1.90109156629516e-211;
    x = x * 5.260135901548374e210;
    y = y * 5.260135901548374e210;
  }
  $muslSquare(x);
  const hx = $muslSquareHi;
  const lx = $muslSquareLo;
  $muslSquare(y);
  const hy = $muslSquareHi;
  const ly = $muslSquareLo;
  return z * $mathSqrt(ly + lx + hy + hx);
}

const $muslHypotBigf = $fround(1.2379401e27);
const $muslHypotSmallf = $fround(8.077936e-28);

function $muslHypotf(x0, y0) {
  let ux = $muslBitsf(x0) & 0x7fffffff;
  let uy = $muslBitsf(y0) & 0x7fffffff;
  if (ux < uy) {
    const t = ux;
    ux = uy;
    uy = t;
  }
  let x = $muslFromBitsf(ux);
  let y = $muslFromBitsf(uy);
  if (uy === 0x7f800000) return y;
  if (ux >= 0x7f800000 || uy === 0 || ux - uy >= 0xc800000) return $fround(x + y);
  let z = 1.0;
  if (ux >= 0x5d800000) {
    z = $muslHypotBigf;
    x = $fround(x * $muslHypotSmallf);
    y = $fround(y * $muslHypotSmallf);
  } else if (uy < 0x21800000) {
    z = $muslHypotSmallf;
    x = $fround(x * $muslHypotBigf);
    y = $fround(y * $muslHypotBigf);
  }
  const sum = x * x + y * y;
  return $fround(z * $fround($mathSqrt($fround(sum))));
}

// ---------------------------------------------------------------------
// log10: musl's log10.c and log10f.c.

function $muslLog10(x0) {
  const ivln10hi = 4.34294481878168880939e-1;
  const ivln10lo = 2.50829467116452752298e-11;
  const log10_2hi = 3.01029995663611771306e-1;
  const log10_2lo = 3.69423907715893078616e-13;
  const lg1 = 6.66666666666673513e-1;
  const lg2 = 3.999999999940941908e-1;
  const lg3 = 2.857142874366239149e-1;
  const lg4 = 2.222219843214978396e-1;
  const lg5 = 1.818357216161805012e-1;
  const lg6 = 1.531383769920937332e-1;
  const lg7 = 1.479819860511658591e-1;
  let x = x0;
  let hx = $muslHigh(x);
  let low = $muslLow(x);
  let k = 0;
  if (hx < 0x100000 || hx >>> 31 !== 0) {
    if ((hx & 0x7fffffff) === 0 && low === 0) return -1.0 / (x * x);
    if (hx >>> 31 !== 0) return (x - x) / 0.0;
    k = k - 54;
    x = x * 1.8014398509481984e16;
    hx = $muslHigh(x);
    low = $muslLow(x);
  } else if (hx >= 0x7ff00000) {
    return x;
  } else if (hx === 0x3ff00000 && low === 0) {
    return 0.0;
  }
  hx = (hx + 0x95f62) >>> 0;
  k = k + (hx >>> 20) - 0x3ff;
  hx = ((hx & 0xfffff) + 0x3fe6a09e) >>> 0;
  x = $muslWords(hx, low);
  const f = x - 1.0;
  const hfsq = 0.5 * f * f;
  const s = f / (2.0 + f);
  const z = s * s;
  const w = z * z;
  const t1 = w * (lg2 + w * (lg4 + w * lg6));
  const t2 = z * (lg1 + w * (lg3 + w * (lg5 + w * lg7)));
  const r = t2 + t1;
  const hi = $muslHighPart(f - hfsq);
  const lo = f - hi - hfsq + s * (hfsq + r);
  let valHi = hi * ivln10hi;
  const dk = k;
  const y = dk * log10_2hi;
  let valLo = dk * log10_2lo + (lo + hi) * ivln10lo + lo * ivln10hi;
  const sum = y + valHi;
  valLo = valLo + (y - sum + valHi);
  valHi = sum;
  return valLo + valHi;
}

const $muslIvln10hif = $fround(4.3432617188e-1);
const $muslIvln10lof = $fround(-3.1689971365e-5);
const $muslLog10_2hif = $fround(3.0102920532e-1);
const $muslLog10_2lof = $fround(7.9034151668e-7);
const $muslLg1f = $fround(6.666666e-1);
const $muslLg2f = $fround(4.0000972e-1);
const $muslLg3f = $fround(2.8498787e-1);
const $muslLg4f = $fround(2.4279079e-1);

// `log10f`: every operation in float32.
function $muslLog10f(x0) {
  let x = x0;
  let ix = $muslBitsf(x);
  let k = 0;
  if (ix < 0x800000 || ix >>> 31 !== 0) {
    if ((ix & 0x7fffffff) === 0) return $fround(-1.0 / $fround(x * x));
    if (ix >>> 31 !== 0) return $fround($fround(x - x) / 0.0);
    k = k - 25;
    x = $fround(x * 33554432.0);
    ix = $muslBitsf(x);
  } else if (ix >= 0x7f800000) {
    return x;
  } else if (ix === 0x3f800000) {
    return 0.0;
  }
  ix = (ix + 0x4afb0d) >>> 0;
  k = k + (ix >>> 23) - 0x7f;
  ix = ((ix & 0x7fffff) + 0x3f3504f3) >>> 0;
  x = $muslFromBitsf(ix);
  const f = $fround(x - 1.0);
  const s = $fround(f / $fround(2.0 + f));
  const z = $fround(s * s);
  const w = $fround(z * z);
  const t1 = $fround(w * $fround($muslLg2f + $fround(w * $muslLg4f)));
  const t2 = $fround(z * $fround($muslLg1f + $fround(w * $muslLg3f)));
  const r = $fround(t2 + t1);
  const hfsq = $fround($fround(0.5 * f) * f);
  const hi = $muslFromBitsf(($muslBitsf($fround(f - hfsq)) & 0xfffff000) >>> 0);
  const lo = $fround($fround($fround(f - hi) - hfsq) + $fround(s * $fround(hfsq + r)));
  const dk = k;
  let sum = $fround(dk * $muslLog10_2lof);
  sum = $fround(sum + $fround($fround(lo + hi) * $muslIvln10lof));
  sum = $fround(sum + $fround(lo * $muslIvln10hif));
  sum = $fround(sum + $fround(hi * $muslIvln10hif));
  return $fround(sum + $fround(dk * $muslLog10_2hif));
}

// ---------------------------------------------------------------------
// exp, exp2, log, log2 and pow: musl's exp.c, exp2.c, log.c, log2.c and
// pow.c, Arm's optimized-routines code, with no FMA. runtime/math.lsc's
// uint64 values are two words here: `...High` and `...Low`. Of `ki`, the
// bits of kd, only the low word is used: its low 7 bits index the table,
// its low 19 bits shifted by 45 reach only the high word, and its bit 31
// is k's sign.

// The top 12 bits of x: its sign and exponent (`top12`).
function $muslTop12(x) {
  return $muslHigh(x) >>> 20;
}

// The table entry `at` of `$muslExpTable`'s words, as `expTable`'s uint64
// `table.offset(at * 8)`.
function $muslExpHigh(at) {
  return $muslExpWords[at * 2 + $f64Hi];
}

function $muslExpLow(at) {
  return $muslExpWords[at * 2 + $f64Lo];
}

// `expSpecial`, for sbits as two words.
function $muslExpSpecial(tmp, sbitsHigh, sbitsLow, kiLow) {
  if ((kiLow & 0x80000000) === 0) {
    const scale = $muslWords((sbitsHigh - 0x3f100000) >>> 0, sbitsLow);
    return 5.486124068793689e303 * (scale + scale * tmp);
  }
  const scale = $muslWords((sbitsHigh + 0x3fe00000) >>> 0, sbitsLow);
  let y = scale + scale * tmp;
  if (y < 1.0) {
    const hi = 1.0 + y;
    const lo = 1.0 - hi + y + (scale - y + scale * tmp);
    y = hi + lo - 1.0;
    if (y === 0.0) y = 0.0;
  }
  return 2.2250738585072014e-308 * y;
}

function $muslExp(x) {
  const invln2n = 1.846649652337873e2;
  const negln2hin = -5.415212348111709e-3;
  const negln2lon = -1.2864023111638346e-14;
  const shift = 6.755399441055744e15;
  const c2 = 4.9999999999996786e-1;
  const c3 = 1.6666666666665886e-1;
  const c4 = 4.16666808410674e-2;
  const c5 = 8.333335853059549e-3;
  let abstop = $muslTop12(x) & 0x7ff;
  if (((abstop - 0x3c9) >>> 0) >= 0x3f) {
    if (((abstop - 0x3c9) >>> 0) >= 0x80000000) return 1.0 + x;
    if (abstop >= 0x409) {
      if ($muslHigh(x) === 0xfff00000 && $muslLow(x) === 0) return 0.0;
      if (abstop >= 0x7ff) return 1.0 + x;
      if ($muslHigh(x) >>> 31 !== 0) return $muslUnderflow(false);
      return $muslOverflow(false);
    }
    abstop = 0;
  }
  const z = invln2n * x;
  let kd = z + shift;
  const kiLow = $muslLow(kd);
  kd = kd - shift;
  const r = x + kd * negln2hin + kd * negln2lon;
  const at = (kiLow & 127) * 2;
  const tail = $muslExpTable[at];
  const sbitsHigh = ($muslExpHigh(at + 1) + (kiLow << 13)) >>> 0;
  const sbitsLow = $muslExpLow(at + 1);
  const r2 = r * r;
  const tmp = tail + r + r2 * (c2 + r * c3) + r2 * r2 * (c4 + r * c5);
  if (abstop === 0) return $muslExpSpecial(tmp, sbitsHigh, sbitsLow, kiLow);
  const scale = $muslWords(sbitsHigh, sbitsLow);
  return scale + scale * tmp;
}

// `exp2Special`
function $muslExp2Special(tmp, sbitsHigh, sbitsLow, kiLow) {
  if ((kiLow & 0x80000000) === 0) {
    const scale = $muslWords((sbitsHigh - 0x00100000) >>> 0, sbitsLow);
    return 2.0 * (scale + scale * tmp);
  }
  const scale = $muslWords((sbitsHigh + 0x3fe00000) >>> 0, sbitsLow);
  let y = scale + scale * tmp;
  if (y < 1.0) {
    const hi = 1.0 + y;
    const lo = 1.0 - hi + y + (scale - y + scale * tmp);
    y = hi + lo - 1.0;
    if (y === 0.0) y = 0.0;
  }
  return 2.2250738585072014e-308 * y;
}

function $muslExp2(x) {
  const shift = 5.2776558133248e13;
  const c1 = 6.931471805599453e-1;
  const c2 = 2.4022650695909065e-1;
  const c3 = 5.55041086686087e-2;
  const c4 = 9.618131975721055e-3;
  const c5 = 1.3332074570119598e-3;
  let abstop = $muslTop12(x) & 0x7ff;
  if (((abstop - 0x3c9) >>> 0) >= 0x3f) {
    if (((abstop - 0x3c9) >>> 0) >= 0x80000000) return 1.0 + x;
    const high = $muslHigh(x);
    const low = $muslLow(x);
    if (abstop >= 0x409) {
      if (high === 0xfff00000 && low === 0) return 0.0;
      if (abstop >= 0x7ff) return 1.0 + x;
      if (high >>> 31 === 0) return $muslOverflow(false);
      // x <= -1075
      if ($muslAtLeast(high, low, 0xc090cc00, 0)) return $muslUnderflow(false);
    }
    // |x| > 928: x's bits shifted left by 1, against 0x811a000000000000.
    const shiftedHigh = ((high << 1) | (low >>> 31)) >>> 0;
    const shiftedLow = (low << 1) >>> 0;
    if (shiftedHigh > 0x811a0000 || (shiftedHigh === 0x811a0000 && shiftedLow > 0)) abstop = 0;
  }
  let kd = x + shift;
  const kiLow = $muslLow(kd);
  kd = kd - shift;
  const r = x - kd;
  const at = (kiLow & 127) * 2;
  const tail = $muslExpTable[at];
  const sbitsHigh = ($muslExpHigh(at + 1) + (kiLow << 13)) >>> 0;
  const sbitsLow = $muslExpLow(at + 1);
  const r2 = r * r;
  const tmp = tail + r * c1 + r2 * (c2 + r * c3) + r2 * r2 * (c4 + r * c5);
  if (abstop === 0) return $muslExp2Special(tmp, sbitsHigh, sbitsLow, kiLow);
  const scale = $muslWords(sbitsHigh, sbitsLow);
  return scale + scale * tmp;
}

function $muslLog(x) {
  const ln2hi = 6.931471805598903e-1;
  const ln2lo = 5.497923018708371e-14;
  const b0 = -5e-1;
  const b1 = 3.333333333333352e-1;
  const b2 = -2.4999999999998432e-1;
  const b3 = 1.9999999999320328e-1;
  const b4 = -1.6666666669929706e-1;
  const b5 = 1.4285715076560868e-1;
  const b6 = -1.2499997863982555e-1;
  const b7 = 1.1110712032936046e-1;
  const b8 = -1.0000486757818193e-1;
  const b9 = 9.181994006195467e-2;
  const b10 = -8.328363062289341e-2;
  const a0 = -5.000000000000001e-1;
  const a1 = 3.3333333331825593e-1;
  const a2 = -2.499999999622955e-1;
  const a3 = 2.0000304511814496e-1;
  const a4 = -1.6667054827627667e-1;
  let high = $muslHigh(x);
  let low = $muslLow(x);
  const top = high >>> 16;
  // x close to 1.0: ix - 0x3fee000000000000 < 0x3090000000000.
  if (((high - 0x3fee0000) >>> 0) < 0x30900) {
    if (high === 0x3ff00000 && low === 0) return 0.0;
    const r = x - 1.0;
    const r2 = r * r;
    const r3 = r * r2;
    let y =
      r3 *
      (b1 + r * b2 + r2 * b3 + r3 * (b4 + r * b5 + r2 * b6 + r3 * (b7 + r * b8 + r2 * b9 + r3 * b10)));
    const w = r * 134217728.0;
    const rhi = r + w - w;
    const rlo = r - rhi;
    const v = rhi * rhi * b0;
    const hi = r + v;
    let lo = r - hi + v;
    lo = lo + b0 * rlo * (rhi + r);
    y = y + lo;
    y = y + hi;
    return y;
  }
  // x < 2^-1022 or inf or NaN.
  if (((top - 0x10) >>> 0) >= 0x7fe0) {
    if ((high & 0x7fffffff) === 0 && low === 0) return $muslDivideByZero(true);
    if (high === 0x7ff00000 && low === 0) return x;
    if ((top & 0x8000) !== 0 || (top & 0x7ff0) === 0x7ff0) return $muslInvalid(x);
    // A subnormal x: normalize it.
    const scaled = x * 4503599627370496.0;
    high = ($muslHigh(scaled) - 0x03400000) >>> 0;
    low = $muslLow(scaled);
  }
  const tmpHigh = (high - 0x3fe60000) >>> 0;
  const i = (tmpHigh >>> 13) & 127;
  const k = (tmpHigh | 0) >> 20;
  const izHigh = (high - (tmpHigh & 0xfff00000)) >>> 0;
  const at = i * 4;
  const invc = $muslLogTable[at];
  const logc = $muslLogTable[at + 1];
  const z = $muslWords(izHigh, low);
  const r = (z - $muslLogTable[at + 2] - $muslLogTable[at + 3]) * invc;
  const kd = k;
  const w = kd * ln2hi + logc;
  const hi = w + r;
  const lo = w - hi + r + kd * ln2lo;
  const r2 = r * r;
  return lo + r2 * a0 + r * r2 * (a1 + r * a2 + r2 * (a3 + r * a4)) + hi;
}

function $muslLog2(x) {
  const invln2hi = 1.4426950407214463;
  const invln2lo = 1.6751713164886512e-10;
  const b0 = -7.213475204444817e-1;
  const b1 = 4.8089834696298744e-1;
  const b2 = -3.60673760222145e-1;
  const b3 = 2.885390081805197e-1;
  const b4 = -2.4044917405728863e-1;
  const b5 = 2.060992861022954e-1;
  const b6 = -1.8033596705327856e-1;
  const b7 = 1.603032746063156e-1;
  const b8 = -1.4483316576701266e-1;
  const b9 = 1.3046826811283835e-1;
  const a0 = -7.213475204444882e-1;
  const a1 = 4.808983469629985e-1;
  const a2 = -3.6067375954075914e-1;
  const a3 = 2.885390073180969e-1;
  const a4 = -2.404693555628422e-1;
  const a5 = 2.061202382173603e-1;
  let high = $muslHigh(x);
  let low = $muslLow(x);
  const top = high >>> 16;
  // x close to 1.0: ix - 0x3feea4af00000000 < 0x210aa00000000.
  if (((high - 0x3feea4af) >>> 0) < 0x210aa) {
    if (high === 0x3ff00000 && low === 0) return 0.0;
    const r = x - 1.0;
    const rhi = $muslHighPart(r);
    const rlo = r - rhi;
    const hi = rhi * invln2hi;
    let lo = rlo * invln2hi + r * invln2lo;
    const r2 = r * r;
    const r4 = r2 * r2;
    const p = r2 * (b0 + r * b1);
    const y = hi + p;
    lo = lo + (hi - y + p);
    lo = lo + r4 * (b2 + r * b3 + r2 * (b4 + r * b5) + r4 * (b6 + r * b7 + r2 * (b8 + r * b9)));
    return y + lo;
  }
  if (((top - 0x10) >>> 0) >= 0x7fe0) {
    if ((high & 0x7fffffff) === 0 && low === 0) return $muslDivideByZero(true);
    if (high === 0x7ff00000 && low === 0) return x;
    if ((top & 0x8000) !== 0 || (top & 0x7ff0) === 0x7ff0) return $muslInvalid(x);
    const scaled = x * 4503599627370496.0;
    high = ($muslHigh(scaled) - 0x03400000) >>> 0;
    low = $muslLow(scaled);
  }
  const tmpHigh = (high - 0x3fe60000) >>> 0;
  const i = (tmpHigh >>> 14) & 63;
  const k = (tmpHigh | 0) >> 20;
  const izHigh = (high - (tmpHigh & 0xfff00000)) >>> 0;
  const at = i * 4;
  const invc = $muslLog2Table[at];
  const logc = $muslLog2Table[at + 1];
  const z = $muslWords(izHigh, low);
  const kd = k;
  const r = (z - $muslLog2Table[at + 2] - $muslLog2Table[at + 3]) * invc;
  const rhi = $muslHighPart(r);
  const rlo = r - rhi;
  const t1 = rhi * invln2hi;
  const t2 = rlo * invln2hi + r * invln2lo;
  const t3 = kd + logc;
  const hi = t3 + t1;
  const lo = t3 - hi + t1 + t2;
  const r2 = r * r;
  const r4 = r2 * r2;
  const p = a0 + r * a1 + r2 * (a2 + r * a3) + r4 * (a4 + r * a5);
  return lo + r2 * p + hi;
}

// What `powLog` gives: log(x) as y + tail.
let $muslPowLogY = 0.0;
let $muslPowLogTail = 0.0;

// `powLog`, for ix as two words.
function $muslPowLog(ixHigh, ixLow) {
  const ln2hi = 6.931471805598903e-1;
  const ln2lo = 5.497923018708371e-14;
  const a0 = -0.5;
  const a1 = -6.666666666666679e-1;
  const a2 = 5.000000000000007e-1;
  const a3 = 7.999999995323976e-1;
  const a4 = -6.666666663487739e-1;
  const a5 = -1.142909628459501;
  const a6 = 1.0000415263675542;
  const tmpHigh = (ixHigh - 0x3fe69555) >>> 0;
  const i = (tmpHigh >>> 13) & 127;
  const k = (tmpHigh | 0) >> 20;
  const izHigh = (ixHigh - (tmpHigh & 0xfff00000)) >>> 0;
  const z = $muslWords(izHigh, ixLow);
  const kd = k;
  const at = i * 3;
  const invc = $muslPowTable[at];
  const logc = $muslPowTable[at + 1];
  const logctail = $muslPowTable[at + 2];
  // (iz + 0x80000000) with its low word cleared.
  const zhi = $muslWords((izHigh + (ixLow >= 0x80000000 ? 1 : 0)) >>> 0, 0);
  const zlo = z - zhi;
  const rhi = zhi * invc - 1.0;
  const rlo = zlo * invc;
  const r = rhi + rlo;
  const t1 = kd * ln2hi + logc;
  const t2 = t1 + r;
  const lo1 = kd * ln2lo + logctail;
  const lo2 = t1 - t2 + r;
  const ar = a0 * r;
  const ar2 = r * ar;
  const ar3 = r * ar2;
  const arhi = a0 * rhi;
  const arhi2 = rhi * arhi;
  const hi = t2 + arhi2;
  const lo3 = rlo * (ar + arhi);
  const lo4 = t2 - hi + arhi2;
  const p = ar3 * (a1 + r * a2 + ar2 * (a3 + r * a4 + ar2 * (a5 + r * a6)));
  const lo = lo1 + lo2 + lo3 + lo4 + p;
  const y = hi + lo;
  $muslPowLogY = y;
  $muslPowLogTail = hi - y + lo;
}

// `powSpecial`
function $muslPowSpecial(tmp, sbitsHigh, sbitsLow, kiLow) {
  if ((kiLow & 0x80000000) === 0) {
    const scale = $muslWords((sbitsHigh - 0x3f100000) >>> 0, sbitsLow);
    return 5.486124068793689e303 * (scale + scale * tmp);
  }
  const signedHigh = (sbitsHigh + 0x3fe00000) >>> 0;
  const scale = $muslWords(signedHigh, sbitsLow);
  let y = scale + scale * tmp;
  if ($mathAbs(y) < 1.0) {
    const one = y < 0.0 ? -1.0 : 1.0;
    const hi = one + y;
    const lo = one - hi + y + (scale - y + scale * tmp);
    y = hi + lo - one;
    if (y === 0.0) y = $muslWords((signedHigh & 0x80000000) >>> 0, 0);
  }
  return 2.2250738585072014e-308 * y;
}

// `powExp`: sign * exp(x + xtail); the result is negative where
// signBias is 0x40000.
function $muslPowExp(x, xtail, signBias) {
  const invln2n = 1.846649652337873e2;
  const negln2hin = -5.415212348111709e-3;
  const negln2lon = -1.2864023111638346e-14;
  const shift = 6.755399441055744e15;
  const c2 = 4.9999999999996786e-1;
  const c3 = 1.6666666666665886e-1;
  const c4 = 4.16666808410674e-2;
  const c5 = 8.333335853059549e-3;
  let abstop = $muslTop12(x) & 0x7ff;
  if (((abstop - 0x3c9) >>> 0) >= 0x3f) {
    if (((abstop - 0x3c9) >>> 0) >= 0x80000000) {
      const one = 1.0 + x;
      return signBias !== 0 ? -one : one;
    }
    if (abstop >= 0x409) {
      if ($muslHigh(x) >>> 31 !== 0) return $muslUnderflow(signBias !== 0);
      return $muslOverflow(signBias !== 0);
    }
    abstop = 0;
  }
  const z = invln2n * x;
  let kd = z + shift;
  const kiLow = $muslLow(kd);
  kd = kd - shift;
  let r = x + kd * negln2hin + kd * negln2lon;
  r = r + xtail;
  const at = (kiLow & 127) * 2;
  const tail = $muslExpTable[at];
  const sbitsHigh = ($muslExpHigh(at + 1) + ((kiLow + signBias) << 13)) >>> 0;
  const sbitsLow = $muslExpLow(at + 1);
  const r2 = r * r;
  const tmp = tail + r + r2 * (c2 + r * c3) + r2 * r2 * (c4 + r * c5);
  if (abstop === 0) return $muslPowSpecial(tmp, sbitsHigh, sbitsLow, kiLow);
  const scale = $muslWords(sbitsHigh, sbitsLow);
  return scale + scale * tmp;
}

// `integerKind`: for iy, the bits of a non-zero finite float64, 0 if it is
// not an integer, 1 if it is an odd one and 2 if an even one.
function $muslIntegerKind(iyHigh, iyLow) {
  const e = (iyHigh >>> 20) & 0x7ff;
  if (e < 0x3ff) return 0;
  if (e > 0x433) return 2;
  // bit = 1 << (0x433 - e), from bit 0 to bit 52.
  const at = 0x433 - e;
  if (at < 32) {
    const below = at === 0 ? 0 : 0xffffffff >>> (32 - at);
    if ((iyLow & below) !== 0) return 0;
    if (((iyLow >>> at) & 1) !== 0) return 1;
    return 2;
  }
  if (iyLow !== 0) return 0;
  const high = at - 32;
  const below = high === 0 ? 0 : 0xffffffff >>> (32 - high);
  if ((iyHigh & below) !== 0) return 0;
  if (((iyHigh >>> high) & 1) !== 0) return 1;
  return 2;
}

// `zeroInfNan`: (i << 1) - 1 >= 0xffdfffffffffffff, in uint64.
function $muslZeroInfNan(high, low) {
  const shiftedHigh = ((high << 1) | (low >>> 31)) >>> 0;
  const shiftedLow = (low << 1) >>> 0;
  const lessHigh = (shiftedHigh - (shiftedLow === 0 ? 1 : 0)) >>> 0;
  const lessLow = (shiftedLow - 1) >>> 0;
  return $muslAtLeast(lessHigh, lessLow, 0xffdfffff, 0xffffffff);
}

function $muslPow(x, y) {
  let signBias = 0;
  let ixHigh = $muslHigh(x);
  let ixLow = $muslLow(x);
  const iyHigh = $muslHigh(y);
  const iyLow = $muslLow(y);
  let topx = ixHigh >>> 20;
  const topy = iyHigh >>> 20;
  if (((topx - 1) >>> 0) >= 0x7fe || (((topy & 0x7ff) - 0x3be) >>> 0) >= 0x80) {
    // ix << 1 and iy << 1, as two words each.
    const x2High = ((ixHigh << 1) | (ixLow >>> 31)) >>> 0;
    const x2Low = (ixLow << 1) >>> 0;
    const y2High = ((iyHigh << 1) | (iyLow >>> 31)) >>> 0;
    const y2Low = (iyLow << 1) >>> 0;
    if ($muslZeroInfNan(iyHigh, iyLow)) {
      if (y2High === 0 && y2Low === 0) return 1.0;
      if (ixHigh === 0x3ff00000 && ixLow === 0) return 1.0;
      if (
        (x2High > 0xffe00000 || (x2High === 0xffe00000 && x2Low > 0)) ||
        (y2High > 0xffe00000 || (y2High === 0xffe00000 && y2Low > 0))
      ) {
        return x + y;
      }
      if (x2High === 0x7fe00000 && x2Low === 0) return 1.0;
      const belowOne = !$muslAtLeast(x2High, x2Low, 0x7fe00000, 0);
      if (belowOne === (iyHigh >>> 31 === 0)) return 0.0;
      return y * y;
    }
    if ($muslZeroInfNan(ixHigh, ixLow)) {
      let x2 = x * x;
      if (ixHigh >>> 31 !== 0 && $muslIntegerKind(iyHigh, iyLow) === 1) x2 = -x2;
      return iyHigh >>> 31 !== 0 ? 1.0 / x2 : x2;
    }
    // x and y are non-zero and finite.
    if (ixHigh >>> 31 !== 0) {
      const kind = $muslIntegerKind(iyHigh, iyLow);
      if (kind === 0) return $muslInvalid(x);
      if (kind === 1) signBias = 0x40000;
      ixHigh = ixHigh & 0x7fffffff;
      topx = topx & 0x7ff;
    }
    if ((((topy & 0x7ff) - 0x3be) >>> 0) >= 0x80) {
      if (ixHigh === 0x3ff00000 && ixLow === 0) return 1.0;
      const aboveOne = ixHigh > 0x3ff00000 || (ixHigh === 0x3ff00000 && ixLow > 0);
      if ((topy & 0x7ff) < 0x3be) return aboveOne ? 1.0 + y : 1.0 - y;
      return aboveOne === topy < 0x800 ? $muslOverflow(false) : $muslUnderflow(false);
    }
    // Normalize a subnormal x, so that its exponent becomes negative.
    if (topx === 0) {
      const scaled = x * 4503599627370496.0;
      ixHigh = (($muslHigh(scaled) & 0x7fffffff) - 0x03400000) >>> 0;
      ixLow = $muslLow(scaled);
    }
  }
  $muslPowLog(ixHigh, ixLow);
  const hi = $muslPowLogY;
  const lo = $muslPowLogTail;
  const yhi = $muslWords(iyHigh, (iyLow & 0xf8000000) >>> 0);
  const ylo = y - yhi;
  const lhi = $muslWords($muslHigh(hi), ($muslLow(hi) & 0xf8000000) >>> 0);
  const llo = hi - lhi + lo;
  const ehi = yhi * lhi;
  const elo = ylo * lhi + y * llo;
  return $muslPowExp(ehi, elo, signBias);
}

// ---------------------------------------------------------------------
// expf, exp2f, logf, log2f and powf: musl's expf.c, exp2f.c, logf.c,
// log2f.c and powf.c. Each works in float64 and rounds once at the end.

// `exp2fTail`: s * (c0 r^3 + c1 r^2 + c2 r + 1), where s = 2^(k/N) and
// its exponent carries signBias.
function $muslExp2fTail(r, kiLow, signBias, c0, c1, c2) {
  const at = (kiLow & 31) * 2;
  const tHigh = ($muslExp2fWords[at + $f64Hi] + ((kiLow + signBias) << 15)) >>> 0;
  const s = $muslWords(tHigh, $muslExp2fWords[at + $f64Lo]);
  const z = c0 * r + c1;
  const r2 = r * r;
  let y = c2 * r + 1.0;
  y = z * r2 + y;
  y = y * s;
  return $fround(y);
}

const $muslExpfHuge = $fround(88.72283);
const $muslExpfTiny = $fround(-103.97208);

function $muslExpf(x) {
  const invln2Scaled = 4.616624130844683e1;
  const shift = 6.755399441055744e15;
  const xd = x;
  const abstop = ($muslBitsf(x) >>> 20) & 0x7ff;
  if (abstop >= 0x42b) {
    if ($muslBitsf(x) === 0xff800000) return 0.0;
    if (abstop >= 0x7f8) return $fround(x + x);
    if (x > $muslExpfHuge) return $muslOverflowf(false);
    if (x < $muslExpfTiny) return $muslUnderflowf(false);
  }
  const z = invln2Scaled * xd;
  let kd = z + shift;
  const kiLow = $muslLow(kd);
  kd = kd - shift;
  return $muslExp2fTail(
    z - kd,
    kiLow,
    0,
    1.6938359250920212e-6,
    2.3459809789509004e-4,
    2.1660849396613134e-2
  );
}

function $muslExp2f(x) {
  const shiftScaled = 2.11106232532992e14;
  const xd = x;
  const abstop = ($muslBitsf(x) >>> 20) & 0x7ff;
  if (abstop >= 0x430) {
    if ($muslBitsf(x) === 0xff800000) return 0.0;
    if (abstop >= 0x7f8) return $fround(x + x);
    if (x > 0.0) return $muslOverflowf(false);
    if (x <= -150.0) return $muslUnderflowf(false);
  }
  let kd = xd + shiftScaled;
  const kiLow = $muslLow(kd);
  kd = kd - shiftScaled;
  return $muslExp2fTail(
    xd - kd,
    kiLow,
    0,
    5.550361559341535e-2,
    2.402284522445722e-1,
    6.931471806916203e-1
  );
}

function $muslLogf(x) {
  const ln2 = 6.931471805599453e-1;
  const a0 = -2.5089342214237154e-1;
  const a1 = 3.33456765744066e-1;
  const a2 = -4.999997485802103e-1;
  let ix = $muslBitsf(x);
  if (ix === 0x3f800000) return 0.0;
  if (((ix - 0x800000) >>> 0) >= 0x7f000000) {
    if (((ix << 1) >>> 0) === 0) return $muslDivideByZerof(true);
    if (ix === 0x7f800000) return x;
    if ((ix & 0x80000000) !== 0 || ((ix << 1) >>> 0) >= 0xff000000) return $muslInvalidf(x);
    ix = ($muslBitsf($fround(x * 8388608.0)) - 0x0b800000) >>> 0;
  }
  const tmp = (ix - 0x3f330000) >>> 0;
  const i = (tmp >>> 19) & 15;
  const k = (tmp | 0) >> 23;
  const iz = (ix - ((tmp & 0xff800000) >>> 0)) >>> 0;
  const invc = $muslLogfTable[i * 2];
  const logc = $muslLogfTable[i * 2 + 1];
  const z = $muslFromBitsf(iz);
  const r = z * invc - 1.0;
  const y0 = logc + k * ln2;
  const r2 = r * r;
  let y = a1 * r + a2;
  y = a0 * r2 + y;
  y = y * r2 + (y0 + r);
  return $fround(y);
}

function $muslLog2f(x) {
  const a0 = -3.6051725506874704e-1;
  const a1 = 4.811247078767291e-1;
  const a2 = -7.213476299867769e-1;
  const a3 = 1.4426950186867042;
  let ix = $muslBitsf(x);
  if (ix === 0x3f800000) return 0.0;
  if (((ix - 0x800000) >>> 0) >= 0x7f000000) {
    if (((ix << 1) >>> 0) === 0) return $muslDivideByZerof(true);
    if (ix === 0x7f800000) return x;
    if ((ix & 0x80000000) !== 0 || ((ix << 1) >>> 0) >= 0xff000000) return $muslInvalidf(x);
    ix = ($muslBitsf($fround(x * 8388608.0)) - 0x0b800000) >>> 0;
  }
  const tmp = (ix - 0x3f330000) >>> 0;
  const i = (tmp >>> 19) & 15;
  const iz = (ix - ((tmp & 0xff800000) >>> 0)) >>> 0;
  const k = (tmp | 0) >> 23;
  const invc = $muslLog2fTable[i * 2];
  const logc = $muslLog2fTable[i * 2 + 1];
  const z = $muslFromBitsf(iz);
  const r = z * invc - 1.0;
  const y0 = logc + k;
  const r2 = r * r;
  let y = a1 * r + a2;
  y = a0 * r2 + y;
  const p = a3 * r + y0;
  y = y * r2 + p;
  return $fround(y);
}

// `powfLog2`
function $muslPowfLog2(ix) {
  const a0 = 2.88457581109214e-1;
  const a1 = -3.6092606229713164e-1;
  const a2 = 4.80898481472577e-1;
  const a3 = -7.213474675006291e-1;
  const a4 = 1.4426950408774342;
  const tmp = (ix - 0x3f330000) >>> 0;
  const i = (tmp >>> 19) & 15;
  const top = (tmp & 0xff800000) >>> 0;
  const iz = (ix - top) >>> 0;
  const k = (top | 0) >> 23;
  const invc = $muslLog2fTable[i * 2];
  const logc = $muslLog2fTable[i * 2 + 1];
  const z = $muslFromBitsf(iz);
  const r = z * invc - 1.0;
  const y0 = logc + k;
  const r2 = r * r;
  const y = a0 * r + a1;
  const p = a2 * r + a3;
  const r4 = r2 * r2;
  let q = a4 * r + y0;
  q = p * r2 + q;
  return y * r4 + q;
}

// `integerKindf`
function $muslIntegerKindf(iy) {
  const e = (iy >>> 23) & 0xff;
  if (e < 0x7f) return 0;
  if (e > 0x96) return 2;
  const at = 0x96 - e;
  const below = at === 0 ? 0 : 0xffffffff >>> (32 - at);
  if ((iy & below) !== 0) return 0;
  if (((iy >>> at) & 1) !== 0) return 1;
  return 2;
}

// `zeroInfNanf`: (i << 1) - 1 >= 0xfeffffff, in uint32.
function $muslZeroInfNanf(i) {
  return ((((i << 1) >>> 0) - 1) >>> 0) >= 0xfeffffff;
}

function $muslPowf(x, y) {
  let signBias = 0;
  let ix = $muslBitsf(x);
  const iy = $muslBitsf(y);
  if (((ix - 0x800000) >>> 0) >= 0x7f000000 || $muslZeroInfNanf(iy)) {
    const x2Bits = (ix << 1) >>> 0;
    const y2Bits = (iy << 1) >>> 0;
    if ($muslZeroInfNanf(iy)) {
      if (y2Bits === 0) return 1.0;
      if (ix === 0x3f800000) return 1.0;
      if (x2Bits > 0xff000000 || y2Bits > 0xff000000) return $fround(x + y);
      if (x2Bits === 0x7f000000) return 1.0;
      const belowOne = x2Bits < 0x7f000000;
      if (belowOne === ((iy & 0x80000000) === 0)) return 0.0;
      return $fround(y * y);
    }
    if ($muslZeroInfNanf(ix)) {
      let x2 = $fround(x * x);
      if ((ix & 0x80000000) !== 0 && $muslIntegerKindf(iy) === 1) x2 = -x2;
      return (iy & 0x80000000) !== 0 ? $fround(1.0 / x2) : x2;
    }
    if ((ix & 0x80000000) !== 0) {
      const kind = $muslIntegerKindf(iy);
      if (kind === 0) return $muslInvalidf(x);
      if (kind === 1) signBias = 0x10000;
      ix = ix & 0x7fffffff;
    }
    if (ix < 0x800000) {
      ix = (($muslBitsf($fround(x * 8388608.0)) & 0x7fffffff) - 0x0b800000) >>> 0;
    }
  }
  const logx = $muslPowfLog2(ix);
  const ylogx = y * logx;
  // |y * log(x)| >= 126: the bits of ylogx, shifted right by 47.
  if ((($muslHigh(ylogx) >>> 15) & 0xffff) >= 0x80bf) {
    if (ylogx > 1.2799999995700433e2) return $muslOverflowf(signBias !== 0);
    if (ylogx <= -150.0) return $muslUnderflowf(signBias !== 0);
  }
  const shiftScaled = 2.11106232532992e14;
  let kd = ylogx + shiftScaled;
  const kiLow = $muslLow(kd);
  kd = kd - shiftScaled;
  return $muslExp2fTail(
    ylogx - kd,
    kiLow,
    signBias,
    5.550361559341535e-2,
    2.402284522445722e-1,
    6.931471806916203e-1
  );
}

// ---------------------------------------------------------------------
// runtime/math.lsc's tables, as hex text: each uint64 entry is 16 hex digits,
// high digit first, and `twoOverPi`'s int32 entries 8. tests/node_math.rs
// holds them to runtime/math.lsc.

// 2/pi in 24-bit pieces (musl's ipio2): `twoOverPi`.
const $muslTwoOverPiText =
  "00a2f983006e4e44001529fc002757d100f534dd00c0db620095993c00439041" +
  "00fe516300abdebb00c561b700246e3a00424dd200e00649002eea0900d1921c" +
  "00fe1deb001cb12900a73ee8008235f5002ebb440084e99c007026b4005f7e41" +
  "003991d6003983530039f49c00845f8b00bdf928003b1ff80097ffde0005980f" +
  "00ef2f11008b5a0a006d1f6d00367ecf0027cb0900b74f46003f669e005fea2d" +
  "007527ba00c7ebe500f17b3d000739f7008a529200ea6bfb005fb11f008d5d08" +
  "005603300046fc7b006babf000cfbc20009af436001da9e30091615e00e61b08" +
  "00659985005f14a00068408d00ffd880004d732700310606001556ca0073a8c9" +
  "0060e27b00c08c6b";
// pi/2 in 24-bit pieces, as float64 bits (musl's PIo2): `piOverTwo`.
const $muslPiOverTwoText =
  "3ff921fb400000003e74442d000000003cf84698800000003b78cc5160000000" +
  "39f01b8380000000387a25204000000036e38222800000003569f31d00000000";
// exp, exp2 and pow: `expTable` (__exp_data.tab).
const $muslExpTableText =
  "00000000000000003ff00000000000003c9b3b4f1a88bf6e3feff63da9fb3335" +
  "bc7160139cd8dc5d3fefec9a3e778061bc905e7a108766d13fefe315e86e7f85" +
  "3c8cd2523567f6133fefd9b0d3158574bc8bce8023f98efa3fefd06b29ddf6de" +
  "3c60f74e61e6c8613fefc74518759bc83c90a3e45b33d3993fefbe3ecac6f383" +
  "3c979aa65d837b6d3fefb5586cf9890f3c8eb51a92fdeffc3fefac922b7247f7" +
  "3c3ebe3d702f9cd13fefa3ec32d3d1a2bc6a033489906e0b3fef9b66affed31b" +
  "bc9556522a2fbd0e3fef9301d0125b51bc5080ef8c4eea553fef8abdc06c31cc" +
  "bc91c923b9d5f4163fef829aaea92de03c80d3e3e95c55af3fef7a98c8a58e51" +
  "bc801b15eaa593483fef72b83c7d517bbc8f1ff055de323d3fef6af9388c8dea" +
  "3c8b898c3f1353bf3fef635beb6fcb75bc96d99c7611eb263fef5be084045cd4" +
  "3c9aecf73e3a2f603fef54873168b9aabc8fe782cb86389d3fef4d5022fcd91d" +
  "3c8a6f4144a6c38d3fef463b88628cd63c807a05b0e4047d3fef3f49917ddc96" +
  "3c968efde3a8a8943fef387a6e7562383c875e18f274487d3fef31ce4fb2a63f" +
  "3c80472b981fe7f23fef2b4565e27cddbc96b87b3f71085e3fef24dfe1f56381" +
  "3c82f7e16d09ab313fef1e9df51fdee1bc3d219b1a6fbffa3fef187fd0dad990" +
  "3c8b3782720c0ab43fef1285a6e4030b3c6e149289cecb8f3fef0cafa93e2f56" +
  "3c834d754db0abb63fef06fe0a31b7153c864201e2ac744c3fef0170fc4cd831" +
  "3c8fdd395dd3f84a3feefc08b26416ffbc86a3803b8e5b043feef6c55f929ff1" +
  "bc924aedcc4b50683feef1a7373aa9cbbc9907f81b512d8e3feeecae6d05d866" +
  "bc71d1e83e9436d23feee7db34e59ff7bc991919b3ce1b153feee32dc313a8e5" +
  "3c859f48a72a4c6d3feedea64c123422bc9312607a28698a3feeda4504ac801c" +
  "bc58a78f4817895b3feed60a21f72e2abc7c2c9b67499a1b3feed1f5d950a897" +
  "3c4363ed60c2ac113feece086061892d3c9666093b0664ef3feeca41ed1d0057" +
  "3c6ecce1daa103793feec6a2b5c13cd03c93ff8e3f0f12303feec32af0d7d3de" +
  "3c7690cebb7aafb03feebfdad5362a273c931dbdeb54e0773feebcb299fddd0d" +
  "bc8f94340071a38e3feeb9b2769d2ca7bc87deccdc93a3493feeb6daa2cf6642" +
  "bc78dec6bd0f385f3feeb42b569d4f82bc861246ec7b5cf63feeb1a4ca5d920f" +
  "3c93350518fdd78e3feeaf4736b527da3c7b98b72f8a9b053feead12d497c7fd" +
  "3c9063e1e21c54093feeab07dd4854293c34c7855019c6ea3feea9268a5946b7" +
  "3c9432e62b64c0353feea76f15ad2148bc8ce44a6199769f3feea5e1b976dc09" +
  "bc8c33c53bef4da83feea47eb03a5585bc845378892be9ae3feea34634ccc320" +
  "bc93cedd785658583feea238825522253c5710aa807e19643feea155d44ca973" +
  "bc93b3efbf5e22283feea09e667f3bcdbc6a12ad8734b9823feea012750bdabf" +
  "bc6367efb86da9ee3fee9fb23c651a2fbc80dc3d54e088513fee9f7df9519484" +
  "bc781f647e5a3ecf3fee9f75e8ec5f74bc86ee4ac08b7db03fee9f9a48a58174" +
  "bc8619321e55e68a3fee9feb564267c93c909ccb5e09d4d33feea0694fde5d3f" +
  "bc7b32dcb94da51d3feea11473eb01873c94ecfd5467c06b3feea1ed0130c132" +
  "3c65ebe1abd66c553feea2f336cf4e62bc88a1c52fb3cf423feea427543e1a12" +
  "bc9369b6f13b37343feea589994cce13bc805e843a19ff1e3feea71a4623c7ad" +
  "bc94d450d872576e3feea8d99b4492ed3c90ad675b0e8a003feeaac7d98a6699" +
  "3c8db72fc1f0eab43feeace5422aa0dbbc65b6609cc5e7ff3feeaf3216b5448c" +
  "3c7bf68359f35f443feeb1ae99157736bc93091fa71e3d833feeb45b0b91ffc6" +
  "bc5da9b88b6c1e293feeb737b0cdc5e5bc6c23f97c90b9593feeba44cbc8520f" +
  "bc92434322f4f9aa3feebd829fde4e50bc85ca6cd7668e4b3feec0f170ca07ba" +
  "3c71affc2b91ce273feec49182a3f0903c6dd235e10a73bb3feec86319e32323" +
  "bc87c504226222633feecc667b5de5653c8b1c86e3e231d53feed09bec4a2d33" +
  "bc91bbd1d3bcbb153feed503b23e255d3c90cc319cee31d23feed99e1330b358" +
  "3c8469846e735ab33feede6b5579fdbfbc82dfcd978e9db43feee36bbfd3f37a" +
  "3c8c1a7792cb33873feee89f995ad3adbc907b8f4ad1d9fa3feeee07298db666" +
  "bc55c3d956dcaeba3feef3a2b84f15fbbc90a40e3da6f6403feef9728de5593a" +
  "bc68d6f438ad93343feeff76f2fb5e47bc91eee26b588a353fef05b030a1064a" +
  "3c74ffd70a5fddcd3fef0c1e904bc1d2bc91bdfbfa9298ac3fef12c25bd71e09" +
  "3c736eae30af0cb33fef199bdd85529c3c8ee3325c9ffd943fef20ab5fffd07a" +
  "3c84e08fd10959ac3fef27f12e57d14b3c63cdaf384e1a673fef2f6d9406e7b5" +
  "3c676b2c6c9219683fef3720dcef9069bc808a1883ccb5d23fef3f0b555dc3fa" +
  "bc8fad5d3ffffa6f3fef472d4a07897cbc900dae3875a9493fef4f87080d89f2" +
  "3c74a385a63d07a73fef5818dcfba487bc82919e2040220f3fef60e316c98398" +
  "3c8e5a50d5c192ac3fef69e603db32853c843a59ac016b4b3fef7321f301b460" +
  "bc82d52107b43e1f3fef7c97337b9b5fbc892ab93b470dc93fef864614f5a129" +
  "3c74b604603a88d33fef902ee78b3ff63c83c5ec519d72713fef9a51fbc74c83" +
  "bc8ff7128fd391f03fefa4afa2a490dabc8dae98e223747d3fefaf482d8e67f1" +
  "3c8ec3bc41aa20083fefba1bee615a273c842b94c3a9eb323fefc52b376bba97" +
  "3c8a64a931d185ee3fefd0765b6e4540bc8e37bae43be3ed3fefdbfdad9cbe14" +
  "3c77893b4d91cd9d3fefe7c1819e90d83c5305c14160cc893feff3c22b8f71f1";
// log: `logTable` (__log_data.tab and tab2, interleaved).
const $muslLogTableText =
  "3ff734f0c3e0de9fbfd7cc7f79e690003fe61000014fb66b3c7e026c91425b3c" +
  "3ff713786a2ce91fbfd76feec20d00003fe63000034db4953c8dbfea48005d41" +
  "3ff6f26008fab5a0bfd713e31351e0003fe650000d94d4783c8e7fa786d6a5b7" +
  "3ff6d1a61f138c7dbfd6b85b382878003fe67000074e6fad3c61fcea6b54254c" +
  "3ff6b1490bc5b4d1bfd65d55908078003fe68ffffedf0faebc7c7e274c590efd" +
  "3ff69147332f0cbabfd602d0761800003fe6b0000763c5bcbc8ac16848dcda01" +
  "3ff6719f18224223bfd5a8ca869090003fe6d0001e5cc1f63c833f1c9d499311" +
  "3ff6524f99a51ed9bfd54f43560350003fe6efffeb05f63ebc7e80041ae22d53" +
  "3ff63356aa8f24c4bfd4f637c36b40003fe710000e8697803c7bff6671097952" +
  "3ff614b36b9ddc14bfd49da7fda850003fe72ffffc67e9123c8c00e226bd8724" +
  "3ff5f66452c65c4cbfd445923989a8003fe74fffdf81116abc6e02916ef101d2" +
  "3ff5d867b5912c4fbfd3edf439b0b8003fe770000f679c90bc67fc71cd549c74" +
  "3ff5babccb5b90debfd396ce448f70003fe78ffffa7ec8353c81bec19ef50483" +
  "3ff59d61f2d91a78bfd3401e17bda0003fe7affffe20c2e6bc707e1729cc6465" +
  "3ff5805612465687bfd2e9e2ef4680003fe7cfffed3fc900bc808072087b8b1c" +
  "3ff56397cee76bd3bfd2941b3830e0003fe7efffe9261a763c8dc0286d9df9ae" +
  "3ff54725e2a77f93bfd23ec58cda88003fe81000049ca3e83c897fd251e54c33" +
  "3ff52aff42064583bfd1e9e1292790003fe8300017932c8fbc8afee9b630f381" +
  "3ff50f22dbb2bddfbfd1956d2b48f8003fe850000633739c3c89bfbf6b6535bc" +
  "3ff4f38f4734ded7bfd141679ab9f8003fe87000204289c6bc8bbf65f3117b75" +
  "3ff4d843cfde2840bfd0edd094ef98003fe88fffebf57904bc89006ea23dcb57" +
  "3ff4bd3ec078a3c8bfd09aa518db10003fe8b00022bc04dfbc7d00df38e04b0a" +
  "3ff4a27fc3e0258abfd047e65263b8003fe8cfffe50c1b8abc88007146ff9f05" +
  "3ff4880524d48434bfcfeb224586f0003fe8effffc918e433c83817bd07a7038" +
  "3ff46dce1b192d0bbfcf474a7517b0003fe910001efa5fc73c893e9176dfb403" +
  "3ff453d9d3391854bfcea4443d1030003fe9300013467bb93c7f804e4b980276" +
  "3ff43a2744b4845abfce020d44e9b0003fe94fffe6ee076fbc8f7ef0d9ff622e" +
  "3ff420b54115f8fbbfcd60a22977f0003fe96fffde3c12d1bc7082aa962638ba" +
  "3ff40782da3ef4b1bfccc001049590003fe98ffff4458a0dbc87801b9164a8ef" +
  "3ff3ee8f5d57fe8fbfcc2029568910003fe9afffdd982e3ebc8740e08a5a9337" +
  "3ff3d5d9a00b4ce9bfcb81178d8110003fe9cfffed49fb663c3fce08c19be000" +
  "3ff3bd60c010c12bbfcae2c9ccd3d0003fe9f00020f19c51bc8a3faa27885b0a" +
  "3ff3a5242b75dab8bfca45402e1290003fea10001145b0063c74ff489958da56" +
  "3ff38d22cd9fd002bfc9a877681df0003fea300007bbf6fa3c8cbeab8a2b6d18" +
  "3ff3755bc5847a1cbfc90c6d694830003fea500010971d793c88fecadd787930" +
  "3ff35dce49ad36e2bfc87120a645c0003fea70001df52e48bc8f41763dd8abdb" +
  "3ff34679984dd440bfc7d68fb41430003fea90001c593352bc8ebf0284c27612" +
  "3ff32f5cceffcb24bfc73cb83c6270003feab0002a4f3e4bbc69fd043cff3f5f" +
  "3ff3187775a10d49bfc6a39a9b3760003feacfffd7ae1ed1bc823ee7129070b4" +
  "3ff301c8373e3990bfc60b3154b7a0003feaefffee5104783c6a063ee00edea3" +
  "3ff2eb4ebb95f841bfc5737d762430003feb0fffdb650d5b3c5a06c8381f0ab9" +
  "3ff2d50a0219a9d1bfc4dc7b8fc230003feb2ffffeaaca57bc79011e74233c1d" +
  "3ff2bef9a8b7fd2abfc4462c51d200003feb4fffd995badcbc79ff1068862a9f" +
  "3ff2a91c7a0c1babbfc3b08abc8300003feb7000249e659c3c8aff45d0864f3e" +
  "3ff293726014b530bfc31b996b4900003feb8ffff98716403c7cfe7796c2c3f9" +
  "3ff27dfa5757a1f5bfc2875490a440003febafffd204cb4fbc63ff27eef22bc4" +
  "3ff268b39b1d3bbfbfc1f3b9f879a0003febcfffd2415c45bc6cffb7ee3bea21" +
  "3ff2539d838ff5bdbfc160c8252ca0003febeffff86309dfbc814103972e0b5c" +
  "3ff23eb7aac9083bbfc0ce7f57f720003fec0fffe1b576533c8bc16494b76a19" +
  "3ff22a012ba940b6bfc03cdc49fea0003fec2ffff1fa57e3bc64feef8d30c6ed" +
  "3ff2157996cc4132bfbf57bdbc4b80003fec4fffdcbfe424bc843f68bcec4775" +
  "3ff201201dd2fc9bbfbe3708964040003fec6fffed54b9f73c847ea3f053e0ec" +
  "3ff1ecf4494d480bbfbd17983ef940003fec8fffeb998fd53c7383068df992f1" +
  "3ff1d8f5528f6569bfbbf9674ed8a0003fecb0002125219abc68fd8e64180e04" +
  "3ff1c52311577e7cbfbadc79202f60003feccfffdd94469c3c8e7ebe1cc7ea72" +
  "3ff1b17c74cb26e9bfb9c0c3e72880003fecefffeafdc4763c8ebe39ad9f88fe" +
  "3ff19e010c2c1ab6bfb8a646b372c0003fed1000169af82b3c757d91a8b95a71" +
  "3ff18ab07bb670bdbfb78d01b3ac00003fed30000d0ff71d3c89c1906970c7da" +
  "3ff1778a25efbcb6bfb674f1453800003fed4fffea790fc4bc580e37c558fe0c" +
  "3ff1648d354c31dabfb55e0e6d8780003fed70002edc87e5bc7f80d64dc10f44" +
  "3ff151b990275fddbfb4485cdea1e0003fed900021dc82aabc747c8f94fd5c5c" +
  "3ff13f0ea432d24cbfb333d94d6aa0003fedafffd86b02833c8c7f1dc521617e" +
  "3ff12c8b7210f9dabfb22079f8c560003fedd000296c47393c88019eb2ffb153" +
  "3ff11a3028ecb531bfb10e46986220003fedefffe54490f53c6e00d2c652cc89" +
  "3ff107fbda8434afbfaffa6c6ad200003fee0fffcdabf694bc7f8340202d69d2" +
  "3ff0f5ee0f4e6bb3bfadda8d4a7740003fee2fffdb52c8dd3c7b00c1ca1b0864" +
  "3ff0e4065d2a9fcebfabbcece48500003fee4ffff24216ef3c72ffa8b094ab51" +
  "3ff0d244632ca521bfa9a1894012c0003fee6fffe88a5e11bc57f673b1efbe59" +
  "3ff0c0a77ce2981abfa788583302c0003fee9000119eff0dbc84808d5e0bc801" +
  "3ff0af2f83c636d1bfa5715e67d680003feeafffdfa517443c780006d54320b5" +
  "3ff09ddb98a01339bfa35c8a496580003feed0001a127fa1bc5002f860565c92" +
  "3ff08cabaf52e7dfbfa149e3641540003feef00007babcc4bc8540445d35e611" +
  "3ff07b9f2f4e28fbbf9e72c082eb80003fef0ffff57a8d02bc4ffb3139ef9105" +
  "3ff06ab58c358f19bf9a55f1525280003fef30001ee58ac73c8a81acf2731155" +
  "3ff059eea5ecf92cbf963d62cf8180003fef4ffff58234943c8a3f41d4d7c743" +
  "3ff04949cdd12c90bf9228fb8caa00003fef6ffffca94c6bbc6202f41c987875" +
  "3ff038c6c6f0ada9bf8c317b20f900003fef8fffe1f9c4413c777dd1f477e74b" +
  "3ff02865137932a9bf8419355daa00003fefafffd2e0e37ebc6f01199a7ca331" +
  "3ff0182427ea7348bf781203c2ec00003fefd0001c77e49e3c7181ee4bceacb1" +
  "3ff008040614b195bf600409792400003fefeffff7e0c331bc6e05370170875a" +
  "3fefe01ff726fa1a3f6feff3849000003ff00ffff465606ebc8a7ead491c0ada" +
  "3fefa11cc261ea743f87dc41353d00003ff02ffff3867a58bc977f69c3fcb2e0" +
  "3fef6310b081992e3f93cea3c4c280003ff04ffffdfc0d173c97bffe34cb945b" +
  "3fef25f63ceeadcd3f9b9fc1148900003ff0700003cd4d823c820083c0e456cb" +
  "3feee9c8039113e73fa1b0d8ce1100003ff08ffff9f2cbe8bc6dffdfbe37751a" +
  "3feeae8078cbb1ab3fa58a5bd001c0003ff0b000010cda65bc913f7faee626eb" +
  "3fee741aa29d0c9b3fa95c8340d880003ff0d00001a4d3383c807dfa79489ff7" +
  "3fee3a91830a99b53fad276aef5780003ff0effffadafdfdbc77040570d66bc0" +
  "3fee01e009609a563fb07598e598c0003ff110000bbafd963c8e80d4846d0b62" +
  "3fedca01e577bb983fb253f5e30d20003ff12ffffae5f45d3c9dbffa64fd36ef" +
  "3fed92f20b7c91033fb42edd8b3800003ff150000dd59ad93c9a0077701250ae" +
  "3fed5cac66fb5cce3fb606598757c0003ff170000f21559a3c8dfdf9e2e3deee" +
  "3fed272caa5ede9d3fb7da76356a00003ff18ffffc2754263c910030dc3b7273" +
  "3fecf26e3e6b2ccd3fb9ab434e1c60003ff1b000123d3c593c997f7980030188" +
  "3fecbe6da2a779023fbb78c7bb0d60003ff1cffff8299eb7bc65f932ab9f8c67" +
  "3fec8b266d37086d3fbd431332e720003ff1effff48ad4003c937fbf9da75beb" +
  "3fec5894bd5d58043fbf0a3171de60003ff210000c8b86a43c9f806b91fd5b22" +
  "3fec26b533bb9f8c3fc067152b9140003ff23000038543033c93ffc2eb9fbf33" +
  "3febf583eeece73f3fc147858292b0003ff24fffffbcf6843c7601e77e2e2e72" +
  "3febc4fd75db96c13fc2266ecdca30003ff26ffff52921d93c7ffcbb767f0c61" +
  "3feb951e0c864a283fc303d7a6c550003ff2900014933a3cbc7202ca3c02412b" +
  "3feb65e2c5ef3e2c3fc3dfc33c3310003ff2b00014556313bc92808233f21f02" +
  "3feb374867c9888b3fc4ba366b7a80003ff2cfffebfe523bbc88ff7e384fdcf2" +
  "3feb094b211d304a3fc5933928d1f0003ff2f0000bb8ad96bc85ff51503041c5" +
  "3feadbe885f2ef7e3fc66acd2418f0003ff30ffffb7ae2afbc810071885e289d" +
  "3feaaf1d31603da23fc740f8ec6690003ff32ffffeac5f7fbc91ff5d3fb7b715" +
  "3fea82e63fd358a73fc815c0f51af0003ff350000ca667563c957f82228b82bd" +
  "3fea5740ef09738b3fc8e92954f680003ff3700011fbf7213c8000bac40dd5cc" +
  "3fea2c2a90ab4b273fc9bb3602f840003ff38ffff9592fb9bc943f9d2db2a751" +
  "3fea01a01393f2d13fca8bed1c2c00003ff3b00004ddd2423c857f6b707638e1" +
  "3fe9d79f24db3c1b3fcb5b515c01d0003ff3cffff5b2c9573c7a023a10bf1231" +
  "3fe9ae2505c7b1903fcc2967ccbcc0003ff3efffeab0b4183c987f6d66b152b0" +
  "3fe9852ef297ce2f3fccf635d54860003ff410001532aff43c67f8375f198524" +
  "3fe95cbaeea44b753fcdc1bd3446c0003ff4300017478b293c8301e672dc5143" +
  "3fe934c69de748383fce8c01b8cfe0003ff44fffe795b4633c89ff69b8b2895a" +
  "3fe90d4f2f6752e63fcf5509c01790003ff46fffe80475e0bc95c0b19bc2f254" +
  "3fe8e6528effd79d3fd00e6c121fb8003ff48fffef6fc1e73c9b4009f23a2a72" +
  "3fe8bfce9fcc007c3fd071b80e93d0003ff4afffe5bea704bc94ffb7bf0d7d45" +
  "3fe899c0dabec30e3fd0d46b9e8670003ff4d000171027debc99c06471dc6a3d" +
  "3fe87427aa2317fb3fd13687334bd0003ff4f0000ff03ee23c977f890b85531c" +
  "3fe84f00acb39a083fd1980d672348003ff5100012dc4bd13c6004657166a436" +
  "3fe82a49e8653e553fd1f8ffe0cc80003ff530001605277abc96bfcece233209" +
  "3fe8060195f402603fd2595fd76368003ff54fffecdb704cbc8902720505a1d7" +
  "3fe7e22563e0a3293fd2b9300914a8003ff56fffef5f54a93c9bbfe60ec96412" +
  "3fe7beb377dcb5ad3fd31872104360003ff5900017e610123c887ec581afef90" +
  "3fe79baa679725c23fd377266dec18003ff5b00003c93e92bc9f41080abf0cc0" +
  "3fe77907f21706573fd3d54ffbaf30003ff5d0001d4919bcbc98812afb254729" +
  "3fe756cadbd6130c3fd432eee32fe0003ff5efffe7b87a89bc947eb780ed6904";
// log2: `log2Table` (__log2_data.tab and tab2, interleaved).
const $muslLog2TableText =
  "3ff724286bb1acf8bfe1095feecdb0003fe6200012b90a8e3c8904ab0644b605" +
  "3ff6e1f766d2cca1bfe08494bd76d0003fe66000045734a63c61ff9bea62f7a9" +
  "3ff6a13d0e30d48abfe00143aee8f8003fe69fffc325f2c53c827ecfcb3c90ba" +
  "3ff661ec32d06c85bfdefec5360b40003fe6e00038b95a043c88ff8856739326" +
  "3ff623fa951198f8bfddfdd91ab7e0003fe71fffe09994e33c8afd40275f82b1" +
  "3ff5e75ba4cf026cbfdcffae0cc790003fe7600015590e10bc72fd75b4238341" +
  "3ff5ac055a214fb8bfdc043811fda0003fe7a00012655bd53c7808e67c242b76" +
  "3ff571ed0f166e1ebfdb0b67323ae0003fe7e0003259e9a6bc6208e426f622b7" +
  "3ff53909590bf835bfda152f5a2db0003fe81fffedb4b2d2bc8402461ea5c92f" +
  "3ff5014fed61adddbfd9217f5af860003fe860002dfafcc33c6df7f4a2f29a1f" +
  "3ff4cab88e487bd0bfd8304db07190003fe89ffff78c6b50bc8e0453094995fd" +
  "3ff49539b4334feebfd74189f9a9e0003fe8e00039671566bc8a04f3bec77b45" +
  "3ff460cbdfafd569bfd6552bb51990003fe91fffe2bf1745bc77fa34400e203c" +
  "3ff42d664ee4b953bfd56b23a29b10003fe95fffcc5c9fd1bc76ff8005a0695d" +
  "3ff3fb01111dd8a6bfd483650f5fa0003fe9a0003bba47673c70f8c4c4ec7e03" +
  "3ff3c995b70c5836bfd39de937f6a0003fe9dfffe7b92da53c8e7fd9478c4602" +
  "3ff3991c4ab6fd4abfd2baa1538d60003fea1fffd72efdafbc6a0c554dcdae7e" +
  "3ff3698e0ce099b5bfd1d98340ca40003fea5fffde04ff953c867da98ce9b26b" +
  "3ff33ae48213e7b2bfd0fa853a40e0003fea9fffca5e8d2bbc8284c9b54c13de" +
  "3ff30d191985bdb1bfd01d9c32e730003feadfffddad03ea3c5812c8ea602e3c" +
  "3ff2e025cab271d7bfce857da2fa60003feb1ffff10d3d4dbc8efaddad27789c" +
  "3ff2b404cf13cd82bfccd3c8633d80003feb5fffce21165a3c53cb1719c61237" +
  "3ff288b02c7ccb50bfcb26034c14a0003feb9fffd950e6743c73f7d94194ce00" +
  "3ff25e2263944de5bfc97c1c2f4fe0003febe000139ca8af3c750ac4215d9bc0" +
  "3ff234563d8615b1bfc7d6023f8000003fec20005b46df993c6beea653e9c1c9" +
  "3ff20b46e33eaf38bfc633a71a05e0003fec600040b9f7aebc7c079f274a70d6" +
  "3ff1e2eefdcda3ddbfc494f5e95700003feca0006255fd8abc7a0b4076e84c1f" +
  "3ff1bb4a580b3930bfc2f9e424e0a0003fecdfffd94c095d3c88f933f99ab5d7" +
  "3ff19453847f2200bfc162595afdc0003fed1ffff975d6cfbc582c08665fe1be" +
  "3ff16e06c0d5d73cbfbf9c9a75bd80003fed5fffa2561c93bc7b04289bd295f3" +
  "3ff1485f47b7e4c2bfbc7b575bf9c0003fed9fff9d228b0c3c870251340fa236" +
  "3ff12358ad0085d1bfb960c60ff480003fede00065bc7e16bc75011e16a4d80c" +
  "3ff0fef00f532227bfb64ce247b600003fee200002f647913c89802f09ef62e0" +
  "3ff0db2077d03a8fbfb33f78b20140003fee600057d7a6d8bc7e0b75580cf7fa" +
  "3ff0b7e6d65980d9bfb0387d1a42c0003feea00027edc00cbc8c848309459811" +
  "3ff0953efe7b408dbfaa6f9208b500003feee0006cf5cb7cbc8f8027951576f4" +
  "3ff07325cac53b83bfa47a954f7700003fef2000782b7dccbc8f81d97274538f" +
  "3ff05197e40d1b5cbf9d23a8c50c00003fef6000260c450abc4071002727ffdc" +
  "3ff03091c1208ea2bf916a26297800003fef9fffe88cd533bc581bdce1fda8b0" +
  "3ff0101025b37e21bf7720f8d8e800003fefdfffd50f86893c87f91acb918e6e" +
  "3fefc07ef9caa76b3f86fe53b15000003ff02000042923673c9b7ff365324681" +
  "3fef4465d3f6f1843fa11ccce10f80003ff05fffe3e3d6683c86fa08ddae957b" +
  "3feecc079f84107f3fac4dfc8c8b80003ff0a0000a85a757bc57e2de80d3fb91" +
  "3fee573a99975ae83fb3aa321e5740003ff0e0001a5f3fccbc91823305c5f014" +
  "3fede5d6f0bd3de63fb918a0d08b80003ff11ffff8afbaf5bc8bfabb6680bac2" +
  "3fed77b681ff38b33fbe72e9da0440003ff15fffe54d91adbc9d7f121737e7ef" +
  "3fed0cb5724de9433fc1dcd2507f60003ff1a00011ac36e13c9c000a0516f5ff" +
  "3feca4b2dc0e75633fc476ab03dea0003ff1e00019c84248bc9082fbe4da5da0" +
  "3fec3f8ee8d6cb513fc7074377e220003ff220000ffe5e6ebc88fdd04c9cfb43" +
  "3febdd2b4f020c4c3fc98ede8ba940003ff26000269fd8913c8cfe2a7994d182" +
  "3feb7d6c006015ca3fcc0db86ad2e0003ff2a00029a6e6dabc700273715e8bc5" +
  "3feb20366e2e338f3fce840aafcee0003ff2dfffe0293e393c9b7c39dab2a6f9" +
  "3feac570262950393fd0790ab46780003ff31ffff7dcf0823c7df1336edc5254" +
  "3fea6d01bc2731dd3fd1ac056801c0003ff35ffff05a8b60bc9e03564ccd31eb" +
  "3fea16d3bc3ff18b3fd2db11d4fee0003ff3a0002e0eaecc3c75f0e74bd3a477" +
  "3fe9c2d14967fead3fd406464ec580003ff3e000043bb2363c9c7dcb149d8833" +
  "3fe970e4f47c99023fd52dbe093af0003ff4200002d187ff3c7e08afcf2d3d28" +
  "3fe920fb3982bcf23fd651902050d0003ff460000d387cb13c820837856599a6" +
  "3fe8d30187f759f13fd771d2cdeaf0003ff4a00004569f89bc89fa5c904fbcd2" +
  "3fe886e5ebb9f66d3fd88e9c857d90003ff4e000043543f3bc781125ed175329" +
  "3fe83c97b658b9943fd9a80155e160003ff51fffcc027f0f3c9883d8847754dc" +
  "3fe7f405ffc610223fdabe186ed3d0003ff55ffffd87b36fbc8709e731d02807" +
  "3fe7ad22181415ca3fdbd0f2aea0e0003ff59ffff21df7ba3c87f79f68727b02" +
  "3fe767dcf99eff8c3fdce0a43dbf40003ff5dfffebfc3481bc9180902e30e93e";
// pow: `powTable` (__pow_log_data.tab, without its padding).
const $muslPowTableText =
  "3ff6a00000000000bfd62c82f2b9c8003cfab424283756803ff6800000000000" +
  "bfd5d1bdbf580800bd1ca508d8e0f7203ff6600000000000bfd5767717455800" +
  "bd2362a4d5b6506d3ff6400000000000bfd51aad872df800bce684e49eb067d5" +
  "3ff6200000000000bfd4be5f95777800bd041b6993293ee03ff6000000000000" +
  "bfd4618bc21c60003d13d82f484c84cc3ff5e00000000000bfd404308686a800" +
  "3cdc42f3ed820b3a3ff5c00000000000bfd3a64c556948003d20b1c686519460" +
  "3ff5a00000000000bfd347dd9a9880003d25594dd4c580923ff5800000000000" +
  "bfd2e8e2bae120003d267b1e99b72bd83ff5600000000000bfd2895a13de8800" +
  "3d15ca14b6cfb03f3ff5600000000000bfd2895a13de88003d15ca14b6cfb03f" +
  "3ff5400000000000bfd22941fbcf7800bd165a242853da763ff5200000000000" +
  "bfd1c898c1699800bd1fafbc68e754043ff5000000000000bfd1675cababa800" +
  "3d1f1fc63382a8f03ff4e00000000000bfd1058bf9ae4800bd26a8c4fd055a66" +
  "3ff4c00000000000bfd0a324e2739000bd0c6bee7ef4030e3ff4a00000000000" +
  "bfd0402594b4d000bcf036b89ef42d7f3ff4a00000000000bfd0402594b4d000" +
  "bcf036b89ef42d7f3ff4800000000000bfcfb9186d5e40003d0d572aab993c87" +
  "3ff4600000000000bfcef0adcbdc60003d2b26b79c86af243ff4400000000000" +
  "bfce27076e2af000bd172f4f543fff103ff4200000000000bfcd5c216b4fc000" +
  "3d21ba91bbca681b3ff4000000000000bfcc8ff7c79aa0003d27794f689f8434" +
  "3ff4000000000000bfcc8ff7c79aa0003d27794f689f84343ff3e00000000000" +
  "bfcbc286742d90003d194eb0318bb78f3ff3c00000000000bfcaf3c94e80c000" +
  "3cba4e633fcd90663ff3a00000000000bfca23bc1fe2b000bd258c64dc46c1ea" +
  "3ff3a00000000000bfca23bc1fe2b000bd258c64dc46c1ea3ff3800000000000" +
  "bfc9525a9cf45000bd2ad1d904c1d4e33ff3600000000000bfc87fa06520d000" +
  "3d2bbdbf7fdbfa093ff3400000000000bfc7ab890210e0003d2bdb9072534a58" +
  "3ff3400000000000bfc7ab890210e0003d2bdb9072534a583ff3200000000000" +
  "bfc6d60fe719d000bd10e46aa3b2e2663ff3000000000000bfc5ff3070a79000" +
  "bd1e9e439f1050393ff3000000000000bfc5ff3070a79000bd1e9e439f105039" +
  "3ff2e00000000000bfc526e5e3a1b000bd20de8b90075b8f3ff2c00000000000" +
  "bfc44d2b6ccb80003d170cc16135783c3ff2c00000000000bfc44d2b6ccb8000" +
  "3d170cc16135783c3ff2a00000000000bfc371fc201e90003cf178864d27543a" +
  "3ff2800000000000bfc29552f81ff000bd248d301771c4083ff2600000000000" +
  "bfc1b72ad52f6000bd2e80a41811a3963ff2600000000000bfc1b72ad52f6000" +
  "bd2e80a41811a3963ff2400000000000bfc0d77e7cd090003d0a699688e85bf4" +
  "3ff2400000000000bfc0d77e7cd090003d0a699688e85bf43ff2200000000000" +
  "bfbfec9131dbe000bd2575545ca333f23ff2000000000000bfbe27076e2b0000" +
  "3d2a342c2af0003c3ff2000000000000bfbe27076e2b00003d2a342c2af0003c" +
  "3ff1e00000000000bfbc5e548f5bc000bd1d0c57585fbe063ff1c00000000000" +
  "bfba926d3a4ae0003d253935e85baac83ff1c00000000000bfba926d3a4ae000" +
  "3d253935e85baac83ff1a00000000000bfb8c345d631a0003d137c294d2f5668" +
  "3ff1a00000000000bfb8c345d631a0003d137c294d2f56683ff1800000000000" +
  "bfb6f0d28ae56000bd269737c93373da3ff1600000000000bfb51b073f062000" +
  "3d1f025b61c65e573ff1600000000000bfb51b073f0620003d1f025b61c65e57" +
  "3ff1400000000000bfb341d7961be0003d2c5edaccf913df3ff1400000000000" +
  "bfb341d7961be0003d2c5edaccf913df3ff1200000000000bfb16536eea38000" +
  "3d147c5e768fa3093ff1000000000000bfaf0a30c01180003d2d599e83368e91" +
  "3ff1000000000000bfaf0a30c01180003d2d599e83368e913ff0e00000000000" +
  "bfab42dd711980003d1c827ae5d6704c3ff0e00000000000bfab42dd71198000" +
  "3d1c827ae5d6704c3ff0c00000000000bfa77458f632c000bd2cfc4634f2a1ee" +
  "3ff0c00000000000bfa77458f632c000bd2cfc4634f2a1ee3ff0a00000000000" +
  "bfa39e87b9fec0003cf502b7f526feaa3ff0a00000000000bfa39e87b9fec000" +
  "3cf502b7f526feaa3ff0800000000000bf9f829b0e780000bd2980267c7e09e4" +
  "3ff0800000000000bf9f829b0e780000bd2980267c7e09e43ff0600000000000" +
  "bf97b91b07d58000bd288d5493faa6393ff0400000000000bf8fc0a8b0fc0000" +
  "bcdf1e7cf6d3a69c3ff0400000000000bf8fc0a8b0fc0000bcdf1e7cf6d3a69c" +
  "3ff0200000000000bf7fe02a6b100000bd19e23f0dda40e43ff0200000000000" +
  "bf7fe02a6b100000bd19e23f0dda40e43ff00000000000000000000000000000" +
  "00000000000000003ff000000000000000000000000000000000000000000000" +
  "3fefc000000000003f80101575890000bd10c76b999d2be83fef800000000000" +
  "3f90205658938000bd23dc5b06e2f7d23fef4000000000003f98492528c90000" +
  "bd2aa0ba325a0c343fef0000000000003fa0415d89e740003d0111c05cf1d753" +
  "3feec000000000003fa466aed42e0000bd2c167375bdfd283fee800000000000" +
  "3fa894aa149fc000bd197995d05a267d3fee4000000000003faccb73cdddc000" +
  "bd1a68f247d828073fee2000000000003faeea31c006c000bd0e113e4fc93b7b" +
  "3fede000000000003fb1973bd1466000bd25325d560d9e9b3feda00000000000" +
  "3fb3bdf5a7d1e0003d2cc85ea5db4ed73fed6000000000003fb5e95a4d97a000" +
  "bd2c69063c5d1d1e3fed4000000000003fb700d30aeac0003cec1e8da99ded32" +
  "3fed0000000000003fb9335e5d5940003d23115c3abd47da3fecc00000000000" +
  "3fbb6ac88dad6000bd1390802bf768e53feca000000000003fbc885801bc4000" +
  "3d2646d1c65aacd33fec6000000000003fbec739830a2000bd2dc068afe645e0" +
  "3fec4000000000003fbfe89139dbe000bd2534d64fa10afd3fec000000000000" +
  "3fc1178e8227e0003d21ef78ce2d07f23febe000000000003fc1aa2b7e23f000" +
  "3d2ca78e443899343feba000000000003fc2d1610c8680003d039d6ccb81b4a1" +
  "3feb8000000000003fc365fcb01590003cc62fa8234b72893feb400000000000" +
  "3fc4913d8333b0003d25837954fdb6783feb2000000000003fc527e5e4a1b000" +
  "3d2633e8e5697dc73feae000000000003fc6574ebe8c10003d19cf8b2c3c2e78" +
  "3feac000000000003fc6f0128b757000bd25118de59c21e13feaa00000000000" +
  "3fc7898d85445000bd1c6610709143053fea6000000000003fc8beafeb390000" +
  "bd073d54aae92cd13fea4000000000003fc95a5adcf700003d07f22858a0ff6f" +
  "3fea0000000000003fca93ed3c8ae000bd287243505621693fe9e00000000000" +
  "3fcb31d8575bd000bd0c358d4eace1aa3fe9c000000000003fcbd087383be000" +
  "bd2d4bc4595412b63fe9a000000000003fcc6ffbc6f01000bcf1ec72c5962bd2" +
  "3fe96000000000003fcdb13db0d49000bd2aff2af715b0353fe9400000000000" +
  "3fce530effe710003cc212276041f4303fe92000000000003fcef5ade4dd0000" +
  "bcca211565bb8e113fe90000000000003fcf991c6cb3b0003d1bcbecca0cdf30" +
  "3fe8c000000000003fd07138604d58003cf89cdb16ed4e913fe8a00000000000" +
  "3fd0c42d676160003d27188b163ceae93fe88000000000003fd1178e8227e800" +
  "bd2c210e63a5f01c3fe86000000000003fd16b5ccbacf8003d2b9acdf7a51681" +
  "3fe84000000000003fd1bf99635a68003d2ca6ed5147bdb73fe8200000000000" +
  "3fd214456d0eb8003d0a87deba46baea3fe7e000000000003fd2bef07cdc9000" +
  "3d2a9cfa4a5004f43fe7c000000000003fd314f1e1d36000bd28e27ad3213cb8" +
  "3fe7a000000000003fd36b6776be10003d116ecdb0f177c83fe7800000000000" +
  "3fd3c252773330003d183b54b606bd5c3fe76000000000003fd419b423d5e800" +
  "3d08e436ec90e09d3fe74000000000003fd4718dc271c800bd2f27ce0967d675" +
  "3fe72000000000003fd4c9e09e173000bd2e20891b0ad8a43fe7000000000000" +
  "3fd522ae0738a0003d2ebe708164c7593fe6e000000000003fd57bf753c8d000" +
  "3d1fadedee5d40ef3fe6c000000000003fd5d5bddf596000bd0a0b2a08a465dc";
// expf, exp2f and powf: `exp2fTable` (__exp2f_data.tab).
const $muslExp2fTableText =
  "3ff00000000000003fefd9b0d31585743fefb5586cf9890f3fef9301d0125b51" +
  "3fef72b83c7d517b3fef54873168b9aa3fef387a6e7562383fef1e9df51fdee1" +
  "3fef06fe0a31b7153feef1a7373aa9cb3feedea64c1234223feece086061892d" +
  "3feebfdad5362a273feeb42b569d4f823feeab07dd4854293feea47eb03a5585" +
  "3feea09e667f3bcd3fee9f75e8ec5f743feea11473eb01873feea589994cce13" +
  "3feeace5422aa0db3feeb737b0cdc5e53feec49182a3f0903feed503b23e255d" +
  "3feee89f995ad3ad3feeff76f2fb5e473fef199bdd85529c3fef3720dcef9069" +
  "3fef5818dcfba4873fef7c97337b9b5f3fefa4afa2a490da3fefd0765b6e4540";
// logf: `logfTable` (__logf_data.tab).
const $muslLogfTableText =
  "3ff661ec79f8f3bebfd57bf7808caade3ff571ed4aaf883dbfd2bef0a7c06ddb" +
  "3ff49539f0f010b0bfd01eae7f513a673ff3c995b0b80385bfcb31d8a68224e9" +
  "3ff30d190c8864a5bfc6574f0ac077583ff25e227b0b8ea0bfc1aa2bc79c8100" +
  "3ff1bb4a4a1a343fbfba4e76ce8c0e5e3ff12358f08ae5babfb1973c5a611ccc" +
  "3ff0953f419900a7bfa252f438e10c1e3ff00000000000000000000000000000" +
  "3fee608cfd9a47ac3faaa5aa5df259843feca4b31f026aa03fbc5e53aa362eb4" +
  "3feb2036576afce63fc526e57720db083fe9c2d163a1aa2d3fcbc2860d224770" +
  "3fe886e6037841ed3fd1058bc8a07ee13fe767dcf55348623fd4043057b6ee09";
// log2f and powf: `log2fTable` (__log2f_data.tab).
const $muslLog2fTableText =
  "3ff661ec79f8f3bebfdefec65b9630193ff571ed4aaf883dbfdb0b6832d4fca4" +
  "3ff49539f0f010b0bfd7418b0a1fb77b3ff3c995b0b80385bfd39de91a6dcf7b" +
  "3ff30d190c8864a5bfd01d9bf3f2b6313ff25e227b0b8ea0bfc97c1d1b3b7af0" +
  "3ff1bb4a4a1a343fbfc2f9e393af3c9f3ff12358f08ae5babfb960cbbf788d5c" +
  "3ff0953f419900a7bfaa6f9db6475fce3ff00000000000000000000000000000" +
  "3fee608cfd9a47ac3fb338ca9f24f53d3feca4b31f026aa03fc476a9543891ba" +
  "3feb2036576afce63fce840b4ac4e4d23fe9c2d163a1aa2d3fd40645f0c6651c" +
  "3fe886e6037841ed3fd88e9c2c1b9ff83fe767dcf55348623fdce0a44eb17bcc";

// ---------------------------------------------------------------------
// The tables, decoded at load.

const $muslTwoOverPi = $muslHexWords($muslTwoOverPiText, 66);
const $muslPiOverTwo = $muslTable($muslPiOverTwoText, 8);
const $muslExpTable = $muslTable($muslExpTableText, 256);
const $muslExpWords = new $Uint32ArrayCtor($muslExpTable.buffer);
const $muslLogTable = $muslTable($muslLogTableText, 512);
const $muslLog2Table = $muslTable($muslLog2TableText, 256);
const $muslPowTable = $muslTable($muslPowTableText, 384);
const $muslExp2fTable = $muslTable($muslExp2fTableText, 32);
const $muslExp2fWords = new $Uint32ArrayCtor($muslExp2fTable.buffer);
const $muslLogfTable = $muslTable($muslLogfTableText, 32);
const $muslLog2fTable = $muslTable($muslLog2fTableText, 32);
