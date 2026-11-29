// Just enough of a page's DOM for a callable's runtime (compiler/lsc2/carried/
// jsgen-runtime-domread.js) to load and run under node's `vm`, where an
// isolated world's `document`, `MutationObserver`, event targets and timers
// do not exist: tests/callable_target.rs builds the world from `make(vm,
// options)`. Nothing here is the runtime's code: it only stands in for the
// browser, and `control` lets a test fire what the browser would.
//
// options.stickyRemove: `removeEventListener` throws, as a browser that
// would not take a listener off would (the cleanup's count of what is left).
module.exports = function make(vm, options) {
  options = options || {};
  const listeners = new Map();
  let observers = [];
  const timers = new Map();
  let nextTimer = 1;
  const realPerf = performance;
  const control = {
    now: null,
    clock: 0,
    visible: "visible",
    focused: true,
    online: true,
    nodes: [],
    queryHook: null,
    timers,
    // A node for a callable's bound-node argument: `kind` is "input", "textarea", "select",
    // "div", "text" (a text node), "other" (a node of another document), "foreign" (an
    // `input` of another namespace: the right `localName`, no value getter of its own) or
    // "plain" (a value that is no node at all); `props` set `_value`, `_connected`.
    make(kind, props) {
      let n;
      if (kind === "input") n = new HTMLInputElement();
      else if (kind === "textarea") n = new HTMLTextAreaElement();
      else if (kind === "select") n = new HTMLSelectElement();
      else if (kind === "text") n = new Node();
      else if (kind === "plain") return {};
      else n = new Element();
      if (kind === "text") n._nodeType = 3;
      else if (kind === "foreign") n._localName = "input";
      else if (kind !== "div") n._localName = kind;
      if (kind === "other") n._owner = {};
      return Object.assign(n, props || {});
    },
    listenerCount() {
      let n = 0;
      for (const byType of listeners.values()) for (const fns of byType.values()) n += fns.length;
      return n;
    },
    observerCount() {
      return observers.length;
    },
    // `trusted` is the fake event's `isTrusted`: a browser's own event is true, a page script's
    // synthetic one false; "data" is an event whose `isTrusted` is a plain `true` value, and
    // "proto" one whose getter is on its prototype, neither of which a browser's event has.
    fire(target, type, eventTarget, trusted = true) {
      const byType = listeners.get(target);
      const fns = byType && byType.get(type) ? byType.get(type).slice() : [];
      for (const fn of fns) fn(new Event(type, eventTarget === undefined ? target : eventTarget, trusted));
      return fns.length;
    },
    mutate() {
      for (const o of observers.slice()) o.cb([], o);
      return observers.length;
    },
    advance(ms) {
      const until = control.clock + ms;
      for (;;) {
        let due = null;
        for (const [id, t] of timers) if (t.at <= until && (due === null || t.at < due.t.at)) due = { id, t };
        if (due === null) break;
        control.clock = due.t.at;
        timers.delete(due.id);
        due.t.fn();
      }
      control.clock = until;
    },
  };
  class EventTarget {
    addEventListener(type, fn) {
      if (!listeners.has(this)) listeners.set(this, new Map());
      const byType = listeners.get(this);
      if (!byType.has(type)) byType.set(type, []);
      byType.get(type).push(fn);
    }
    removeEventListener(type, fn) {
      if (options.stickyRemove) throw new Error("removeEventListener failed");
      const byType = listeners.get(this);
      if (!byType || !byType.has(type)) return;
      byType.set(type, byType.get(type).filter((f) => f !== fn));
    }
  }
  class Event {
    constructor(type, target, trusted = true) {
      this._type = type;
      this._target = target;
      // As in a browser, `isTrusted` is the event's own unforgeable accessor.
      if (trusted === "data") {
        Object.defineProperty(this, "isTrusted", { value: true });
      } else if (trusted === "proto") {
        const proto = Object.create(Event.prototype);
        Object.defineProperty(proto, "isTrusted", { get: () => true });
        Object.setPrototypeOf(this, proto);
      } else {
        Object.defineProperty(this, "isTrusted", { get: () => trusted });
      }
    }
    get type() {
      return this._type;
    }
    get target() {
      return this._target;
    }
  }
  class Node extends EventTarget {
    get textContent() {
      return "";
    }
    get parentElement() {
      return null;
    }
    // As a browser's getters throw for a value that is no `Node`, these do.
    get nodeType() {
      if (!(this instanceof Node)) throw new TypeError("Illegal invocation");
      return this._nodeType === undefined ? 1 : this._nodeType;
    }
    get isConnected() {
      if (!(this instanceof Node)) throw new TypeError("Illegal invocation");
      return this._connected === undefined ? true : this._connected;
    }
    get ownerDocument() {
      if (!(this instanceof Node)) throw new TypeError("Illegal invocation");
      return this._owner === undefined ? document : this._owner;
    }
  }
  class NodeList {
    constructor(items) {
      this._items = items;
    }
    get length() {
      return this._items.length;
    }
    item(i) {
      return this._items[i] === undefined ? null : this._items[i];
    }
  }
  class DOMRectList {
    get length() {
      return 0;
    }
    item() {
      return null;
    }
  }
  class DOMRectReadOnly {
    get width() {
      return 0;
    }
    get height() {
      return 0;
    }
    get left() {
      return 0;
    }
    get top() {
      return 0;
    }
    get right() {
      return 0;
    }
    get bottom() {
      return 0;
    }
  }
  class Element extends Node {
    get localName() {
      return this._localName === undefined ? "div" : this._localName;
    }
    querySelector() {
      return null;
    }
    matches() {
      return false;
    }
    closest() {
      return null;
    }
    getAttribute() {
      return null;
    }
    getClientRects() {
      return new DOMRectList();
    }
  }
  // The form controls `dom.read.value` captures the `value` getter of.
  class HTMLInputElement extends Element {
    get value() {
      if (!(this instanceof HTMLInputElement || this instanceof HTMLTextAreaElement || this instanceof HTMLSelectElement)) throw new TypeError("Illegal invocation");
      return this._value === undefined ? "" : this._value;
    }
  }
  class HTMLTextAreaElement extends Element {
    get value() {
      if (!(this instanceof HTMLInputElement || this instanceof HTMLTextAreaElement || this instanceof HTMLSelectElement)) throw new TypeError("Illegal invocation");
      return this._value === undefined ? "" : this._value;
    }
  }
  class HTMLSelectElement extends Element {
    get value() {
      if (!(this instanceof HTMLInputElement || this instanceof HTMLTextAreaElement || this instanceof HTMLSelectElement)) throw new TypeError("Illegal invocation");
      return this._value === undefined ? "" : this._value;
    }
  }
  class Document extends Node {
    querySelectorAll() {
      if (control.queryHook) control.queryHook();
      return new NodeList(control.nodes);
    }
    get visibilityState() {
      return control.visible;
    }
    hasFocus() {
      return control.focused;
    }
  }
  class Navigator {
    get onLine() {
      return control.online;
    }
  }
  class MutationObserver {
    constructor(cb) {
      this.cb = cb;
    }
    observe() {
      observers.push(this);
    }
    disconnect() {
      observers = observers.filter((o) => o !== this);
    }
  }
  // options.noOwnerDocument: a world whose `Node.prototype` has no `ownerDocument` getter, so
  // the frame's captures fail and every node must be refused (`bad_node`).
  if (options.noOwnerDocument) delete Node.prototype.ownerDocument;
  const document = new Document();
  const globals = {
    performance: {
      now() {
        return control.now === null ? realPerf.now() : control.now;
      },
    },
    setTimeout(fn, ms) {
      const id = nextTimer++;
      timers.set(id, { fn, at: control.clock + ms });
      return id;
    },
    clearTimeout(id) {
      timers.delete(id);
    },
    TextEncoder,
    TextDecoder,
    crypto,
    document,
    Document,
    Node,
    Element,
    HTMLInputElement,
    HTMLTextAreaElement,
    HTMLSelectElement,
    NodeList,
    DOMRectList,
    DOMRectReadOnly,
    MutationObserver,
    EventTarget,
    Event,
    Navigator,
    navigator: new Navigator(),
  };
  // The window is the world's global: an event target, with a viewport.
  const world = vm.createContext(globals);
  vm.runInContext(
    "Object.defineProperty(globalThis, 'innerWidth', { get() { return 800; }, configurable: true });" +
      "Object.defineProperty(globalThis, 'innerHeight', { get() { return 600; }, configurable: true });",
    world
  );
  const win = vm.runInContext("globalThis", world);
  const add = EventTarget.prototype.addEventListener;
  const remove = EventTarget.prototype.removeEventListener;
  Object.defineProperty(win, "addEventListener", { value: function (t, f) { return add.call(win, t, f); }, configurable: true });
  Object.defineProperty(win, "removeEventListener", { value: function (t, f) { return remove.call(win, t, f); }, configurable: true });
  return { world, control, win, document };
};
