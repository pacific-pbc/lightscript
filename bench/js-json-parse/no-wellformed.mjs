// What runs on an engine with no String.prototype.isWellFormed (ES2024; in
// every major browser only since October 2023), as node with it (and
// toWellFormed) deleted before an lsc module loads. The modules are
// docs/perf/js-json-parse/no-wellformed/program.lsc.txt and library.lsc.txt,
// built for node:
//   node --import <this file> <program.mjs>
//     a `--main` build, which must be the process entry: this file, loaded
//     first, deletes the two methods, then node runs the program;
//   node <this file> library <library.mjs>
//     a library build: this file deletes them, imports the library and
//     calls its export `shout("hi")`.
// NO_WELLFORMED_KEEP=1 leaves them in place, the run to compare with. Each
// line says what loaded, ran or threw.
import { pathToFileURL } from "node:url";

if (process.env.NO_WELLFORMED_KEEP !== "1") {
  delete String.prototype.isWellFormed;
  delete String.prototype.toWellFormed;
}
const entry = process.argv[1] !== undefined && import.meta.url === pathToFileURL(process.argv[1]).href;
const mode = entry ? "library" : "program";
console.log(`${mode}: isWellFormed is ${typeof String.prototype.isWellFormed}`);
if (entry) {
  const file = process.argv[3];
  let m;
  try {
    m = await import(pathToFileURL(file).href);
    console.log("library: loaded");
  } catch (e) {
    console.log(`library: loading threw ${e.constructor.name}: ${e.message}`);
    process.exit(1);
  }
  try {
    console.log(`library: shout("hi") gave ${JSON.stringify(m.shout("hi"))}`);
  } catch (e) {
    console.log(`library: shout("hi") threw ${e.constructor.name}: ${e.message}`);
  }
}
