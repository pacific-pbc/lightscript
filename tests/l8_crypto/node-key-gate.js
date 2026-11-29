// Put after tests/golden_node.rs's poisoned prelude, for a program that
// calls `crypto.x25519` (tests/l8_crypto.rs and tests/l8_tls.rs). Node 26's
// `diffieHellman` caches each key's type in the key's slot array by index
// (`getKeyObjectAsymmetricKeyType`, node:internal/crypto/keys), which the
// prelude's `Array.prototype[3]` setter sees. So this gate lets node's own
// write through, as tests/golden_node.rs's `PROC_GATES` gates node's own
// calls, and still refuses the runtime's and the program's.
$procKeep.defineProperty(Array.prototype, "3", {
  __proto__: null,
  set: function $nodeOnlyGate(value) {
    if (!$fromNode()) throw new Error("poisoned: Array.prototype[3] setter");
    $procKeep.defineProperty(this, "3", {
      __proto__: null,
      value: value,
      writable: true,
      enumerable: true,
      configurable: true,
    });
  },
  configurable: true,
});
