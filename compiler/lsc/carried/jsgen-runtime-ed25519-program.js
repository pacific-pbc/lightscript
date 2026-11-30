// Ed25519 in a program build: `node:crypto`'s four functions, imported as
// jsgen-runtime-caps.js imports `randomFillSync` (docs/ed25519.md,
// "Routes", item 2.2).
import {
  createPrivateKey as $ed25519CreatePrivateKeyImport,
  createPublicKey as $ed25519CreatePublicKeyImport,
  sign as $ed25519SignImport,
  verify as $ed25519VerifyImport,
} from "node:crypto";

const $ed25519Crypto = {
  __proto__: null,
  createPrivateKey: $ed25519CreatePrivateKeyImport,
  createPublicKey: $ed25519CreatePublicKeyImport,
  sign: $ed25519SignImport,
  verify: $ed25519VerifyImport,
};
