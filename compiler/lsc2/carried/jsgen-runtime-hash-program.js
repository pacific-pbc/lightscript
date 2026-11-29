// SHA-2 and HMAC in a program build: `node:crypto`'s two functions,
// imported as jsgen-runtime-ed25519-program.js imports its four.
import { createHash as $hashCreateHashImport, createHmac as $hashCreateHmacImport } from "node:crypto";

const $hashNodeCrypto = {
  __proto__: null,
  createHash: $hashCreateHashImport,
  createHmac: $hashCreateHmacImport,
};
