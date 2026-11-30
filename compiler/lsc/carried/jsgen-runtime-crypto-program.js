// The `crypto` namespace in a program build: `node:crypto`'s eleven
// functions, imported as jsgen-runtime-ed25519-program.js imports its own
// (docs/l8-tls.md, "The `crypto` namespace").
import {
  createCipheriv as $cryptoCreateCipherivImport,
  createDecipheriv as $cryptoCreateDecipherivImport,
  createECDH as $cryptoCreateECDHImport,
  createHash as $cryptoCreateHashImport,
  createHmac as $cryptoCreateHmacImport,
  createPrivateKey as $cryptoCreatePrivateKeyImport,
  createPublicKey as $cryptoCreatePublicKeyImport,
  diffieHellman as $cryptoDiffieHellmanImport,
  randomFillSync as $cryptoRandomFillSyncImport,
  sign as $cryptoSignImport,
  verify as $cryptoVerifyImport,
} from "node:crypto";

const $cryptoNode = {
  __proto__: null,
  createCipheriv: $cryptoCreateCipherivImport,
  createDecipheriv: $cryptoCreateDecipherivImport,
  createECDH: $cryptoCreateECDHImport,
  createHash: $cryptoCreateHashImport,
  createHmac: $cryptoCreateHmacImport,
  createPrivateKey: $cryptoCreatePrivateKeyImport,
  createPublicKey: $cryptoCreatePublicKeyImport,
  diffieHellman: $cryptoDiffieHellmanImport,
  randomFillSync: $cryptoRandomFillSyncImport,
  sign: $cryptoSignImport,
  verify: $cryptoVerifyImport,
};
