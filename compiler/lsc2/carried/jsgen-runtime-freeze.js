// ---------------------------------------------------------------------
// Frozen intrinsics. A program build has no
// other JS in its realm but node's own, so once the runtime has captured
// what it needs, it freezes `Object.prototype`, `Function.prototype` and
// `Array.prototype`, before any generated code runs. A value or a setter
// put there later then fails, so node's own objects, which reach
// `Object.prototype`, read nothing a host planted (docs/j1-js-backend.md,
// "Node's own objects").
//
// Freezing alone breaks code that overrides by assignment: with
// `Object.prototype.toString` read-only, `obj.toString = f` throws in
// strict code. So each own data property first becomes an accessor whose
// setter gives the object it is set on an own property, as node's
// `--frozen-intrinsics` does (lib/internal/freeze_intrinsics.js,
// `enableDerivedOverride`, from SES).
//
// The freeze is a lock, key by key, not `Object.freeze`: each own key
// made non-configurable, then no new key. `Object.isFrozen` is then true
// all the same. After `Object.freeze` of `Object.prototype` or
// `Array.prototype`, V8 takes every growing or holey indexed store
// (`a[i] = x`) on its slow path, 6 to 13 times slower, which cost whole
// programs 5 to 22% on node v22.23.3 and v26.4.0. The lock leaves those
// stores fast.
// ---------------------------------------------------------------------

function $tameOverride(proto, key) {
  const d = $getOwnPropertyDescriptor(proto, key);
  if (d === undefined || !$hasOwn(d, "value") || !d.configurable) return;
  const value = d.value;
  $ObjectDefineProperty(proto, key, {
    __proto__: null,
    get: function () {
      return value;
    },
    set: function (v) {
      if (this === proto || this === null || (typeof this !== "object" && typeof this !== "function")) {
        throw new $TypeErrorCtor("a frozen built-in prototype");
      }
      $ObjectDefineProperty(this, key, {
        __proto__: null,
        value: v,
        writable: true,
        enumerable: true,
        configurable: true,
      });
    },
    enumerable: d.enumerable,
    configurable: d.configurable,
  });
}

// Each own key of `proto` non-configurable, and a data key non-writable;
// then `proto` takes no new key.
function $lockPrototype(proto) {
  const keys = $ownKeys(proto);
  for (let i = 0; i < keys.length; i++) {
    const d = $getOwnPropertyDescriptor(proto, keys[i]);
    $ObjectDefineProperty(
      proto,
      keys[i],
      $hasOwn(d, "value") ? { __proto__: null, configurable: false, writable: false } : { __proto__: null, configurable: false },
    );
  }
  $ObjectPreventExtensions(proto);
}

function $freezeIntrinsics() {
  const protos = [$ObjectProto, $ObjectGetPrototypeOf($tameOverride), $ArrayProto];
  for (let i = 0; i < protos.length; i++) {
    const proto = protos[i];
    const keys = $ownKeys(proto);
    for (let j = 0; j < keys.length; j++) $tameOverride(proto, keys[j]);
    $lockPrototype(proto);
  }
  // The lock covers what a page's narrower one does, so appends skip the
  // chain checks here too (`$lockAppendChain` in jsgen-runtime.js).
  $lockAppendChain();
}
