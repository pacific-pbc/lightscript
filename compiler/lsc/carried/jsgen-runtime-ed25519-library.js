// Ed25519 in a library build, which has no `node:` import so that it loads
// in a browser (docs/j1-js-backend.md, "A library in a browser"):
// `node:crypto`'s four functions from `process.getBuiltinModule`, taken
// at load (node 22.3 and 20.16), or `null` on a host without it or where
// asking for it throws, as jsgen-runtime-hash-library.js takes its own.
const $ed25519Crypto = (() => {
  const host = $hostProcess;
  if (host === null || typeof host !== "object") return null;
  const get = host.getBuiltinModule;
  if (typeof get !== "function") return null;
  let crypto;
  try {
    crypto = $apply(get, host, ["node:crypto"]);
  } catch (e) {
    return null;
  }
  if (crypto === null || typeof crypto !== "object") return null;
  return {
    __proto__: null,
    createPrivateKey: crypto.createPrivateKey,
    createPublicKey: crypto.createPublicKey,
    sign: crypto.sign,
    verify: crypto.verify,
  };
})();
