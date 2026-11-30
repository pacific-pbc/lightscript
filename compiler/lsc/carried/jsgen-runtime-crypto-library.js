// The `crypto` namespace in a library build, which has no `node:` import
// so that it loads in a browser (docs/j1-js-backend.md, "A library in a
// browser"): `node:crypto`'s eleven functions from
// `process.getBuiltinModule`, taken at load, or `null` on a host without
// it or where asking for it throws, as jsgen-runtime-ed25519-library.js
// takes its own.
const $cryptoNode = (() => {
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
    createCipheriv: crypto.createCipheriv,
    createDecipheriv: crypto.createDecipheriv,
    createECDH: crypto.createECDH,
    createHash: crypto.createHash,
    createHmac: crypto.createHmac,
    createPrivateKey: crypto.createPrivateKey,
    createPublicKey: crypto.createPublicKey,
    diffieHellman: crypto.diffieHellman,
    randomFillSync: crypto.randomFillSync,
    sign: crypto.sign,
    verify: crypto.verify,
  };
})();
