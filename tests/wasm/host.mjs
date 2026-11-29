// The reference host for `lsc build --target wasm32` modules:
// `node tests/wasm/host.mjs <module.wasm>` runs the module's
// `main` and exits with its status. The module imports only `lsc:print`'s
// `write` and `error`, each (pointer, length) into its exported `memory`,
// to standard output and standard error, and `lsc:random`'s `fill`, random
// bytes at (pointer, length) (compiler/codegen/target_wasm32.lsc, the head
// comment). The VM gives the same imports. A length of 0 does nothing,
// wherever its pointer is.
import { readFileSync, writeSync } from "node:fs";
import { getRandomValues } from "node:crypto";

const path = process.argv[2];
if (!path) {
  writeSync(2, "usage: node tests/wasm/host.mjs <module.wasm>\n");
  process.exit(2);
}

let memory = null;
// Writes all of `length` bytes at `pointer` to descriptor `fd`.
function writeAll(fd, pointer, length) {
  if (length === 0) return;
  let bytes = new Uint8Array(memory.buffer, pointer, length);
  while (bytes.length > 0) {
    const n = writeSync(fd, bytes);
    bytes = bytes.subarray(n);
  }
}

// A module that doesn't load is the host's failure, not the program's: it
// says so on standard error with `host.mjs: `, which tests/golden_wasm.rs
// fails on whatever the status, and exits 125.
let loaded;
try {
  loaded = await WebAssembly.instantiate(readFileSync(path), imports());
} catch (error) {
  writeSync(2, `host.mjs: the module did not load: ${error.message}\n`);
  process.exit(125);
}
const { instance } = loaded;

function imports() {
  return {
  "lsc:print": {
    write: (pointer, length) => writeAll(1, pointer >>> 0, length >>> 0),
    error: (pointer, length) => writeAll(2, pointer >>> 0, length >>> 0),
  },
  // `length` random bytes at `pointer`, from the secure source, 65,536 at a
  // time, as getRandomValues takes at most that.
  "lsc:random": {
    fill: (pointer, length) => {
      if ((length >>> 0) === 0) return;
      const bytes = new Uint8Array(memory.buffer, pointer >>> 0, length >>> 0);
      for (let at = 0; at < bytes.length; at += 65536) getRandomValues(bytes.subarray(at, at + 65536));
    },
  },
  };
}

memory = instance.exports.memory;
// A trap ends the program as a native signal would: status 134 (SIGABRT's
// 128 + 6), which a program may return itself too, so the line on standard
// error, `host.mjs: the module trapped`, is what marks it.
try {
  process.exitCode = instance.exports.main() & 255;
} catch (error) {
  // The engine's own stack running out is a RangeError, the same end.
  if (!(error instanceof WebAssembly.RuntimeError) && !(error instanceof RangeError)) throw error;
  writeSync(2, `host.mjs: the module trapped: ${error.message}\n`);
  process.exitCode = 134;
}
