// SHA-2 and HMAC in a library build, which has no `node:` import so that
// it loads in a browser (docs/j1-js-backend.md, "A library in a browser"):
// `node:crypto` from `process.getBuiltinModule`, taken at load (node 22.3
// and 20.16), or `null` on a host without it, where the LightScript of
// compiler/lsc2/carried/hash.lsc and hmac.lsc runs instead.
const $hashNodeCrypto = (() => {
  const host = $hostProcess;
  if (host === null || typeof host !== "object") return null;
  const get = host.getBuiltinModule;
  if (typeof get !== "function") return null;
  try {
    const crypto = $apply(get, host, ["node:crypto"]);
    return crypto !== null && typeof crypto === "object" ? crypto : null;
  } catch (e) {
    return null;
  }
})();
