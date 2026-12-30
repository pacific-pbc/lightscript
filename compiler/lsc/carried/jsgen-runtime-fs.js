
// ---------------------------------------------------------------------
// The `fs` capability and its `fs.under` membrane (J2 slice C2;
// docs/j1-js-backend.md, "J2 slice C2"). Only a program build contains this
// file, after jsgen-runtime-caps.js.
//
// 1. Authority. `main`'s `fs`, `fs.read` or `fs.write` is the one fs root
//    (`$capFs`, granted by `$grantRoots`). A narrowing `fs.under(prefix)` is
//    a new frozen, null-prototype handle with no own property, stamped with
//    its parent and its prefix's real path, resolved once as the narrowing
//    is made (`$fsPin`). Every function that lists an fs capability
//    takes it as a hidden parameter, as native does, and each operation
//    walks the chain up to the root (`$fsChain`); anything else throws, which
//    takes the abort path.
// 2. The checks are native's (src/runtime-capabilities.ll for `readText` and
//    `writeText`, src/runtime-io.c for the rest): the same order, the same
//    `realpath`, the same component comparison and the same messages. Each
//    real path is read as bytes and must be valid UTF-8; one that is not is
//    refused, never compared or entered after a lossy decode. Every check
//    runs synchronously (`realpathSync.native`, `lstatSync`; `$fsRealpathNow`,
//    `$fsLstatNow`), so it makes no host request whose `oncomplete` an
//    `Object.prototype` setter could forge, and a path goes to node as a name
//    it cannot read as a URL (`$fsName`): off the permission model as the
//    name's bytes, under it with a leading `./` on a relative leaf, which has
//    no scheme (docs/j1 "Threats and answers" item 16).
// 3. Confinement. Node has no `openat`. Under a narrowing, the operation does
//    not run on the checked path string. In one synchronous stretch, with no
//    event-loop turn inside it, it changes the process's directory to the
//    real path of the outermost prefix, or of its parent when the
//    operation is on that prefix's own path and that path is no directory
//    (`$fsWalkRoot`), then enters each directory of the
//    checked path one component at a time: `lstat` says it is a directory
//    and not a symbolic link, `chdir` enters it, and `stat(".")` must give
//    the same device and inode. The last component is then used relative to
//    that directory: `readText` and `writeText` open it with `O_NOFOLLOW`
//    and `O_NONBLOCK`, so the open never waits, and act only on a regular
//    file (`fstat`); the other operations finish there. Then it changes
//    back to the starting directory. So a directory swapped for a symbolic
//    link at any time is refused or never followed, and no host callback,
//    signal handler or other task ever runs with the process inside a
//    narrowing. A `readText` or `writeText` then reads or writes its
//    descriptor with callbacks, which needs no directory.
// 4. Waiting. Each operation is a runtime generator driven by callbacks of
//    the callback-style `fs` functions captured below, never a promise. A
//    pending operation counts as a host operation (`$hostStart`), so it is
//    never taken for a deadlock. Operations on the root `fs` are callbacks
//    throughout, as native runs them on its I/O thread: a `readText` of a
//    FIFO waits in its own task only.
// 5. Node's permission model (`--permission`) compares each path it is
//    given with each grant as a string, after a lexical `path.resolve`
//    against `getcwd()`, which is a real path; it resolves no link. This
//    runtime opens real paths, and the walk uses names relative to a
//    directory it entered. So a narrow grant must name real paths
//    (`/private/var/...` on macOS, not `/var/...`), the starting directory
//    included when a narrowing is used: the walk returns to it with
//    `chdir`, which is a read. Two model refusals have their own route:
//    the `realpath` of a parent outside the grant (`$fsGrantedParent`),
//    and `fchmod`, which the model disables (`$fsMakeDirAt`).
// ---------------------------------------------------------------------

import {
  open as $fsOpenImport,
  close as $fsCloseImport,
  lstat as $fsLstatImport,
  mkdir as $fsMkdirImport,
  fchmod as $fsFchmodImport,
  unlink as $fsUnlinkImport,
  rmdir as $fsRmdirImport,
  readdir as $fsReaddirImport,
  fstat as $fsFstatImport,
  rename as $fsRenameImport,
  link as $fsLinkImport,
  chmod as $fsChmodImport,
  renameSync as $fsRenameSyncImport,
  linkSync as $fsLinkSyncImport,
  chmodSync as $fsChmodSyncImport,
  realpathSync as $fsRealpathSyncImport,
  accessSync as $fsAccessSyncImport,
  readlinkSync as $fsReadlinkSyncImport,
  openSync as $fsOpenSyncImport,
  lstatSync as $fsLstatSyncImport,
  statSync as $fsStatSyncImport,
  fstatSync as $fsFstatSyncImport,
  mkdirSync as $fsMkdirSyncImport,
  fchmodSync as $fsFchmodSyncImport,
  unlinkSync as $fsUnlinkSyncImport,
  rmdirSync as $fsRmdirSyncImport,
  readdirSync as $fsReaddirSyncImport,
  fsync as $fsFsyncImport,
  fsyncSync as $fsFsyncSyncImport,
  ftruncate as $fsFtruncateImport,
  lutimes as $fsLutimesImport,
  lutimesSync as $fsLutimesSyncImport,
  statfs as $fsStatfsImport,
  statfsSync as $fsStatfsSyncImport,
  constants as $fsConstantsImport,
} from "node:fs";
import { constants as $fsOsConstantsImport } from "node:os";

// A path node cannot read as a URL. Node's `getValidatedPath`
// runs `isURL(path)`, which reads `path.href` (then `.protocol`, `.auth`,
// `.path`): a getter for `href` on `Object.prototype` makes a jail name like
// `file:etc` a `file:` URL that `fileURLToPath` resolves outside the
// narrowing. This runtime opens real paths, and native names a path by its
// bytes, so a path goes to node as the name's UTF-8 bytes in a `Uint8Array`
// with an own `href` of `undefined`. `isURL` returns false at the first read
// of that own `href`, with no prototype consulted (node v22.23.3 and
// v26.4.0), and node uses the bytes. `defineProperty` writes an own property
// even with a setter for `href` on `Object.prototype`.
//
// The byte name is only off node's permission model (`--permission`): under
// it node refuses a `Uint8Array` path to `lstat`, `chmod`, `rename`, `mkdir`
// and `rmdir` (`ERR_INVALID_ARG_TYPE`), so the path must be a string there.
// A string is still read as a URL by a poisoned `isURL`, and node's grant is
// no second boundary: `lsc caps --target node` grants `--allow-fs-read=*` by
// default, so `fileURLToPath` of a jail name can leave the narrowing with the
// grant's blessing. So under the model a *relative* name — the leaf the walk
// operates by, relative to the directory it entered — is given a leading
// `./`. `./file:probe` has no scheme, so `new URL` of it throws and
// `fileURLToPath` never resolves it; the name still reaches the same file in
// the current directory. An absolute path has no scheme either and is never a
// valid URL, so it is passed unchanged. `process.chdir` always takes the
// string: it resolves no URL, and the walk gives it one.
const $fsHrefUndefined = $ObjectFreeze({ __proto__: null, value: undefined });
function $fsName(path) {
  if ($permissionModel) {
    if (path.length > 0 && $codePointAt(path, 0) !== 47) return "./" + path;
    return path;
  }
  const u8 = $teEncode(path);
  $ObjectDefineProperty(u8, "href", $fsHrefUndefined);
  return u8;
}

const $fsOpen = (path, flags, mode, cb) => $fsOpenImport($fsName(path), flags, mode, cb);
const $fsClose = $fsCloseImport;
const $fsMkdir = (path, mode, cb) => $fsMkdirImport($fsName(path), mode, cb);
const $fsFchmod = $fsFchmodImport;
const $fsUnlink = (path, cb) => $fsUnlinkImport($fsName(path), cb);
const $fsRmdir = (path, cb) => $fsRmdirImport($fsName(path), cb);
const $fsReaddir = (path, options, cb) => $fsReaddirImport($fsName(path), options, cb);
const $fsRename = (from, to, cb) => $fsRenameImport($fsName(from), $fsName(to), cb);
const $fsLink = (from, to, cb) => $fsLinkImport($fsName(from), $fsName(to), cb);
const $fsChmod = (path, mode, cb) => $fsChmodImport($fsName(path), mode, cb);
const $fsRenameSync = (from, to) => $fsRenameSyncImport($fsName(from), $fsName(to));
const $fsLinkSync = (from, to) => $fsLinkSyncImport($fsName(from), $fsName(to));
const $fsChmodSync = (path, mode) => $fsChmodSyncImport($fsName(path), mode);
const $fsLutimes = (path, atime, mtime, cb) => $fsLutimesImport($fsName(path), atime, mtime, cb);
const $fsLutimesSync = (path, atime, mtime) => $fsLutimesSyncImport($fsName(path), atime, mtime);
const $fsOpenSync = (path, flags, mode) => $fsOpenSyncImport($fsName(path), flags, mode);
const $fsReadlinkSync = (path, options) => $fsReadlinkSyncImport($fsName(path), options);
const $fsMkdirSync = (path, mode) => $fsMkdirSyncImport($fsName(path), mode);
const $fsFchmodSync = $fsFchmodSyncImport;
const $fsUnlinkSync = (path) => $fsUnlinkSyncImport($fsName(path));
const $fsRmdirSync = (path) => $fsRmdirSyncImport($fsName(path));
const $fsReaddirSync = (path, options) => $fsReaddirSyncImport($fsName(path), options);
// libc's `realpath`, as native calls it, by name only (`.native`, never the
// callback form: a synchronous call makes no `req` whose `oncomplete` a
// setter on `Object.prototype` could forge). On macOS it also
// gives each name the case and normalization stored on disk, so two
// spellings of one directory compare equal, as they do natively.
const $fsRealpathSync = (path, options) => $fsRealpathSyncImport.native($fsName(path), options);
const $fsFsync = $fsFsyncImport;
const $fsFsyncSync = $fsFsyncSyncImport;
const $fsFtruncate = $fsFtruncateImport;
const $O_RDONLY = $fsConstantsImport.O_RDONLY;
const $O_WRONLY = $fsConstantsImport.O_WRONLY;
const $O_RDWR = $fsConstantsImport.O_RDWR;
const $O_CREAT = $fsConstantsImport.O_CREAT;
const $O_TRUNC = $fsConstantsImport.O_TRUNC;
const $O_EXCL = $fsConstantsImport.O_EXCL;
const $O_APPEND = $fsConstantsImport.O_APPEND;
const $O_NOFOLLOW = $fsConstantsImport.O_NOFOLLOW;
const $O_NONBLOCK = $fsConstantsImport.O_NONBLOCK;
const $O_DIRECTORY = $fsConstantsImport.O_DIRECTORY;
const $X_OK = $fsConstantsImport.X_OK;
const $fsLinux = process.platform === "linux";
// Linux's O_PATH (010000000 on x86_64 and arm64), which node's
// `fs.constants` leaves out.
const $O_PATH = 0o10000000;
const $chdirFn = process.chdir;
// Stats as `bigint`s: an inode number can pass 2^53.
const $fsBigStats = $ObjectFreeze({ __proto__: null, bigint: true });
// Names as raw bytes. Node turns a string option into an ordinary object,
// which reads `signal`, `recursive` and `withFileTypes` through
// `Object.prototype`; this one has no prototype.
const $fsAsBuffer = $ObjectFreeze({ __proto__: null, encoding: "buffer" });

// A stat result, as the runtime reads it: a null-prototype record of the
// fields it uses, each taken only as an own data property of node's
// stats object (`blocks`, which node may leave out, through
// `$statOptional`). Node sets each field by assignment (`this.mode = mode`),
// so a setter on `Object.prototype` can take the write and a getter there
// can answer the read: a symbolic link would then pass for a file, and
// `chmod` by name would follow it out of an `fs.under` narrowing. A field
// that is not the object's own fails the stat, so the operation is
// refused.
// The error code of a failure no system call gave (a
// write that wrote nothing, a refused stat), as native's `noErrno`: no
// errno has it, so `$fsNamedFailure` leaves it a bare "I/O failed", while a
// real EIO is named.
const $noErrno = "NOERRNO";
const $statRefused = $ObjectFreeze({ __proto__: null, code: $noErrno });

function $statField(st, name) {
  const d = st === null || typeof st !== "object" ? undefined : $getOwnPropertyDescriptor(st, name);
  if (d === undefined || !$hasOwn(d, "value") || typeof d.value !== "bigint") throw $statRefused;
  return d.value;
}

function $statOf(st) {
  return {
    __proto__: null,
    mode: $statField(st, "mode"),
    dev: $statField(st, "dev"),
    ino: $statField(st, "ino"),
    uid: $statField(st, "uid"),
    gid: $statField(st, "gid"),
    size: $statField(st, "size"),
    nlink: $statField(st, "nlink"),
    mtimeNs: $statField(st, "mtimeNs"),
    atimeNs: $statField(st, "atimeNs"),
    ctimeNs: $statField(st, "ctimeNs"),
    blocks: $statOptional(st, "blocks"),
  };
}

// A field node may leave out, as `blocks`: its own `bigint`
// value, read as `$statField` reads one, or `undefined` where it is not an
// own data property holding a `bigint` (`$fsAllocated` then gives null).
// A getter or a setter on `Object.prototype` can't answer it.
function $statOptional(st, name) {
  const d = st === null || typeof st !== "object" ? undefined : $getOwnPropertyDescriptor(st, name);
  if (d === undefined || !$hasOwn(d, "value") || typeof d.value !== "bigint") return undefined;
  return d.value;
}

// The callback of an asynchronous stat, given the record or the refusal.
function $statDone(cb, err, st) {
  if (err !== null && err !== undefined) return cb(err, undefined);
  let rec;
  try {
    rec = $statOf(st);
  } catch (e) {
    return cb(e, undefined);
  }
  return cb(null, rec);
}

// A `statfs` result (node 18.15 and up), read as
// `$statOf` reads a stat's: each field only as an own `bigint`.
function $statfsOf(st) {
  return {
    __proto__: null,
    bsize: $statField(st, "bsize"),
    blocks: $statField(st, "blocks"),
    bfree: $statField(st, "bfree"),
    bavail: $statField(st, "bavail"),
    files: $statField(st, "files"),
    ffree: $statField(st, "ffree"),
  };
}

function $statfsDone(cb, err, st) {
  if (err !== null && err !== undefined) return cb(err, undefined);
  let rec;
  try {
    rec = $statfsOf(st);
  } catch (e) {
    return cb(e, undefined);
  }
  return cb(null, rec);
}

const $fsStatfs = (path, options, cb) => $fsStatfsImport($fsName(path), options, (err, st) => $statfsDone(cb, err, st));
const $fsStatfsSync = (path, options) => $statfsOf($fsStatfsSyncImport($fsName(path), options));
const $fsLstat = (path, options, cb) => $fsLstatImport($fsName(path), options, (err, st) => $statDone(cb, err, st));
const $fsFstat = (fd, options, cb) => $fsFstatImport(fd, options, (err, st) => $statDone(cb, err, st));
const $fsLstatSync = (path, options) => $statOf($fsLstatSyncImport($fsName(path), options));
const $fsStatSync = (path, options) => $statOf($fsStatSyncImport($fsName(path), options));
const $fsFstatSync = (fd, options) => $statOf($fsFstatSyncImport(fd, options));

// Whether node runs under its permission model (`--permission`), where
// `fchmod` is disabled whatever the grant (lib/fs.js, node 24 and 26):
// `makeDir` then never sets a mode after `mkdir` (`$fsMakeDirAt`). It also
// governs `$fsName`, so it is read before the first fs call (`$cwd0`).
const $permissionModel = (() => {
  try {
    const p = process.permission;
    return typeof p === "object" && p !== null;
  } catch (e) {
    return false;
  }
})();

// The path of the directory the program started in. Native resolves a
// relative path against the process's directory, which no LightScript code
// can change; this runtime resolves it against this path, and returns to
// it after each walk. `null` (no confined operation runs, and a relative
// path is not found) when node cannot give it, or when the path it gives
// is not that directory: a name that is not UTF-8 decodes to another one.
const $cwd0 = (() => {
  try {
    const d = process.cwd();
    if (typeof d !== "string" || d.length === 0) return null;
    const here = $fsStatSync(".", $fsBigStats);
    const there = $fsStatSync(d, $fsBigStats);
    return here.dev === there.dev && here.ino === there.ino ? d : null;
  } catch (e) {
    return null;
  }
})();
const $euid = (() => {
  try {
    return typeof process.geteuid === "function" ? process.geteuid() : -1;
  } catch (e) {
    return -1;
  }
})();
const $enoent = $ObjectFreeze({ __proto__: null, code: "ENOENT" });
// S1-01: a directory that a narrowed open refused (`$fsOpenChecked`), as
// native's open or read of it fails.
const $eisdir = $ObjectFreeze({ __proto__: null, code: "EISDIR" });
// A real path that is not valid UTF-8 (possible on Linux).
const $eilseq = $ObjectFreeze({ __proto__: null, code: "UTF8" });
// S1-03: a write that wrote nothing (`$fsWriteAtomicIn`).
const $eio = $ObjectFreeze({ __proto__: null, code: $noErrno });

// Native's messages.
const $msgFileFailed = "file I/O failed";
const $msgFailed = "I/O failed";
const $msgDenied = "permission denied";
const $msgNotFound = "not found";
// S1-01: any `fs` call given an empty path (`$fsRunPath`).
const $msgEmptyPath = "the path is empty";
const $msgExists = "already exists";
const $msgIsDir = "is a directory";
const $msgMode = "mode must be in 0..0o777";
const $msgChmodMode = "mode must be in 0..0o7777";
const $msgNotEmpty = "not empty";
const $msgNotDir = "not a directory";
const $msgLink = "is a symbolic link";
const $msgCrossDevice = "on another file system";
const $msgUnsupported = "not supported by the file system";
const $msgPrefix = "a temporary name prefix cannot contain / or NUL";
// Two node-only gaps in `fs.removeTree` where native removes by a name's
// bytes (j1-js-backend.md item 16.2). Under `--permission` node rejects a
// `Uint8Array` path, so no entry whose name is not valid UTF-8 can be named
// to remove it. Off the model a non-UTF-8 *file* is removed by its bytes, but
// a non-UTF-8 *directory* cannot be entered: `process.chdir` — node's only
// descriptor-relative descent, the stand-in for `openat` — takes no bytes.
const $msgTreeNonUtf8 = "a non-UTF-8 name is not supported under --permission";
const $msgTreeDirBytes = "a non-UTF-8 directory name is not supported on the node target";
// removeTree("/"), or "/.." (both canonicalize to "/"), would walk the whole
// file system; the root is never the code's to remove, on either target.
const $msgTreeRoot = "the file system root is not removable";
// The file handle's own (docs/file-handle.md), native's as well.
const $msgNotRegular = "not a regular file";
// An O_NONBLOCK open of a regular file under another process's
// lease (`$fsLeaseRefused`), as native's `leaseConflict` (runtime/files.lsc)
// and `leaseText` (runtime/io.lsc): `fs.open`'s and `fs.copyFile`'s, and,
// under a narrowing, that of `fs.readTextStrict`, `fs.readTextLossy`, and
// `fs.writeText` and `fs.writeBytes` called without `createNew:` or
// `mode:`, whose open alone is O_NONBLOCK here (`$fsOpenChecked`); the
// writes with options keep their blocking open (`$fsOpenForWriteSync`).
const $msgLease = "I/O failed: another process holds a lease (EWOULDBLOCK)";
const $msgFileLease = "file I/O failed: another process holds a lease (EWOULDBLOCK)";
// S2-01: `fs.copyFile` onto its own source, with `overwrite: true`.
const $msgSameFile = "the source and the destination are the same file";
// `fs.setModifiedMs`'s range.
const $msgTime = "the time must be in 0..8589934591999 milliseconds";
const $msgFileClosed = "the file handle is closed";
const $msgReadOnly = "the file handle is read-only";
const $msgNegative = "a negative offset or length";
const $msgOutOfMemory = "out of memory budget";
// Node's permission model disables `fsync` whatever the grant (node 22 and later);
// a sync that did nothing would lose durability unseen, so it is an error.
const $msgNoSync = "sync is disabled under node --permission";

// removeTree's two bounds, the same as native's: an entry
// whose canonical path is 4096 bytes or longer, named at its directory, and
// a directory more than 128 deep, counting the target. Native holds one
// descriptor per directory it is inside, and has its path in 4096 bytes;
// node needs neither bound, and keeps them so a tree removes on both
// targets or on neither. Only native holds a descriptor per level, so only
// native runs out of them under a low limit ("too many open files").
const $msgTreeLong = "an entry's path is 4096 bytes or longer";
const $msgTreeDeep = "the tree is more than 128 directories deep";
const $msgTreeFiles = "too many open files";
// A pinned removeTree's target that is not the file it names, as
// native's `notSameText` (runtime/io.lsc).
const $msgTreeNotSame = "not the expected file: its device or inode differs";
// Node on macOS has no way to change a directory's mode without
// following a name (`$fsTreeOwnerWritable`).
const $msgTreeWritableMac =
  "`writable: true` can't change a folder's mode on node on macOS: use a native build";
// The /proc route of `$fsTreeOwnerWritable` with no /proc, as
// native's `noProcModeText` (runtime/io.lsc).
const $msgTreeNoProc = "can't change the folder's mode without fchmodat2 or /proc";
// Where `$fsTreeOwnerWritable` finds its descriptor's inode. A `let`, so
// that tests/node_fs.rs's `writable_hook`, in a built script's own copy,
// can point it at a path no host has, as native's LSC_TEST_NO_PROC does.
let $fsTreeProcFd = "/proc/self/fd/";
const $treeDepth = 128;
const $treePathBytes = 4096;

// An `IoError` of `message`, of `kind` when given, else its message's
// (`$ioKindOf`).
function $ioErrorText(message, kind) {
  return $ioFailure(message, kind);
}

// S1-01: the error of a failed call's error `code`, `$fsCodeText`'s
// message; "RACE", a directory a narrowed walk found changed, is that
// narrowing's refusal, of kind "sandbox".
function $fsCodeError(code) {
  return $ioErrorText($fsCodeText(code), code === "RACE" ? "sandbox" : undefined);
}

// fs.readText's, fs.writeText's and fs.writeBytes' kind for the error
// `code`, which their message, "file I/O failed", does not name: native's
// runtime/io.lsc `kindCode`.
function $fsTextKind(code) {
  if (code === "ENOENT" || code === "ENOTDIR") return "notFound";
  if (code === "EEXIST") return "exists";
  if (code === "EPERM" || code === "EACCES") return "permission";
  if (code === "EISDIR") return "isDir";
  if (code === "ELOOP") return "isLink";
  return "other";
}

// Their failure with no narrowing to refuse: "file I/O failed", of the
// kind of the error in `op.fsErr`; an empty path is "notFound", as native
// has it.
function $fsTextFailed(op, path) {
  if (path === "") return $ioErrorText($msgFileFailed, "notFound");
  return $ioErrorText($msgFileFailed, op.fsErr === null ? "other" : $fsTextKind($fsCode(op.fsErr)));
}

// Whether the open error `e` is Linux's EAGAIN (EWOULDBLOCK), which
// open(2) documents only for an O_NONBLOCK open of a regular file under
// another process's conflicting lease (fcntl F_SETLEASE); a FUSE file
// system's own EAGAIN is named a lease too. This change leaves macOS error
// handling unchanged.
function $fsLeaseRefused(e) {
  return !$fsDarwin && e !== null && $fsCode(e) === "EAGAIN";
}

// `$fsTextFailed` after `$fsOpenChecked`'s open failed: under a narrowing
// that open is O_NONBLOCK, so a lease fails it at once (`$msgFileLease`),
// where native's open waits for the holder (docs/file-handle.md,
// "Opening", item 4.3).
function $fsTextOpenFailed(op, path) {
  if ($fsLeaseRefused(op.fsErr)) return $ioErrorText($msgFileLease, "other");
  return $fsTextFailed(op, path);
}

// `fs.removeTree`'s error: the message, and the path of the
// entry whose removal stopped the walk (not the tree's root).
function $treeError(message, path) {
  const o = new $Struct("TreeError");
  o.message = message;
  o.path = path;
  return $ObjectFreeze(o);
}

// removeTree's message for a failed call's error code, as native's
// `treeFailNumbered`: EMFILE and ENFILE have their own, and any other code
// no kind names is named, as `$fsCodeText` names it.
function $fsTreeCodeText(code) {
  if (code === "EMFILE" || code === "ENFILE") return $msgTreeFiles;
  return $fsCodeText(code);
}

// Native's `io_file_error`: the message for a failed call's error code.
// "RACE" is this runtime's own: a walk found a directory changed. A code
// with no kind is named, as native's `failNumbered` names it.
function $fsCodeText(code) {
  return $fsKindText(code) ?? $fsNamedFailure(code);
}

// The message of a code that has a kind, or null.
function $fsKindText(code) {
  if (code === "ENOENT" || code === "ENOTDIR") return $msgNotFound;
  if (code === "EEXIST") return $msgExists;
  if (code === "EISDIR") return $msgIsDir;
  if (code === "EPERM" || code === "EACCES" || code === "RACE") return $msgDenied;
  return null;
}

// Native's `failNumbered`: "I/O failed:
// invalid argument (EINVAL)", words first, the form and words of
// `$ioKindTexts` (`js.lsc`, `jsIoErrorTables`), so a code that table has a
// row for gets that row's kind; a code with no words reads "I/O failed:
// errno <n>", its number from node's own table, as native's does.
// `$errnoWords` is emitted right after this file from
// compiler/lsc/io_kinds.lsc (`ioErrnoWords`, via `js.lsc`'s
// `jsErrnoWordsTable`) so native and JS share one authoritative source.
function $fsNamedFailure(code) {
  if (code.length > 6 && $cut(code, 0, 6) === "ERRNO_") return $errnoNumberText(-$cut(code, 6, code.length));
  // `$noErrno` and `$eilseq`'s "UTF8" are no errnos: with no words and no
  // number they read bare, as the runtime's own refusals.
  const words = $errnoWords[code];
  if (words !== undefined) return "I/O failed: " + words + " (" + code + ")";
  const number = $fsOsConstantsImport.errno[code];
  return typeof number === "number" ? "I/O failed: errno " + number : $msgFailed;
}

function $fsCode(e) {
  const c = $errorCode(e);
  if (typeof c !== "string") return $noErrno;
  // A code node has no words or constant for ("UNKNOWN", or a name node's
  // table lacks, as macOS's "Unknown system error -102") keeps libuv's
  // own `errno` as "ERRNO_<n>", which `$fsNamedFailure` names through
  // node's own table (`$errnoNumberText`) as native's `namedText` does.
  // No code comparison here names
  // that form.
  if ($errnoWords[c] === undefined && typeof $fsOsConstantsImport.errno[c] !== "number") {
    const v = $platformErrno(e);
    if (v !== undefined) return "ERRNO_" + -v;
  }
  return c;
}

// ---------------------------------------------------------------------
// Roots and narrowings.
// ---------------------------------------------------------------------

let $capFs = null;
let $fsCanRead = false;
let $fsCanWrite = false;

// Called by `$grantRoots` for `fs`, `fs.read` and `fs.write`.
function $grantFs(name) {
  if ($capFs === null) $capFs = $capMake("fs");
  if (name === "fs" || name === "fs.read") $fsCanRead = true;
  if (name === "fs" || name === "fs.write") $fsCanWrite = true;
}

// `main`'s fs root, for the entry's call of `main`.
function $fsRoot() {
  return $grant($capFs, "fs") === null ? null : $capFs;
}

class $FsStamp extends $Stamp {
  #s;
  constructor(o, s) {
    super(o);
    this.#s = s;
  }
  static state(h) {
    return h.#s;
  }
  static is(h) {
    return typeof h === "object" && h !== null && #s in h;
  }
}

function $FsUnder(parent, prefix) {
  this.fsParent = parent;
  this.fsPrefix = prefix;
}
$FsUnder.prototype = $NoProto;

// `f[fs.under(prefix)](...)`: a narrowing of `parent`, a root or another
// narrowing. Its root is resolved once,
// here, as the call makes it, with `$fsNarrowingPath`'s rules, and the
// handle is stamped with that real path (`$fsPin`); each operation
// compares with it and never resolves the prefix again (`$fsAllowed`), as
// native's link holds the pinned path (runtime/io.lsc, `narrowingPin`).
// So a link swapped in at the prefix, or anywhere on its path, after the
// call cannot move the narrowing. A prefix that does not resolve here is
// stamped with `""`, which every operation refuses (`$fsPathOk`).
function $fsUnder(parent, prefix) {
  $fsChain(parent, false, false);
  if (typeof prefix !== "string") throw new $ErrorCtor("internal error: an `fs.under` prefix is not a string");
  return $handle($FsStamp, new $FsUnder(parent, $fsPin(prefix)));
}

// The real path `$fsUnder` stamps for `prefix`, or `""` where it does not
// resolve: `$fsNarrowingPath`, run to its end at once (`$fsStepNow`).
function $fsPin(prefix) {
  if (!$fsPathOk(prefix)) return "";
  const op = new $FsOp(null, null);
  const real = $fsStepNow($fsNarrowingPath(op, prefix));
  return typeof real === "string" && $fsPathOk(real) ? real : "";
}

// Runs the runtime generator `gen` to its end at once, each step it yields
// run the same way, as `$fsDrive` runs its steps. Every step of the
// checks is synchronous (item 2 above); a host request would need a
// callback, and throws.
function $fsStepNow(gen) {
  const below = new $FsFrames();
  let depth = 0;
  let input = undefined;
  for (;;) {
    const r = $apply($genNext, gen, [input]);
    input = undefined;
    if (r.done) {
      if (depth === 0) return r.value;
      depth -= 1;
      gen = below[depth];
      below[depth] = undefined;
      input = r.value;
      continue;
    }
    if (typeof r.value === "function") throw new $ErrorCtor("internal error: a narrowing's check made a host request");
    below[depth] = gen;
    depth += 1;
    gen = r.value;
  }
}

// The prefixes of `c`'s chain, innermost first. `c` must be a narrowing
// chain that ends at `main`'s root, and the root must allow the operation
// (the checker guarantees both; this is defense in depth). `fs`, `fs.read`
// and `fs.write` are one runtime root, so `read` and `write` only check
// what `main` was granted: that a function given `fs.read` never writes
// is enforced by the checker alone.
function $fsChain(c, read, write) {
  const prefixes = new $Array(0);
  let n = 0;
  for (;;) {
    if ($FsStamp.is(c)) {
      const s = $FsStamp.state(c);
      $listSet(prefixes, n, s.fsPrefix);
      n += 1;
      c = s.fsParent;
      continue;
    }
    $grant(c, "fs");
    if (c !== $capFs) throw new $ErrorCtor("internal error: not the `fs` root");
    break;
  }
  if ((read && !$fsCanRead) || (write && !$fsCanWrite)) {
    throw new $ErrorCtor("internal error: `main` does not hold this `fs` operation");
  }
  return prefixes;
}

// ---------------------------------------------------------------------
// Paths, as strings. A LightScript `String` is valid Unicode, and node
// passes a path to the host as its UTF-8 bytes, so a byte comparison of two
// paths is a comparison of their code units.
// ---------------------------------------------------------------------

function $utf8Bytes(s) {
  return $byteLength($teEncode(s));
}

// Native's `lsc.path_cstr` and `io_cstr`: 1 to 4,095 bytes, no NUL.
function $fsPathOk(s) {
  const n = s.length;
  if (n === 0) return false;
  for (let i = 0; i < n; i++) if ($codePointAt(s, i) === 0) return false;
  return $utf8Bytes(s) < 4096;
}

function $fsLastSlash(s) {
  for (let i = s.length - 1; i >= 0; i--) if ($codePointAt(s, i) === 47) return i;
  return -1;
}

// `p` as an absolute path, or `null` when it is relative and the starting
// directory is gone.
function $fsAbs(p) {
  if ($codePointAt(p, 0) === 47) return p;
  if ($cwd0 === null) return null;
  return $cwd0 === "/" ? "/" + p : $cwd0 + "/" + p;
}

function $fsJoin(dir, name) {
  return dir === "/" ? "/" + name : dir + "/" + name;
}

// Native's `lsc.path_under` and `io_file_under`: whole components, so
// `/tmp/a` never covers `/tmp/ab`, and `/` covers everything.
function $fsUnderPath(path, prefix) {
  const n = prefix.length;
  if (path.length < n || $cut(path, 0, n) !== prefix) return false;
  return n === 1 || path.length === n || $codePointAt(path, n) === 47;
}

// ---------------------------------------------------------------------
// The driver. An operation is a runtime generator. It yields:
// 1. a host request: a function that takes a callback and calls one
//    captured `fs` function with it; the callback's error and value are in
//    `fsErr` and `fsVal` when the generator resumes;
// 2. another runtime generator: a step, run to its end; its result is the
//    value of the `yield`. No `yield*`, which would look up
//    `Symbol.iterator`.
// Only the captured `%GeneratorPrototype%.next` is called.
// ---------------------------------------------------------------------

function $FsFrames() {}
$FsFrames.prototype = $NoProto;

function $FsOp(task, gen) {
  this.fsTask = task;
  this.fsGen = gen;
  this.fsBelow = null;
  this.fsDepth = 1;
  this.fsErr = null;
  this.fsVal = undefined;
  this.fsStarting = true;
  this.fsDone = false;
  this.fsCode = null;
  // S1-01: "sandbox" when `fsCode`'s message is a narrowing's refusal.
  this.fsKind = undefined;
  this.fsIn = undefined;
  // The descriptor a write operation opened (`$fsOpenForWriteAt`).
  this.fsFd = -1;
  // S1-01: the path the call names, which its `IoError` carries, or null.
  this.fsPath = null;
  // S1-12: a timed operation's timer, or null; `fsCut` once its deadline
  // finished it, so a host callback that answers later is dropped; and the
  // socket a timed connect has in progress, or null.
  this.fsTimer = null;
  this.fsCut = false;
  this.fsSock = null;
  // S1-12, ruling 3: a timed connect's name lookup, 1 while it runs and 2
  // once the deadline gave up on it (jsgen-runtime-net.js, `$netAbandoned`).
  this.fsLookup = 0;
  // A timed `net.unix`'s timer to try a full queue again, or null
  // (jsgen-runtime-net.js, `$netUnixOp`).
  this.fsRetry = null;
}
$FsOp.prototype = $NoProto;

function $fsDrive(op) {
  for (;;) {
    if ($dead) return;
    const input = op.fsIn;
    op.fsIn = undefined;
    const r = $apply($genNext, op.fsGen, [input]);
    if (r.done) {
      if (op.fsDepth > 1) {
        op.fsDepth -= 1;
        op.fsGen = op.fsBelow[op.fsDepth - 1];
        op.fsBelow[op.fsDepth - 1] = undefined;
        op.fsIn = r.value;
        continue;
      }
      $fsFinish(op, op.fsPath === null ? r.value : $ioPathed(r.value, op.fsPath));
      return;
    }
    const req = r.value;
    if (typeof req !== "function") {
      // A step: its own generator, above this one.
      if (op.fsBelow === null) op.fsBelow = new $FsFrames();
      op.fsBelow[op.fsDepth - 1] = op.fsGen;
      op.fsGen = req;
      op.fsDepth += 1;
      continue;
    }
    let inCall = true;
    let early = false;
    const done = (err, value) => {
      if ($dead || op.fsCut) return;
      op.fsErr = err === undefined ? null : err;
      op.fsVal = value;
      if (inCall) early = true;
      else $fsDrive(op);
    };
    try {
      req(done);
    } catch (e) {
      op.fsErr = e;
      op.fsVal = undefined;
      early = true;
    }
    inCall = false;
    if (!early) return;
  }
}

// The operation has its result.
function $fsFinish(op, value) {
  const t = op.fsTask;
  if (op.fsTimer !== null) {
    $timeoutStop(op.fsTimer);
    op.fsTimer = null;
  }
  $hostEnd(t, true);
  t.input = value;
  if (op.fsStarting) {
    op.fsDone = true;
    return;
  }
  $hostWake(t);
}

// `realpath(p)` into `op`, with `p` made absolute: `fsVal` is the real path
// when it is valid UTF-8, else `fsErr` (`ENOENT` for an absolute path that
// cannot be made, `$eilseq` ("UTF8", no errno) for a non-UTF-8 real path,
// so no lossy decode ever names another directory, or `realpath`'s own error). It is
// synchronous and by name (`realpathSync.native`), as native's checks are:
// it makes no `req`, so a setter on `Object.prototype.oncomplete` cannot
// forge the answer that decides authority. Every check that
// gates an `fs.under` narrowing runs this way, like the walk, never on a
// host callback.
function $fsRealpathNow(op, p) {
  const abs = $fsAbs(p);
  if (abs === null) {
    op.fsErr = $enoent;
    op.fsVal = undefined;
    return;
  }
  let real;
  try {
    real = $fsRealpathSync(abs, $fsAsBuffer);
  } catch (e) {
    op.fsErr = e;
    op.fsVal = undefined;
    return;
  }
  const s = $utf8Decode(real, $byteLength(real), true);
  if (s === null) {
    op.fsErr = $eilseq;
    op.fsVal = undefined;
  } else {
    op.fsErr = null;
    op.fsVal = s;
  }
}

// `lstat(p)` into `op`, synchronous and by name for the same reason:
// `fsVal` the stat record (`$statOf`, own fields only), or
// `fsErr` the error. Only the authority checks (`$fsGrantedParent`,
// `$fsFilePath`, `$fsNarrowingPath`) use it; the walk
// already uses `$fsLstatSync` directly.
function $fsLstatNow(op, p) {
  try {
    op.fsVal = $fsLstatSync(p, $fsBigStats);
    op.fsErr = null;
  } catch (e) {
    op.fsErr = e;
    op.fsVal = undefined;
  }
}

// ---------------------------------------------------------------------
// Steps.
// ---------------------------------------------------------------------

// Each prefix of `prefixes` is a narrowing's real path, pinned when the
// narrowing was made (`$fsUnder`), and must be a valid path that covers
// `canonical`; it is never resolved again here, so `""`, a prefix that did
// not resolve when it was made, refuses. The result is the walk's root
// (`$fsWalkRoot`): the outermost prefix's real path, or its parent where
// the operation is on that prefix's own path and that path is no
// directory; `""` when there is no narrowing, or `null` when one fails.
// The real paths are left in `fsVal`'s list, innermost first.
function* $fsAllowed(op, prefixes, canonical, roots) {
  let outer = "";
  const n = prefixes.length;
  for (let i = 0; i < n; i++) {
    const real = prefixes[i];
    if (!$fsPathOk(real)) return null;
    if (!$fsUnderPath(canonical, real)) return null;
    if (roots !== null) $listSet(roots, i, real);
    const root = $fsWalkRoot(real, canonical);
    if (outer === "" || root.length < outer.length) outer = root;
    op.fsErr = null;
    op.fsVal = real;
  }
  return outer;
}

// Where the walk under the narrowing whose real path is `real` starts
// for an operation on `canonical` (`$fsConfined`, which enters each
// directory from it): `real` itself, or its parent when the operation is
// on the narrowing's own path and that path is no directory (a file, or
// not made yet), which the walk then acts on by its last name, with
// `O_NOFOLLOW`, as native's `parentOf` does. A directory narrowing stays
// its own root, so a grant of that directory alone under node's
// permission model still reaches it (tests/node_fs.rs,
// `fs_under_runs_under_a_narrow_permission_grant_of_real_paths`). The
// directory is decided by an open (`$fsIsDirectoryOpen`), never `lstat`'s
// fields, which a setter on `Object.prototype` can forge.
// The walk enters its root with `chdir`, which needs search permission, so
// a directory this process may not search (mode 0o000 or 0o600) is acted on
// from its parent by name too, as native always does: an operation on the
// narrowed folder itself, as `fs.info` or the `chmod` that unlocks it, needs
// no permission on it (tests/fs_under_pin.rs).
function $fsWalkRoot(real, canonical) {
  if (canonical !== real || ($fsIsDirectoryOpen(real) && $fsSearchable(real))) return real;
  const slash = $fsLastSlash(real);
  return slash <= 0 ? "/" : $cut(real, 0, slash);
}

// Whether `real`, a real path with no link on it, is a directory, as
// native's `narrowingPath` decides it: `fstatat` without following a link,
// which needs no permission on the directory itself, only search on the
// folders above it. So a link to a directory one may search but not read
// (mode 0o111), or not even search, still resolves to it, as natively
// (tests/fs_under_pin.rs). The answer is never
// taken from `lstat`'s fields, which a setter on `Object.prototype` can
// forge (tests/node_fs.rs):
// 1. On Linux, an `O_PATH | O_DIRECTORY | O_NOFOLLOW` open, which reads
//    nothing and so needs no permission on `real`, and fails on a link or
//    anything but a directory.
// 2. Elsewhere (macOS), node has no O_PATH or O_SEARCH, so an
//    `O_RDONLY | O_DIRECTORY | O_NOFOLLOW` open, which needs read
//    permission, and where it fails, libc's `realpath` of `real` + "/.",
//    which needs only search permission: it fails unless `real` is a
//    directory, and it gives back `real` itself only when no link was
//    followed to reach it. A directory one may neither read nor search
//    still answers no there, the one case where node keeps the link where
//    native resolves it.
// A check that fails for any reason, a full descriptor table included,
// answers no, which keeps a narrowing to the link itself.
function $fsIsDirectoryOpen(real) {
  if ($fsDirectoryOpens(real, $fsLinux ? $O_PATH : $O_RDONLY)) return true;
  if ($fsLinux) return false;
  const probe = { __proto__: null, fsErr: null, fsVal: undefined };
  $fsRealpathNow(probe, real === "/" ? "/." : real + "/.");
  return probe.fsErr === null && probe.fsVal === real;
}

// Whether this process may search `real` (`access` with X_OK), which
// `chdir` into it needs. Its answer is a throw or none, never an object
// whose fields a setter could forge.
function $fsSearchable(real) {
  try {
    $fsAccessSyncImport($fsName(real), $X_OK);
  } catch (e) {
    return false;
  }
  return true;
}

// Whether an `O_DIRECTORY | O_NOFOLLOW` open of `real` with `mode`'s
// access flag succeeds; the descriptor is closed at once.
function $fsDirectoryOpens(real, mode) {
  let fd;
  try {
    fd = $fsOpenSync(real, mode | $O_DIRECTORY | $O_NOFOLLOW, 0);
  } catch (e) {
    return false;
  }
  try {
    $fsCloseSync(fd);
  } catch (e) {
    // The descriptor is ours and open; nothing else can be done.
  }
  return true;
}

// A narrowing's real path, as native's `narrowingPath`, which `$fsPin`
// takes once as the narrowing is made: realpath's; a
// link to a file, or a dangling one, at its last name kept as it is; or,
// where only its last name is missing, as a file not written yet
// (`fs.write.under(path)` before its first write), its parent's real path
// and that name (`$fsCanonicalCreate`), where lstat finds nothing. A
// missing parent refuses. A link planted at the name after the check is
// never followed: each write opens it with `O_NOFOLLOW`. `null` refuses.
function* $fsNarrowingPath(op, prefix) {
  // A link at the narrowing's last name, to anything but a directory, is
  // the narrowing itself, not its target, as native's `narrowingPath`,
  // decided on realpath's own answer: where it is not the parent's real
  // path and the last name (`$fsFilePath`), the last name led elsewhere,
  // and its target is kept only when it is a directory.
  $fsRealpathNow(op, prefix);
  if (op.fsErr === null && typeof op.fsVal === "string") {
    const real = op.fsVal;
    if ($codePointAt(prefix, prefix.length - 1) === 47) return real;
    const kept = yield $fsFilePath(op, prefix);
    if (kept === null) return null;
    if (kept === real) return real;
    return $fsIsDirectoryOpen(real) ? real : kept;
  }
  if (op.fsErr === null || $fsCode(op.fsErr) !== "ENOENT") return null;
  const named = yield $fsCanonicalCreate(op, prefix);
  if (named === null) return null;
  $fsLstatNow(op, named);
  if (op.fsErr === null || $fsCode(op.fsErr) !== "ENOENT") return null;
  op.fsErr = null;
  return named;
}

// Native's `lsc.canonical_path` with `create`: the real path of an
// existing file, else the real path of its parent and its last name.
function* $fsCanonicalCreate(op, input) {
  $fsRealpathNow(op, input);
  if (op.fsErr === null && typeof op.fsVal === "string") return op.fsVal;
  const slash = $fsLastSlash(input);
  let base;
  let name;
  if (slash === 0) {
    base = "/";
    name = $cut(input, 1, input.length);
  } else {
    const parent = slash < 0 ? "." : $cut(input, 0, slash);
    name = slash < 0 ? input : $cut(input, slash + 1, input.length);
    $fsRealpathNow(op, parent);
    if (op.fsErr !== null || typeof op.fsVal !== "string") return null;
    base = op.fsVal;
  }
  if (name === "" || name === "." || name === "..") return null;
  const total = $utf8Bytes(base) + (base === "/" ? 0 : 1) + $utf8Bytes(name);
  if (total >= 4096) return null;
  return $fsJoin(base, name);
}

// Node's permission model refused the `realpath` of the parent of `s`
// (`ERR_ACCESS_DENIED`, left in `fsErr`): a narrow grant covers `s` but not
// its parent, as `list(jail)` under `--allow-fs-read=<jail>`. The model
// checks the path it is given, and `realpath` of a granted path needs no
// access to its ancestors. So when the last component of `s` is not a
// symbolic link (`lstat`), the parent's real path is the directory part of
// the real path of `s`. The result is `null`, with the refusal kept, when
// it is a link or either call fails. The check and the walk that follow
// are unchanged: a link swapped in between only moves the checked path,
// which must still lie under each prefix, and the walk verifies each
// directory of it.
function* $fsGrantedParent(op, s) {
  const denied = op.fsErr;
  const abs = $fsAbs(s);
  if (abs === null) return null;
  $fsLstatNow(op, abs);
  if (op.fsErr !== null || (op.fsVal.mode & 0o170000n) === 0o120000n) {
    op.fsErr = denied;
    return null;
  }
  $fsRealpathNow(op, abs);
  if (op.fsErr !== null || typeof op.fsVal !== "string") {
    op.fsErr = denied;
    return null;
  }
  const real = op.fsVal;
  const up = $fsLastSlash(real);
  return up <= 0 ? "/" : $cut(real, 0, up);
}

// Native's `io_file_path`: trailing slashes go, the parent is resolved and
// the last name is not; a last `.` or `..` applies to the resolved parent.
// `null`, with the error code in `fsCode`, when it fails.
function* $fsFilePath(op, input) {
  let end = input.length;
  while (end > 1 && $codePointAt(input, end - 1) === 47) end -= 1;
  const s = end === input.length ? input : $cut(input, 0, end);
  if (s === "/") return "/";
  const nameAt = $fsLastSlash(s) + 1;
  const name = $cut(s, nameAt, s.length);
  const parent = nameAt === 0 ? "." : nameAt === 1 ? "/" : $cut(s, 0, nameAt - 1);
  $fsRealpathNow(op, parent);
  if (op.fsErr !== null && $errorCode(op.fsErr) === "ERR_ACCESS_DENIED" && name !== "." && name !== "..") {
    const up = yield $fsGrantedParent(op, s);
    if (up !== null) {
      op.fsErr = null;
      op.fsVal = up;
    }
  }
  if (op.fsErr !== null || typeof op.fsVal !== "string") {
    op.fsCode = op.fsErr === null ? $noErrno : $fsCode(op.fsErr);
    return null;
  }
  const out = op.fsVal;
  if (name === "." || name === "..") {
    $fsLstatNow(op, out);
    if (op.fsErr !== null) {
      op.fsCode = $fsCode(op.fsErr);
      return null;
    }
    if ((op.fsVal.mode & 0o170000n) !== 0o040000n) {
      op.fsCode = "ENOTDIR";
      return null;
    }
    if (name === ".") return out;
    const up = $fsLastSlash(out);
    return up <= 0 ? "/" : $cut(out, 0, up);
  }
  const total = $utf8Bytes(out) + (out === "/" ? 0 : 1) + $utf8Bytes(name);
  if (total >= 4096) {
    op.fsCode = "EINVAL";
    return null;
  }
  return $fsJoin(out, name);
}

// S1-01: native's `failsInside` (runtime/io.lsc): whether `input`, which
// did not resolve, fails inside each narrowing of `prefixes`: its longest
// prefix that resolves lies under each, and the name after that prefix
// does not exist (`lstat` gives ENOENT or ENOTDIR). Then the failure is
// the system's, as with no narrowing: a missing file is "notFound". Else
// it stays the narrowing's refusal, so the answer tells nothing of what
// lies outside one. `fsErr`, `fsVal` and `fsCode` are kept as they were.
// S1-03: when the failed resolve found a name missing (ENOENT or
// ENOTDIR), a name after the prefix that is there and resolves now was
// made after it (another process making the same tree): the walk starts
// again from the whole path, at most 16 times, and the whole path
// resolving now fails inside when it resolves under each, as native's
// does. After any other failure such a name stays the narrowing's
// refusal. (Native also refuses any other failure outright; here the
// failure's code can be one an earlier step left, so that is not done.)
function* $fsFailsInside(op, prefixes, input) {
  const err = op.fsErr;
  const val = op.fsVal;
  const code = op.fsCode;
  const failed = err !== null && err !== undefined ? $fsCode(err) : code;
  const again = failed === "ENOENT" || failed === "ENOTDIR";
  const inside = yield $fsInsidePrefix(op, prefixes, input, again);
  op.fsErr = err;
  op.fsVal = val;
  op.fsCode = code;
  return inside;
}

function* $fsInsidePrefix(op, prefixes, input, again) {
  let whole = input.length;
  while (whole > 1 && $codePointAt(input, whole - 1) === 47) whole -= 1;
  const full = whole === input.length ? input : $cut(input, 0, whole);
  for (let round = 0; round < 16; round++) {
    let s = full;
    for (;;) {
      let end = s.length;
      while (end > 1 && $codePointAt(s, end - 1) === 47) end -= 1;
      if (end !== s.length) s = $cut(s, 0, end);
      const nameAt = $fsLastSlash(s) + 1;
      if (nameAt === s.length) return false;
      const parent = nameAt === 0 ? "." : nameAt === 1 ? "/" : $cut(s, 0, nameAt - 1);
      $fsRealpathNow(op, parent);
      if (op.fsErr === null && typeof op.fsVal === "string") {
        const real = op.fsVal;
        const outer = yield $fsAllowed(op, prefixes, real, null);
        if (outer === null) return false;
        const named = $fsJoin(real, $cut(s, nameAt, s.length));
        $fsLstatNow(op, named);
        if (op.fsErr !== null) {
          const code = $fsCode(op.fsErr);
          return code === "ENOENT" || code === "ENOTDIR";
        }
        if (!again) return false;
        // `s` as given, its prefix not resolved, so the kernel counts the
        // prefix's links and the name's together, as native's `failsInside`
        // does.
        $fsRealpathNow(op, s);
        if (op.fsErr !== null || typeof op.fsVal !== "string") return false;
        if (s === full) return (yield $fsAllowed(op, prefixes, op.fsVal, null)) !== null;
        break;
      }
      const code = op.fsErr === null ? $noErrno : $fsCode(op.fsErr);
      if ((code !== "ENOENT" && code !== "ENOTDIR") || nameAt <= 1) return false;
      s = parent;
    }
  }
  return false;
}

// Native's `io_file_authorized`: the checked path of a directory operation,
// or `null` with the error's message in `fsCode`. A path whose parent does
// not resolve inside each narrowing fails as with none (S1-01).
function* $fsAuthorized(op, prefixes, path, roots) {
  const capped = prefixes.length > 0;
  op.fsKind = capped ? "sandbox" : undefined;
  if (!$fsPathOk(path)) {
    op.fsCode = capped ? $msgDenied : $msgFailed;
    // An empty path names no file: "I/O failed", of kind "notFound", as
    // native's (S1-01).
    if (!capped && path === "") op.fsKind = "notFound";
    return null;
  }
  const canonical = yield $fsFilePath(op, path);
  if (canonical === null) {
    if (capped && !(yield $fsFailsInside(op, prefixes, path))) {
      op.fsCode = $msgDenied;
      return null;
    }
    op.fsKind = undefined;
    op.fsCode = $fsCodeText(op.fsCode);
    return null;
  }
  const outer = yield $fsAllowed(op, prefixes, canonical, roots);
  if (outer === null) {
    op.fsCode = $msgDenied;
    return null;
  }
  op.fsKind = undefined;
  op.fsCode = outer;
  return canonical;
}

// ---------------------------------------------------------------------
// The walk (item 3 at the top). Synchronous from the first `chdir` to the
// last, so the process is never inside a narrowing across an event-loop
// turn.
// ---------------------------------------------------------------------

function $fsChdirTo(dir) {
  $apply($chdirFn, process, [dir]);
}

// Back to the starting directory. If that fails, the process stops at
// once, without waiting for standard output: it must never run on, not even
// for a callback, with its directory inside a narrowing.
function $fsLeave() {
  try {
    $fsChdirTo($cwd0);
  } catch (e) {
    $dead = true;
    $failed = true;
    try {
      $stderrWriteSync("lsc: runtime error on the node target: cannot return to the starting directory\n");
    } finally {
      $killSelf();
    }
    throw new $ErrorCtor("cannot return to the starting directory");
  }
}

// Whether the process's directory is `dir`, a real path, by libc's
// `realpath` of ".": a string from the kernel's names, never a stats
// object, whose fields a setter on `Object.prototype` can write.
// A directory swapped for a link after `$fsAllowed`'s
// check is followed by `chdir`; this sees where it led.
function $fsIsHere(dir) {
  let real;
  try {
    real = $fsRealpathSync(".", $fsAsBuffer);
  } catch (e) {
    return false;
  }
  return $utf8Decode(real, $byteLength(real), true) === dir;
}

// Enters `root`, then each directory of `target` below it. The result is
// the name of `target` relative to the directory entered, `.` for the root
// itself, or `null` with the error code in `op.fsCode` ("RACE" when a
// directory changed). Call it only inside `$fsConfined`.
function $fsEnter(op, root, target) {
  try {
    $fsChdirTo(root);
  } catch (e) {
    op.fsCode = $fsCode(e);
    return null;
  }
  if (!$fsIsHere(root)) {
    op.fsCode = "RACE";
    return null;
  }
  const skip = root === "/" ? 1 : root.length + 1;
  if (target.length <= skip) return ".";
  const rest = $cut(target, skip, target.length);
  const comps = new $Array(0);
  let count = 0;
  let from = 0;
  const n = rest.length;
  for (let i = 0; i <= n; i++) {
    if (i === n || $codePointAt(rest, i) === 47) {
      if (i > from) {
        $listSet(comps, count, $cut(rest, from, i));
        count += 1;
      }
      from = i + 1;
    }
  }
  if (count === 0) return ".";
  let expected = root;
  for (let i = 0; i < count - 1; i++) {
    const comp = comps[i];
    expected = expected === "/" ? "/" + comp : expected + "/" + comp;
    let st;
    try {
      st = $fsLstatSync(comp, $fsBigStats);
    } catch (e) {
      op.fsCode = $fsCode(e);
      return null;
    }
    const kind = st.mode & 0o170000n;
    if (kind === 0o120000n) {
      op.fsCode = "RACE";
      return null;
    }
    if (kind !== 0o040000n) {
      op.fsCode = "ENOTDIR";
      return null;
    }
    let here;
    try {
      $fsChdirTo(comp);
      here = $fsStatSync(".", $fsBigStats);
    } catch (e) {
      op.fsCode = $fsCode(e);
      return null;
    }
    if (here.dev !== st.dev || here.ino !== st.ino || !$fsIsHere(expected)) {
      op.fsCode = "RACE";
      return null;
    }
  }
  return comps[count - 1];
}

// Runs `act(name)` (synchronous) on `target` through a walk from `root`,
// and returns its result, or `onWalk(code)` when the walk fails. The
// process is back in its starting directory before this returns.
function $fsConfined(op, root, target, act, onWalk) {
  if ($cwd0 === null) return onWalk("RACE");
  let result;
  try {
    const name = $fsEnter(op, root, target);
    result = name === null ? onWalk(op.fsCode) : act(name);
  } finally {
    $fsLeave();
  }
  return result;
}

// ---------------------------------------------------------------------
// Text.
// ---------------------------------------------------------------------

// `$utf8Decode` and `$utf8Lossy`, the hand decoder of names and text,
// live in jsgen-runtime-bytes.js (S1-02), which a library build has too.

// A fresh buffer that node may read from or write into, with `u8`'s first
// `n` bytes.
function $fsBufferOf(u8, n) {
  const buffer = new $ArrayBufferCtor(n);
  const to = new $Uint8ArrayCtor(buffer);
  for (let i = 0; i < n; i++) to[i] = u8[i];
  return buffer;
}

// ---------------------------------------------------------------------
// The operations.
// ---------------------------------------------------------------------

// Opens `canonical`, which the checks passed, with `flags`. On the root
// `fs` (`outer` is `""`) the open is a callback on the path, as native's.
// Under a narrowing it is a synchronous open inside a walk, with
// `O_NONBLOCK`, so it never waits (a FIFO would), and only a regular file
// is kept. The descriptor is in `fsVal`, or the error in `fsErr`; `fsCode`
// is "RACE" when the walk refused, and "NOTREG" for a file that is not
// regular, with `fsErr` EISDIR for a directory, whose kind is native's
// "isDir" (S1-01), else ENOENT.
function* $fsOpenChecked(op, outer, canonical, flags, mode) {
  op.fsCode = null;
  if (outer === "") {
    yield (cb) => $fsOpen(canonical, flags, mode, cb);
    return null;
  }
  op.fsErr = null;
  op.fsVal = undefined;
  $fsConfined(
    op,
    outer,
    canonical,
    (name) => {
      let fd;
      try {
        fd = $fsOpenSync(name, flags | $O_NONBLOCK, mode);
      } catch (e) {
        op.fsErr = e;
        return null;
      }
      let type = 0n;
      try {
        type = $fsFstatSync(fd, $fsBigStats).mode & 0o170000n;
      } catch (e) {
        type = 0n;
      }
      if (type !== 0o100000n) {
        try {
          $fsCloseSync(fd);
        } catch (e) {
          // The descriptor is ours and open; nothing else can be done.
        }
        op.fsCode = "NOTREG";
        op.fsErr = type === 0o040000n ? $eisdir : $enoent;
        return null;
      }
      op.fsVal = fd;
      return null;
    },
    (code) => {
      op.fsCode = code === "RACE" ? "RACE" : null;
      op.fsErr = $enoent;
      return null;
    },
  );
  return null;
}

// `fs.readText(path)` (strict) and, with `lossy`, `fs.readTextLossy(path)`
// (S1-02): the file's bytes, then the text native's codegen makes of them
// (`$utf8Text`, `$utf8Lossy`): strict text that is not UTF-8 is an
// `IoError` of kind "invalidData", which `$ioPathed` names the path of.
function* $fsReadTextOp(op, c, path, lossy) {
  const prefixes = $fsChain(c, true, false);
  const capped = prefixes.length > 0;
  if (!$fsPathOk(path)) return capped ? $ioSandbox() : $fsTextFailed(op, path);
  $fsRealpathNow(op, path);
  if (op.fsErr !== null || typeof op.fsVal !== "string") {
    const inside = !capped || (yield $fsFailsInside(op, prefixes, path));
    return inside ? $fsTextFailed(op, path) : $ioSandbox();
  }
  const canonical = op.fsVal;
  const outer = yield $fsAllowed(op, prefixes, canonical, null);
  if (outer === null) return $ioSandbox();
  yield $fsOpenChecked(op, outer, canonical, $O_RDONLY | $O_NOFOLLOW, 0o666);
  if (op.fsCode === "RACE") return $ioSandbox();
  if (op.fsErr !== null) return $fsTextOpenFailed(op, path);
  const fd = op.fsVal;
  let data = new $Uint8ArrayCtor(0);
  let total = 0;
  let ok = true;
  // The failed read's kind: its error's (a directory's EISDIR), or
  // "tooLarge" past the largest String.
  let kind = "other";
  for (;;) {
    const chunk = new $ArrayBufferCtor(65536);
    yield (cb) => $fsRead(fd, new $ioDataView(chunk), 0, 65536, null, cb);
    if (op.fsErr !== null) {
      ok = false;
      kind = $fsTextKind($fsCode(op.fsErr));
      break;
    }
    const count = op.fsVal;
    if (typeof count !== "number" || count <= 0) break;
    if (total + count > 2147483647) {
      ok = false;
      kind = "tooLarge";
      break;
    }
    if (total + count > $byteLength(data)) {
      const grown = new $Uint8ArrayCtor(total + count > 2 * total ? total + count : 2 * total);
      for (let i = 0; i < total; i++) grown[i] = data[i];
      data = grown;
    }
    const bytes = new $Uint8ArrayCtor(chunk);
    for (let i = 0; i < count; i++) data[total + i] = bytes[i];
    total += count;
  }
  yield (cb) => $fsClose(fd, cb);
  if (!ok || op.fsErr !== null) return $ioErrorText($msgFileFailed, kind);
  return lossy ? $utf8Lossy(data, total) : $utf8Text(data, total);
}

function* $fsWriteTextOp(op, c, path, text) {
  const prefixes = $fsChain(c, false, true);
  const capped = prefixes.length > 0;
  if (!$fsPathOk(path)) return capped ? $ioSandbox() : $fsTextFailed(op, path);
  const canonical = yield $fsCanonicalCreate(op, path);
  if (canonical === null) {
    const inside = !capped || (yield $fsFailsInside(op, prefixes, path));
    return inside ? $fsTextFailed(op, path) : $ioSandbox();
  }
  const outer = yield $fsAllowed(op, prefixes, canonical, null);
  if (outer === null) return $ioSandbox();
  yield $fsOpenChecked(op, outer, canonical, $O_WRONLY | $O_CREAT | $O_TRUNC | $O_NOFOLLOW, 0o666);
  if (op.fsCode === "RACE") return $ioSandbox();
  if (op.fsErr !== null) {
    return capped && $fsCode(op.fsErr) === "ELOOP" ? $ioSandbox() : $fsTextOpenFailed(op, path);
  }
  const fd = op.fsVal;
  const u8 = $teEncode(text);
  const n = $byteLength(u8);
  const buffer = $fsBufferOf(u8, n);
  let offset = 0;
  let ok = true;
  while (offset < n) {
    const at = offset;
    yield (cb) => $fsWrite(fd, new $ioDataView(buffer), at, n - at, null, cb);
    if (op.fsErr !== null || typeof op.fsVal !== "number" || op.fsVal <= 0) {
      ok = false;
      break;
    }
    offset += op.fsVal;
  }
  yield (cb) => $fsClose(fd, cb);
  if (!ok || op.fsErr !== null) return $ioErrorText($msgFileFailed);
  return null;
}

// A directory operation's last step, on `canonical` (checked): on the root
// `fs`, the step generator `step(canonical)` with callbacks; under a
// narrowing, the synchronous `act(name)` inside a walk. `onWalk(code)` is
// the result when the walk fails.
function* $fsActChecked(op, outer, canonical, step, act, onWalk) {
  if (outer === "") return yield step(canonical);
  return $fsConfined(op, outer, canonical, act, onWalk);
}

function $fsWalkError(code) {
  return $fsCodeError(code);
}

// `list` on a file: native's `opendir` gives `ENOTDIR`, and so does the
// walk, which enters the file as a directory.
function $fsListWalkError(code) {
  return $ioErrorText(code === "ENOTDIR" ? $msgNotDir : $fsCodeText(code));
}

// A synchronous call's error as native's message.
function $fsSyncError(e) {
  return $fsCodeError($fsCode(e));
}

function* $fsMakeDirOp(op, c, path, mode) {
  const prefixes = $fsChain(c, false, true);
  const m = $big(mode);
  if (m < 0n || m > 0o777n) return $ioErrorText($msgMode);
  const canonical = yield $fsAuthorized(op, prefixes, path, null);
  if (canonical === null) return $ioErrorText(op.fsCode, op.fsKind);
  const bits = $Number(m);
  return yield $fsActChecked(
    op,
    op.fsCode,
    canonical,
    (name) => $fsMakeDirAt(op, name, bits),
    (name) => $fsMakeDirSync(name, bits),
    $fsWalkError,
  );
}

// `mkdir`, then the exact mode on the new directory itself, never through
// a link that replaced it: it is created readable by its owner, opened
// with `O_NOFOLLOW`, and its descriptor gets the mode. The process's umask
// is never changed, since other tasks can create files at the same time.
// Under node's permission model, which disables `fchmod`, the directory is
// created with the mode itself, and `lstat` (which never follows a link)
// must show a directory with exactly that mode. If the umask removed a bit,
// the new directory is removed again (`rmdir` never follows a link either)
// and the call is "permission denied", of kind "permission": node's
// permission model refused the mode, not a narrowing. The mode is never set by name, which
// would follow a link swapped in for the directory.
function $fsMadeExact(st, bits) {
  return (st.mode & 0o170000n) === 0o040000n && $Number(st.mode & 0o777n) === bits;
}

function* $fsMakeDirAt(op, name, bits) {
  if ($permissionModel) {
    yield (cb) => $fsMkdir(name, bits, cb);
    if (op.fsErr !== null) return $fsCodeError($fsCode(op.fsErr));
    yield (cb) => $fsLstat(name, $fsBigStats, cb);
    if (op.fsErr === null && $fsMadeExact(op.fsVal, bits)) return null;
    yield (cb) => $fsRmdir(name, cb);
    return $ioErrorText($msgDenied, "permission");
  }
  yield (cb) => $fsMkdir(name, 0o700, cb);
  if (op.fsErr !== null) return $fsCodeError($fsCode(op.fsErr));
  yield (cb) => $fsOpen(name, $O_RDONLY | $O_DIRECTORY | $O_NOFOLLOW, 0, cb);
  if (op.fsErr !== null) return $fsCodeError($fsCode(op.fsErr));
  const fd = op.fsVal;
  yield (cb) => $fsFchmod(fd, bits, cb);
  const err = op.fsErr;
  yield (cb) => $fsClose(fd, cb);
  if (err !== null) return $fsCodeError($fsCode(err));
  return null;
}

function $fsMakeDirSync(name, bits) {
  if ($permissionModel) {
    try {
      $fsMkdirSync(name, bits);
    } catch (e) {
      return $fsSyncError(e);
    }
    try {
      if ($fsMadeExact($fsLstatSync(name, $fsBigStats), bits)) return null;
    } catch (e) {
      // Not examined: removed below, as a directory with another mode is.
    }
    try {
      $fsRmdirSync(name);
    } catch (e) {
      // A link or a changed directory is left alone.
    }
    return $ioErrorText($msgDenied, "permission");
  }
  let fd;
  try {
    $fsMkdirSync(name, 0o700);
    fd = $fsOpenSync(name, $O_RDONLY | $O_DIRECTORY | $O_NOFOLLOW, 0);
  } catch (e) {
    return $fsSyncError(e);
  }
  let result = null;
  try {
    $fsFchmodSync(fd, bits);
  } catch (e) {
    result = $fsSyncError(e);
  }
  try {
    $fsCloseSync(fd);
  } catch (e) {
    // The descriptor is ours and open; nothing else can be done.
  }
  return result;
}

// S1-03: `fs.makeDirs(path, mode:)`, native's `lsc_fs_make_dirs`: the
// directory and each missing parent, as `mkdir -p` does. Each level is
// `makeDir`'s, checked under each narrowing with its parent resolved, then
// made: with `mode:` exactly (`$fsMakeDirAt`), without it with 0o777 less
// the umask (`mkdir -p` would also add u+wx to the parents). A level
// whose parent is missing sends the walk up a name, one made or found
// sends it down a name. A directory already at a level, or a link that
// leads to one inside each narrowing (`$fsIsDirectory`), is kept as it
// is; anything else is "already exists" at the path itself and "not a
// directory" at a parent. A directory removed under the walk sends it up
// again, so it takes at most 4,096 steps.
function* $fsMkdirAt(op, name) {
  yield (cb) => $fsMkdir(name, 0o777, cb);
  return op.fsErr === null ? null : $fsCodeError($fsCode(op.fsErr));
}

function $fsMkdirIn(name) {
  try {
    $fsMkdirSync(name, 0o777);
  } catch (e) {
    return $fsSyncError(e);
  }
  return null;
}

// Whether the checked path `canonical` is a directory, or a link that
// leads to one inside each narrowing of `prefixes`, so the answer tells
// nothing of what lies outside one. By name and synchronous, as the other
// checks are (`$fsLstatNow`, `$fsRealpathNow`).
function* $fsIsDirectory(op, prefixes, canonical) {
  $fsLstatNow(op, canonical);
  if (op.fsErr !== null) return false;
  const kind = op.fsVal.mode & 0o170000n;
  if (kind !== 0o120000n) return kind === 0o040000n;
  $fsRealpathNow(op, canonical);
  if (op.fsErr !== null || typeof op.fsVal !== "string") return false;
  const real = op.fsVal;
  if ((yield $fsAllowed(op, prefixes, real, null)) === null) return false;
  try {
    return ($fsStatSync(real, $fsBigStats).mode & 0o170000n) === 0o040000n;
  } catch (e) {
    return false;
  }
}

// One level of `makeDirs`, `level`: 0 made, 1 a directory there already,
// 2 something else there, 3 its parent missing, or the error.
function* $fsMakeLevel(op, prefixes, level, bits) {
  const canonical = yield $fsAuthorized(op, prefixes, level, null);
  if (canonical === null) {
    return op.fsKind === undefined && op.fsCode === $msgNotFound ? 3 : $ioErrorText(op.fsCode, op.fsKind);
  }
  const made = yield $fsActChecked(
    op,
    op.fsCode,
    canonical,
    (name) => (bits < 0 ? $fsMkdirAt(op, name) : $fsMakeDirAt(op, name, bits)),
    (name) => (bits < 0 ? $fsMkdirIn(name) : $fsMakeDirSync(name, bits)),
    $fsWalkError,
  );
  if (made === null) return 0;
  if (made.message === $msgExists) return (yield $fsIsDirectory(op, prefixes, canonical)) ? 1 : 2;
  if (made.message === $msgNotFound) return 3;
  return made;
}

function* $fsMakeDirsOp(op, c, path, mode) {
  const prefixes = $fsChain(c, false, true);
  const bits = $fsModeBits(mode);
  if (bits === null) return $ioErrorText($msgMode);
  let length = path.length;
  while (length > 1 && $codePointAt(path, length - 1) === 47) length -= 1;
  const s = length === path.length ? path : $cut(path, 0, length);
  let end = length;
  for (let step = 0; step < 4096; step++) {
    const got = yield $fsMakeLevel(op, prefixes, end === length ? s : $cut(s, 0, end), bits);
    if (typeof got !== "number") return got;
    if (got === 2) return $ioErrorText(end === length ? $msgExists : $msgNotDir);
    if (got === 3) {
      // Up: the parent's end, before the slashes that end it.
      let up = end;
      while (up > 0 && $codePointAt(s, up - 1) !== 47) up -= 1;
      while (up > 1 && $codePointAt(s, up - 1) === 47) up -= 1;
      if (up === 0 || (up === 1 && $codePointAt(s, 0) === 47)) return $ioErrorText($msgNotFound);
      end = up;
      continue;
    }
    if (end === length) return null;
    // Down: the next name.
    while (end < length && $codePointAt(s, end) === 47) end += 1;
    while (end < length && $codePointAt(s, end) !== 47) end += 1;
  }
  return $ioErrorText($msgNotFound);
}

function* $fsRemoveAt(op, name) {
  yield (cb) => $fsLstat(name, $fsBigStats, cb);
  if (op.fsErr !== null) return $fsCodeError($fsCode(op.fsErr));
  if ((op.fsVal.mode & 0o170000n) === 0o040000n) return $ioErrorText($msgIsDir);
  yield (cb) => $fsUnlink(name, cb);
  if (op.fsErr !== null) return $fsCodeError($fsCode(op.fsErr));
  return null;
}

function $fsRemoveSync(name) {
  try {
    if (($fsLstatSync(name, $fsBigStats).mode & 0o170000n) === 0o040000n) return $ioErrorText($msgIsDir);
    $fsUnlinkSync(name);
  } catch (e) {
    return $fsSyncError(e);
  }
  return null;
}

function* $fsRemoveOp(op, c, path) {
  const prefixes = $fsChain(c, false, true);
  const canonical = yield $fsAuthorized(op, prefixes, path, null);
  if (canonical === null) return $ioErrorText(op.fsCode, op.fsKind);
  return yield $fsActChecked(
    op,
    op.fsCode,
    canonical,
    (name) => $fsRemoveAt(op, name),
    $fsRemoveSync,
    $fsWalkError,
  );
}

// Whole seconds from a bigint nanosecond count, rounded toward minus
// infinity, as `st_mtime` is for a time before 1970.
function $fsSeconds(ns) {
  const seconds = ns / 1000000000n;
  return ns < 0n && seconds * 1000000000n !== ns ? seconds - 1n : seconds;
}

// `FileInfo`, from an `lstat` that does not follow a last link. Every
// `int` field is a bigint, as `size` and `modified` are: a field read
// renders as `bigint` (`Ctx::safe_for`), so a `number` `mode` threw
// "Cannot mix BigInt" at `info.mode / 512`.
// `fs.info`'s `device` and `inode` are `int`, which is signed 64-bit on every
// target. Native stores `st_dev`/`st_ino` through a `(long)` cast, so a value
// at or above 2**63 reads negative; node's bigint from a `{ bigint: true }`
// stat does not wrap, so it is reinterpreted the same way here, as native's
// cast does. Two
// paths on one target still compare equal or unequal correctly either way.
function $signed64(v) {
  return $apply($bigIntAsIntN, $BigInt, [64, v]);
}
function $fileInfo(st) {
  const type = st.mode & 0o170000n;
  const kind =
    type === 0o100000n ? "file" : type === 0o040000n ? "dir" : type === 0o120000n ? "link" : type === 0o140000n ? "socket" : type === 0o010000n ? "pipe" : "other";
  const o = new $Struct("FileInfo");
  o.kind = kind;
  o.mode = st.mode & 0o7777n;
  o.mine = $Number(st.uid) === $euid;
  o.size = st.size;
  // Task 1973: st_mtime, whole seconds, rounded down as native's is.
  o.modified = $fsSeconds(st.mtimeNs);
  // Task 4128: st_dev and st_ino, a file's identity on its device, as
  // signed 64-bit `int`s, matching native's `(long)` cast.
  o.device = $signed64(st.dev);
  o.inode = $signed64(st.ino);
  // Whether the owner is root (st_uid 0).
  o.rootOwned = $Number(st.uid) === 0;
  // S2-01: st_mtim in nanoseconds, clamped to `int`'s range, as native's
  // io_stat_mtime_ns saturates it.
  o.modifiedNs = $fsClampNs(st.mtimeNs);
  // The same time in whole milliseconds, rounded down, as native divides `modifiedNs`.
  o.modifiedMs = $fsFloorDiv(o.modifiedNs, 1000000n);
  // The owner and group ids, the count of names and st_ctim in
  // nanoseconds, clamped as `modifiedNs` is (docs/file-handle.md, "Held
  // identity").
  o.uid = st.uid;
  o.gid = st.gid;
  o.links = st.nlink;
  o.changedNs = $fsClampNs(st.ctimeNs);
  // st_blocks times 512, or null (native's `allocatedOf`).
  o.allocatedBytes = $fsAllocated(st.blocks);
  return $ObjectFreeze(o);
}

// `FileInfo.allocatedBytes` from node's `blocks`, st_blocks: times 512
// where it is a whole number of 0 or more, as a bigint from a
// `{ bigint: true }` stat or a `number`, as native's `allocatedOf`; null
// where node gives none (undefined), one that is not
// finite or whole, a negative one, or one whose bytes would pass an
// int's range (above 2**54 - 1 blocks).
function $fsAllocated(blocks) {
  let b = blocks;
  if (typeof b === "number") {
    if (!(b >= 0 && b <= 9007199254740991 && $MathTrunc(b) === b)) return null;
    b = $BigInt(b);
  }
  if (typeof b !== "bigint" || b < 0n || b > 18014398509481983n) return null;
  return b * 512n;
}

// `n / d` rounded down, for a positive `d`.
function $fsFloorDiv(n, d) {
  const q = n / d;
  return n < 0n && q * d !== n ? q - 1n : q;
}

function $fsClampNs(ns) {
  if (ns > 9223372036854775807n) return 9223372036854775807n;
  if (ns < -9223372036854775808n) return -9223372036854775808n;
  return ns;
}

function* $fsInfoAt(op, name) {
  yield (cb) => $fsLstat(name, $fsBigStats, cb);
  if (op.fsErr !== null) return $fsCodeError($fsCode(op.fsErr));
  return $fileInfo(op.fsVal);
}

function $fsInfoSync(name) {
  try {
    return $fileInfo($fsLstatSync(name, $fsBigStats));
  } catch (e) {
    return $fsSyncError(e);
  }
}

// `fs.info(path)`, and with `follow` true (S2-01) the file a link at
// `path` leads to, as native's: the checked path resolved whole, then
// checked under each narrowing again, as `fs.readText`'s is, and its
// `lstat`, which a path with no link left reads as `stat` would.
function* $fsInfoOp(op, c, path, follow) {
  const prefixes = $fsChain(c, true, false);
  let canonical = yield $fsAuthorized(op, prefixes, path, null);
  if (canonical === null) return $ioErrorText(op.fsCode, op.fsKind);
  let outer = op.fsCode;
  if (follow === true) {
    $fsRealpathNow(op, canonical);
    if (op.fsErr !== null || typeof op.fsVal !== "string") {
      const err = op.fsErr;
      const magic = yield $fsInfoPathless(op, prefixes, canonical);
      const failed = $fsWalkFailure(magic);
      if (magic !== undefined && !failed) return magic;
      const inside = prefixes.length === 0 || (yield $fsFailsInside(op, prefixes, path));
      const code = failed ? magic.code : err === null ? $noErrno : $fsCode(err);
      return inside ? $fsCodeError(code) : $ioSandbox();
    }
    canonical = op.fsVal;
    outer = yield $fsAllowed(op, prefixes, canonical, null);
    if (outer === null) return $ioSandbox();
  }
  return yield $fsActChecked(op, outer, canonical, (name) => $fsInfoAt(op, name), $fsInfoSync, $fsWalkError);
}

// Native's `statPathless` (runtime/io.lsc). `realpath` fails on a
// /proc link whose text is no path (`net:[4026531992]` in
// /proc/<pid>/ns, `pipe:[N]` in /proc/<pid>/fd), and on any path whose
// links lead to one (/dev/stdout, a link to /proc/self/fd/1, on a pipe),
// so `follow: true` there is the object the kernel resolves it to, as
// native's `resolve`, which keeps such a link last, gives it. The path is
// walked name by name (`$fsPathlessTarget`), every name of it by lstat
// unless Node's permission model refuses one: then only from a granted
// prefix that has no link on it (`$fsGrantedPrefix`), so no link or link
// text is ever skipped. Where it reaches a pathless link, that is the one
// native's `resolve` reaches, and it fails where `resolve` fails on the
// way, for a name that is no directory with more to follow (ENOTDIR,
// `/proc/self/ns/net/x` included), too many links (ELOOP) or a name too
// long (ENAMETOOLONG); where it ends anywhere else (a missing or unreadable
// name, or a refused one with no such prefix), the answer is `realpath`'s
// error. At a pathless /proc
// link, that final path is checked under each narrowing, then opened
// O_PATH: a descriptor of the object, whose own /proc/self/fd link is
// read again and must still be no path before the `fstat` of that
// descriptor (a link pointed at a file with a path since is ELOOP, never
// stated through). One of the walk's failures (`$fsWalkFailure`), for the
// caller to answer with its code, and `undefined` where the walk ends
// anywhere else, for the caller's usual answer. Linux only: macOS has no
// /proc.
function* $fsInfoPathless(op, prefixes, canonical) {
  if (!$fsLinux) return undefined;
  const real = $fsPathlessTarget(canonical);
  if (real === null) return undefined;
  if (typeof real !== "string") return real;
  const outer = yield $fsAllowed(op, prefixes, real, null);
  if (outer === null) return $ioSandbox();
  let fd;
  try {
    fd = $fsOpenSync(real, $O_PATH, 0);
  } catch (e) {
    return $fsSyncError(e);
  }
  let result;
  try {
    result = $fsPathlessLink("/proc/self/fd/" + fd) ? $fileInfo($fsFstatSync(fd, $fsBigStats)) : $fsCodeError("ELOOP");
  } catch (e) {
    result = $fsSyncError(e);
  }
  try {
    $fsCloseSync(fd);
  } catch (e) {
    // The descriptor is ours and open; nothing else can be done.
  }
  return result;
}

// Whether `path`, under /proc, is a link whose text is no path: not
// empty, not from the root, with a `:` (runtime/io.lsc, `pathless`).
function $fsPathlessLink(path) {
  if (!$fsUnderPath(path, "/proc")) return false;
  const text = $fsLinkText(path);
  if (text === null || text.length === 0 || $codePointAt(text, 0) === 47) return false;
  for (let i = 0; i < text.length; i++) {
    if ($codePointAt(text, i) === 58) return true;
  }
  return false;
}

// runtime/io.lsc's `resolve` walk of the absolute `path`, name by name
// with lstat: `.` dropped, `..` taking off the name before it, and a link
// replaced by its text and what followed its name (from the root for a
// text from the root, else from the link's directory). Every link counts,
// those met in directories on the way and the last pathless one too, and
// the 41st fails, as there. Its answer where the walk ends at a pathless
// /proc link (`$fsPathlessLink`) with nothing after it: that path. Where
// `resolve` fails on the way, the same failure (`$fsWalkFailure`): a name
// that is no directory, or a pathless link, with more to follow
// (`$fsNotDir`); the 41st link (`$fsLinkLoop`); a path, a name added to
// the walked part or a link's text with what followed it of 4,096 UTF-8
// bytes or more (`$fsNameLong`). null where it ends anywhere else: no such
// link, a missing or unreadable name, or a path not from the root, each
// of which `realpath`'s own error answers.
//
// Node's permission model checks each path it is given, and a narrow grant
// (`--allow-fs-read=/proc/<pid>/ns`) covers no ancestor of it, so the
// lstat of `/proc` is refused (`ERR_ACCESS_DENIED`) though the granted
// path is not. There the walk goes on at the shortest longer prefix of the
// path it is walking that the model grants and that is its own real path
// (`$fsGrantedPrefix`), which no link lies on, so the names it passes over
// are directories that add no link to the count and no link text; that
// prefix's last name is then walked as any other, by lstat, the directory
// check included. A granted prefix that a link leads through (its real
// path differs) is not used: the walk ends there (null).
const $fsLinkLoop = $ObjectFreeze({ __proto__: null, code: "ELOOP" });
const $fsNotDir = $ObjectFreeze({ __proto__: null, code: "ENOTDIR" });
const $fsNameLong = $ObjectFreeze({ __proto__: null, code: "ENAMETOOLONG" });

function $fsWalkFailure(v) {
  return v === $fsLinkLoop || v === $fsNotDir || v === $fsNameLong;
}

function $fsPathlessTarget(path) {
  if (path.length === 0 || $codePointAt(path, 0) !== 47) return null;
  if ($utf8Bytes(path) >= 4096) return $fsNameLong;
  let rest = path;
  let out = "";
  let links = 0;
  let at = 0;
  while (at < rest.length) {
    if ($codePointAt(rest, at) === 47) {
      at++;
      continue;
    }
    let end = at;
    while (end < rest.length && $codePointAt(rest, end) !== 47) end++;
    const name = $cut(rest, at, end);
    if (name === ".") {
      at = end;
      continue;
    }
    if (name === "..") {
      out = $cut(out, 0, $fsLastSlash(out) < 0 ? 0 : $fsLastSlash(out));
      at = end;
      continue;
    }
    const dir = out;
    out = out + "/" + name;
    if ($utf8Bytes(out) >= 4096) return $fsNameLong;
    let kind;
    try {
      kind = $fsLstatSync(out, $fsBigStats).mode & 0o170000n;
    } catch (e) {
      if ($errorCode(e) !== "ERR_ACCESS_DENIED") return null;
      const granted = $fsGrantedPrefix(out, rest, end);
      if (granted === null) return null;
      out = granted.dir;
      at = granted.at;
      continue;
    }
    if (kind !== 0o120000n) {
      // A name with anything after it, a "/" included, is a directory.
      if (end < rest.length && kind !== 0o040000n) return $fsNotDir;
      at = end;
      continue;
    }
    links++;
    if (links > 40) return $fsLinkLoop;
    if ($fsPathlessLink(out)) return end < rest.length ? $fsNotDir : out;
    const text = $fsLinkText(out);
    if (text === null) return null;
    const tail = $cut(rest, end, rest.length);
    if ($utf8Bytes(text) + $utf8Bytes(tail) >= 4096) return $fsNameLong;
    rest = text + tail;
    out = text.length > 0 && $codePointAt(text, 0) === 47 ? "" : dir;
    at = 0;
  }
  return null;
}

// The walk's way past a refused lstat of `out`, the walked part, whose
// last name ends at `at` in `rest`: `out` with each next name of `rest`
// added in turn, until one such prefix is granted and `realpath` gives it
// back unchanged, its own real path, with no link on it. `{ dir, at }`,
// that prefix without its last name and where in `rest` that name starts,
// for the walk to lstat it as any other; or null where none is, a `.` or
// `..` comes first, the prefix reaches 4,096 bytes, or `realpath` fails
// otherwise or gives another path (a link lies on the prefix).
function $fsGrantedPrefix(out, rest, at) {
  let prefix = out;
  let from = at;
  for (;;) {
    let next = from;
    while (next < rest.length && $codePointAt(rest, next) === 47) next++;
    if (next >= rest.length) return null;
    let end = next;
    while (end < rest.length && $codePointAt(rest, end) !== 47) end++;
    const name = $cut(rest, next, end);
    if (name === "." || name === "..") return null;
    const dir = prefix;
    prefix = prefix + "/" + name;
    if ($utf8Bytes(prefix) >= 4096) return null;
    let real;
    try {
      real = $fsRealpathSync(prefix, $fsAsBuffer);
    } catch (e) {
      if ($errorCode(e) !== "ERR_ACCESS_DENIED") return null;
      real = null;
    }
    if (real !== null) {
      const s = $utf8Decode(real, $byteLength(real), true);
      return s === prefix ? { __proto__: null, dir, at: next } : null;
    }
    from = end;
  }
}

// The text of the link at `path`, or null where it is no link, cannot be
// read or is not UTF-8.
function $fsLinkText(path) {
  try {
    const bytes = $fsReadlinkSync(path, $fsAsBuffer);
    return $utf8Decode(bytes, $byteLength(bytes), true);
  } catch (e) {
    return null;
  }
}

// `fs.diskStats(path)`, which only
// carried/fs_disk.lsc calls, as native's `lsc_fs_disk_stats`: the path
// resolved whole and checked under each narrowing again, as `fs.info(path,
// follow: true)`'s is, then `statfs` of what it names. Its Bytes are the
// five words native writes (`$fsDiskBytes`).
function* $fsDiskStatsOp(op, c, path) {
  const prefixes = $fsChain(c, true, false);
  const canonical = yield $fsAuthorized(op, prefixes, path, null);
  if (canonical === null) return $ioErrorText(op.fsCode, op.fsKind);
  $fsRealpathNow(op, canonical);
  if (op.fsErr !== null || typeof op.fsVal !== "string") {
    const err = op.fsErr;
    const inside = prefixes.length === 0 || (yield $fsFailsInside(op, prefixes, path));
    return inside ? $fsCodeError(err === null ? $noErrno : $fsCode(err)) : $ioSandbox();
  }
  const resolved = op.fsVal;
  const outer = yield $fsAllowed(op, prefixes, resolved, null);
  if (outer === null) return $ioSandbox();
  return yield $fsActChecked(
    op,
    outer,
    resolved,
    (name) => $fsDiskStatsAt(op, name),
    (name) => $fsDiskStatsSync(name, resolved),
    $fsWalkError,
  );
}

function* $fsDiskStatsAt(op, name) {
  yield (cb) => $fsStatfs(name, $fsBigStats, cb);
  if (op.fsErr !== null) return $fsCodeError($fsCode(op.fsErr));
  return $fsDiskBytes(op.fsVal);
}

// Under a narrowing, in the walk's last directory: `statfs` follows a
// link, so it reads the file this walk opened, never `name` again. The
// open never follows a link: with O_PATH it opens one itself, and the
// real-path check below makes a link swapped in after the check a
// `SandboxError`, as native's. On Linux `statfs` of
// /proc/self/fd/<fd> reads the file system of what the descriptor holds.
// The open is O_PATH, as native's (runtime/io.lsc, `diskReadsParent`'s
// caller): it reads nothing, so it never waits for a FIFO and breaks no
// other process's lease. With O_NOFOLLOW, O_PATH opens a link
// itself rather than failing with ELOOP, so what the descriptor holds is
// checked by libc's `realpath` of /proc/self/fd/<fd>, a string from the
// kernel's names (as `$fsIsChecked` reads it, inline here), never by a
// stats object, whose `mode` a setter on `Object.prototype` can write:
// for a link swapped in at the last name it is the link's
// target, not `checked`, the resolved path, and the call is a
// `SandboxError`, as is any error of the realpath but one: under node's
// permission model without a read grant on /proc/self/fd, the refusal
// (`ERR_ACCESS_DENIED`) is `I/O failed`, as it always was, since no
// narrowing refused anything.
// Node has no `fstatfs`, so elsewhere (macOS) a narrowed call is
// `unsupported` rather than read by a name that could change
// (`$fsLinux`, with `$O_PATH`, above).
function $fsDiskStatsSync(name, checked) {
  if (!$fsLinux) return $ioErrorText($msgDiskSpaceNarrowed, "unsupported");
  let fd;
  try {
    fd = $fsOpenSync(name, $O_PATH | $O_NOFOLLOW, 0);
  } catch (e) {
    return $fsCode(e) === "ELOOP" ? $ioSandbox() : $fsSyncError(e);
  }
  let result;
  let real = null;
  try {
    real = $fsRealpathSync("/proc/self/fd/" + fd, $fsAsBuffer);
  } catch (e) {
    // Node's permission model refusing /proc/self/fd is no narrowing's
    // refusal: the call is `I/O failed`, as it always was, and still fails
    // closed. Any other error, a forged code included, is the narrowing's.
    result = $errorCode(e) === "ERR_ACCESS_DENIED" ? $fsSyncError(e) : $ioSandbox();
  }
  if (real !== null) {
    try {
      if ($utf8Decode(real, $byteLength(real), true) !== checked) {
        result = $ioSandbox();
      } else {
        result = $fsDiskBytes($fsStatfsSync("/proc/self/fd/" + fd, $fsBigStats));
      }
    } catch (e) {
      result = $fsSyncError(e);
    }
  }
  try {
    $fsCloseSync(fd);
  } catch (e) {
    // The descriptor is ours and open; nothing else can be done.
  }
  return result;
}
const $msgDiskSpaceNarrowed =
  "fs.diskSpace under an fs.under narrowing needs Linux on node, which has no fstatfs: build natively";

// The five words of `fs.diskStats`: the total, free and available bytes,
// each blocks times the block size, saturated at the largest `int`; then
// the inodes and the free inodes, each -1 where the file system counts
// none (both 0), as native's `diskStatsCall` writes them.
function $fsDiskBytes(st) {
  const most = 9223372036854775807n;
  const bytes = (blocks) => (blocks * st.bsize > most ? most : blocks * st.bsize);
  const count = (n) => (n > most ? most : n);
  const none = st.files === 0n && st.ffree === 0n;
  const buf = $bytesBuffer(40, 40);
  const u8 = buf.u8;
  $fsPutWord(u8, 0, bytes(st.blocks));
  $fsPutWord(u8, 8, bytes(st.bfree));
  $fsPutWord(u8, 16, bytes(st.bavail));
  $fsPutWord(u8, 24, none ? -1n : count(st.files));
  $fsPutWord(u8, 32, none ? -1n : count(st.ffree));
  return $bytesMake(buf, 40);
}

// `fs.exists(path)`: `fs.info`'s `lstat`,
// so a last link is not followed. `false` only for an IoError of kind
// "notFound" (ENOENT, a path missing inside `fs.under`) or "notDir"
// (ENOTDIR, a path under a file), told by the kind and never the message,
// as native's `exists_result`; every other IoError, "permission denied"
// among them, is the result as is. The empty path is "the path is empty",
// kind "notFound", so `false` too, as native's `call_unless_empty` makes it.
function* $fsExistsOp(op, c, path) {
  const info = yield path === "" ? $fsEmptyPath(op) : $fsInfoOp(op, c, path);
  if (!$isIoError(info)) return true;
  const member = $stampKindOf(info);
  return member === "NotFoundError" || member === "NotDirError" ? false : info;
}

function $fsRmdirError(e) {
  const code = $fsCode(e);
  if (code === "ENOTEMPTY" || code === "EEXIST") return $ioErrorText($msgNotEmpty);
  if (code === "ENOTDIR") return $ioErrorText($msgNotDir);
  return $fsCodeError(code);
}

function* $fsRemoveDirAt(op, name) {
  yield (cb) => $fsRmdir(name, cb);
  if (op.fsErr === null) return null;
  return $fsRmdirError(op.fsErr);
}

function $fsRemoveDirSync(name) {
  try {
    $fsRmdirSync(name);
  } catch (e) {
    return $fsRmdirError(e);
  }
  return null;
}

function* $fsRemoveDirOp(op, c, path) {
  const prefixes = $fsChain(c, false, true);
  const roots = new $Array(0);
  const canonical = yield $fsAuthorized(op, prefixes, path, roots);
  if (canonical === null) return $ioErrorText(op.fsCode, op.fsKind);
  const outer = op.fsCode;
  // The root of a narrowing is not the code's to remove.
  const n = roots.length;
  for (let i = 0; i < n; i++) if (roots[i] === canonical) return $ioSandbox();
  return yield $fsActChecked(
    op,
    outer,
    canonical,
    (name) => $fsRemoveDirAt(op, name),
    $fsRemoveDirSync,
    $fsWalkError,
  );
}

// The parent of a canonical (real) path. Every prefix of a real path is
// itself real, so the parent needs no further resolving.
function $fsParent(p) {
  if (p === "/") return "/";
  let i = p.length - 1;
  while (i > 0 && $codePointAt(p, i) !== 47) i -= 1;
  return i === 0 ? "/" : $cut(p, 0, i);
}

// `fs.removeTree`: remove `path` and, if it is a directory,
// its whole subtree. A link — at `path` or within — is removed, never
// followed. There is no rollback: the first entry whose removal fails stops
// the walk and is named (by its canonical path) in the `TreeError`.
//
// Native descends with `openat(O_NOFOLLOW|O_DIRECTORY)`, `fdopendir` and
// `unlinkat`, so a directory swapped for a link mid-walk is not followed.
// Node has no descriptor-relative calls, so it stands in with `chdir` guarded
// by a dev/ino check and `realpath(".")` (as `$fsEnter`), and acts on each
// entry by a name relative to the directory it entered. Off `--permission`
// the name is its raw bytes, with an own `href` so a poisoned `isURL` cannot
// read one; under the model, where a `Uint8Array` path is
// refused, it is the `./`-prefixed string `$fsName` forms, and a name that is
// not valid UTF-8 cannot be named at all (`$msgTreeNonUtf8`).
//
// With `pin`, `fs.removeTree(path, device: d, inode: i)`, the target
// must be the file `fs.info` gave as `d` and `i`: its `lstat` is compared
// first, a directory is entered only when the one `chdir` reached is it, and
// it is checked again by name just before its `rmdir`; else
// `$msgTreeNotSame`, and nothing put in its place is removed. Each directory
// under it is guarded as any removeTree's is.
//
// With `wr`, `writable: true`, a
// directory of the effective user's own that lacks any of 0o700 gets them
// before it is entered (`$fsTreeOwnerWritable`), and one on another device
// than the target's stops the walk, as native's `removeAt`. `wr.dev` holds
// the target's device once its `lstat` has read it.
function* $fsRemoveTreeOp(op, c, path, pin, wr) {
  const prefixes = $fsChain(c, false, true);
  const roots = new $Array(0);
  const canonical = yield $fsAuthorized(op, prefixes, path, roots);
  // Before the walk, the caller's own spelling names the failure (a missing
  // path is `not found`, as `fs.remove`); `op.fsCode` already holds the
  // message.
  if (canonical === null) return $treeError(op.fsCode, path);
  // The file system root is never removable: removeTree("/") — or "/.." — with
  // a capability that reaches it would otherwise walk the whole file system. A
  // link whose own canonical path is not "/" is unaffected: it is removed as a
  // link, never followed.
  if (canonical === "/") return $treeError($msgTreeRoot, canonical);
  const outer = op.fsCode;
  // The root of a narrowing is not the code's to remove.
  const n = roots.length;
  for (let i = 0; i < n; i++) if (roots[i] === canonical) return $treeError($msgDenied, canonical);
  // Enter the target's parent — the narrowing's walk for a narrowed capability,
  // a direct `chdir` to the parent's real path for the whole file system — and
  // remove the target from there.
  const root = outer === "" ? $fsParent(canonical) : outer;
  return $fsConfined(
    op,
    root,
    canonical,
    (leaf) => $fsRemoveTreeTop(op, leaf, canonical, pin, wr),
    (code) => $treeError($fsTreeCodeText(code), canonical),
  );
}

// The target, reached: `leaf` is its last component (a string) and the
// current directory is its parent.
function $fsRemoveTreeTop(op, leaf, canonical, pin, wr) {
  const b = $teEncode(leaf);
  return $fsRemoveTreeEntry(op, b, $byteLength(b), leaf, canonical, $fsParent(canonical), 0, pin, wr);
}

// Whether a bigint stat is the file of `pin`, `fs.info`'s `device` and
// `inode`, which are signed 64-bit (`$signed64`).
function $fsTreePinned(st, pin) {
  return $signed64(st.dev) === pin.dev && $signed64(st.ino) === pin.ino;
}

// Remove one entry, named by its bytes `b` (length `len`) relative to the
// current directory. `dir` is its name as a string (for `chdir` and the
// `--permission` path) or `null` when it is not valid UTF-8; `full` is its
// canonical path (for a `TreeError`); `parentFull` is the directory to be
// back in once it is gone; `depth` counts the directories the walk is inside;
// `pin` is the target's, or `null`, and always `null` below it;
// `wr` is a writable removal's, or `null`.
// Returns `null`, or the `TreeError` that stops the walk.
function $fsRemoveTreeEntry(op, b, len, dir, full, parentFull, depth, pin, wr) {
  let arg;
  if ($permissionModel) {
    if (dir === null) return $treeError($msgTreeNonUtf8, full);
    arg = "./" + dir;
  } else {
    $ObjectDefineProperty(b, "href", $fsHrefUndefined);
    arg = b;
  }
  let st;
  try {
    st = $statOf($fsLstatSyncImport(arg, $fsBigStats));
  } catch (e) {
    return $treeError($fsTreeCodeText($fsCode(e)), full);
  }
  if (pin !== null && !$fsTreePinned(st, pin)) return $treeError($msgTreeNotSame, full);
  if ((st.mode & 0o170000n) === 0o040000n) {
    if (depth === $treeDepth) return $treeError($msgTreeDeep, full);
    // A directory: node cannot `chdir` into a non-UTF-8 name, so it cannot be
    // entered to empty it (off the model native removes it by its bytes).
    if (dir === null) return $treeError($permissionModel ? $msgTreeNonUtf8 : $msgTreeDirBytes, full);
    if (wr !== null) {
      if (depth === 0) wr.dev = st.dev;
      else if (st.dev !== wr.dev) return $treeError($msgCrossDevice, full);
      if (st.uid === $BigInt($euid) && (st.mode & 0o700n) !== 0o700n) {
        const err = $fsTreeOwnerWritable(arg, st, full, depth, pin);
        if (err !== null) return err;
      }
    }
    return $fsRemoveTreeDir(op, arg, dir, st, full, parentFull, depth + 1, pin, wr);
  }
  // A file, link, socket, fifo or device: unlinked by name; a link is removed,
  // never followed.
  try {
    $fsUnlinkSyncImport(arg);
  } catch (e) {
    return $treeError($fsTreeCodeText($fsCode(e)), full);
  }
  return null;
}

// Enter directory `dir` (confirming it is the inode just stat'd, not a link
// swapped in), empty it, climb back to `parentFull`, and remove it. With
// `pin`, a mismatch is `$msgTreeNotSame`, and the name is checked
// again just before the `rmdir`.
function $fsRemoveTreeDir(op, arg, dir, st, full, parentFull, depth, pin, wr) {
  try {
    $fsChdirTo(dir);
  } catch (e) {
    return $treeError($fsTreeCodeText($fsCode(e)), full);
  }
  let here;
  try {
    here = $fsStatSync(".", $fsBigStats);
  } catch (e) {
    $fsTreeAscend(parentFull);
    return $treeError($fsTreeCodeText($fsCode(e)), full);
  }
  // The entry just entered must be the inode just stat'd, not one swapped in.
  // Both `dev`/`ino` come from this node process's own stats of the same
  // entry, so the comparison is within one target and needs no sign wrap
  // (unlike the values `fs.info` returns).
  if (here.dev !== st.dev || here.ino !== st.ino || !$fsIsHere(full)) {
    $fsTreeAscend(parentFull);
    return $treeError(pin !== null ? $msgTreeNotSame : $msgDenied, full);
  }
  const inner = $fsRemoveTreeInside(op, full, depth, wr);
  // Return to the parent before removing the now-empty directory; only a
  // confirmed return lets the walk go on.
  if (!$fsTreeAscend(parentFull)) return inner !== null ? inner : $treeError($msgDenied, full);
  if (inner !== null) return inner;
  if (pin !== null) {
    let again;
    try {
      again = $statOf($fsLstatSyncImport(arg, $fsBigStats));
    } catch (e) {
      return $treeError($fsTreeCodeText($fsCode(e)), full);
    }
    if (!$fsTreePinned(again, pin)) return $treeError($msgTreeNotSame, full);
  }
  try {
    $fsRmdirSyncImport(arg);
  } catch (e) {
    return $treeError($fsTreeCodeText($fsCode(e)), full);
  }
  return null;
}

// Remove every entry of the current directory (its canonical path `base`),
// stopping at the first failure.
function $fsRemoveTreeInside(op, base, depth, wr) {
  let raw;
  try {
    raw = $fsReaddirSync(".", $fsAsBuffer);
  } catch (e) {
    return $treeError($fsTreeCodeText($fsCode(e)), base);
  }
  const n = raw.length;
  for (let i = 0; i < n; i++) {
    const b = raw[i];
    const len = $byteLength(b);
    if ((len === 1 && b[0] === 46) || (len === 2 && b[0] === 46 && b[1] === 46)) continue;
    const dir = $utf8Decode(b, len, true);
    const full = base + "/" + (dir !== null ? dir : $utf8Lossy(b, len));
    if ($byteLength($teEncode(full)) >= $treePathBytes) return $treeError($msgTreeLong, base);
    const err = $fsRemoveTreeEntry(op, b, len, dir, full, base, depth, null, wr);
    if (err !== null) return err;
  }
  return null;
}

// Add 0o700 to the mode of directory `arg` in the current
// directory, which `st` stat'd without following, special bits kept, as
// native's `ownerWritableAt` does; `null`, or the `TreeError` at `full`.
// The change is made on a checked descriptor, never a name. On Linux an
// O_PATH open needs no permission on the directory itself and, with
// O_NOFOLLOW and O_DIRECTORY, opens no link; its `fstat` must be the
// directory `st` stat'd, still the effective user's (else permission
// denied, or not the expected file at the target, as native's); then
// `chmod` of /proc/self/fd/<n> changes the inode the descriptor holds, as
// native does before Linux 6.6. Node has no O_PATH on macOS, and its
// `lchmodSync` opens with O_WRONLY, which a directory refuses, so there a
// directory that needs the change stops the walk (`$msgTreeWritableMac`).
// Under node's `--permission`, a refused open or /proc stops it too, named.
function $fsTreeOwnerWritable(arg, st, full, depth, pin) {
  if (!$fsLinux) return $treeError($msgTreeWritableMac, full);
  const mode = $Number(st.mode & 0o7777n) | 0o700;
  let fd;
  try {
    fd = $fsOpenSyncImport(arg, $O_PATH | $O_NOFOLLOW | $O_DIRECTORY, 0);
  } catch (e) {
    return $treeError($fsTreeCodeText($fsCode(e)), full);
  }
  let err = null;
  try {
    const held = $fsFstatSync(fd, $fsBigStats);
    if (held.dev !== st.dev || held.ino !== st.ino || held.uid !== $BigInt($euid)) {
      // The pin's text only for a pinned call's target, as native's.
      err = $treeError(depth === 0 && pin !== null ? $msgTreeNotSame : $msgDenied, full);
    }
  } catch (e) {
    err = $treeError($fsTreeCodeText($fsCode(e)), full);
  }
  if (err === null) {
    try {
      $fsChmodSync($fsTreeProcFd + fd, mode);
    } catch (e) {
      // With no /proc, or none this process can reach, the walk stops
      // named, not `not found` at a directory that is there.
      const code = $fsCode(e);
      err = $treeError(code === "ENOENT" || code === "EACCES" ? $msgTreeNoProc : $fsTreeCodeText(code), full);
    }
  }
  try {
    $fsCloseSync(fd);
  } catch (e) {
    // The descriptor is ours and open; nothing else can be done.
  }
  return err;
}

// Climb from a directory just emptied back to `parentFull`, confirming the
// `..` arrived where it entered from (a parent swapped mid-walk is caught).
function $fsTreeAscend(parentFull) {
  try {
    $fsChdirTo("..");
  } catch (e) {
    return false;
  }
  return $fsIsHere(parentFull);
}

// -1, 0 or 1 as the name `a` (bytes) sorts before, with or after `b`.
function $fsNameOrder(a, b) {
  const x = $byteLength(a);
  const y = $byteLength(b);
  const n = x < y ? x : y;
  for (let i = 0; i < n; i++) if (a[i] !== b[i]) return a[i] < b[i] ? -1 : 1;
  return x < y ? -1 : x > y ? 1 : 0;
}

// The names `readdir` gave as bytes, without `.` and `..`, sorted by bytes
// once, as native sorts them (`sortNames`). An insertion each name was
// O(n^2) here as there: 20,000 names took seconds.
function $fsSortedNames(raw) {
  const n = raw.length;
  const kept = new $Array(0);
  let count = 0;
  for (let i = 0; i < n; i++) {
    const item = raw[i];
    const len = $byteLength(item);
    if ((len === 1 && item[0] === 46) || (len === 2 && item[0] === 46 && item[1] === 46)) continue;
    $listSet(kept, count, item);
    count += 1;
  }
  return $sortWith(kept, $fsNameOrder);
}

// `fs.list`'s failure at a name that is not UTF-8, as native's
// runtime/io.lsc `notUtf8NameText`: the listing fails rather than give
// the name with U+FFFD, which could read as another entry's.
const $msgNameNotUtf8 = "a name is not UTF-8";

// Whether every one of the `sorted` names is UTF-8.
function $fsNamesUtf8(sorted) {
  const count = sorted.length;
  for (let i = 0; i < count; i++) {
    const n = $byteLength(sorted[i]);
    if ($utf8ValidUpTo(sorted[i], n) !== n) return false;
  }
  return true;
}

// `fs.list`'s names: `$fsSortedNames`, each a String, or an
// `InvalidDataError` at a name that is not UTF-8; or, for `fs.listRaw`
// (`exact`, L2.4), `Bytes` of the name's own bytes.
function $fsListNames(raw, exact) {
  const sorted = $fsSortedNames(raw);
  if (!exact && !$fsNamesUtf8(sorted)) return $ioErrorText($msgNameNotUtf8, "invalidData");
  const count = sorted.length;
  const names = new $Array(0);
  for (let i = 0; i < count; i++) {
    const item = sorted[i];
    const n = $byteLength(item);
    $listSet(names, i, exact ? $bytesFromU8(item, n) : $utf8Decode(item, n, true));
  }
  return names;
}

function $fsReaddirError(e) {
  const code = $fsCode(e);
  return $ioErrorText(code === "ENOTDIR" ? $msgNotDir : $fsCodeText(code));
}

function* $fsListAt(op, name, exact) {
  yield (cb) => $fsReaddir(name, $fsAsBuffer, cb);
  if (op.fsErr !== null) return $fsReaddirError(op.fsErr);
  return $fsListNames(op.fsVal, exact);
}

function $fsListSync(name, exact) {
  let raw;
  try {
    raw = $fsReaddirSync(name, $fsAsBuffer);
  } catch (e) {
    return $fsReaddirError(e);
  }
  return $fsListNames(raw, exact);
}

function* $fsListOp(op, c, path, exact) {
  return yield $fsListChecked(
    op,
    c,
    path,
    (name) => $fsListAt(op, name, exact),
    (name) => $fsListSync(name, exact),
  );
}

// `fs.list`'s checks, then `step(name)` on the root `fs` or `act(name)`
// under a narrowing, on the directory, as `$fsActChecked`, but a narrowed
// listing's call ends one turn of the event loop after it.
function* $fsListChecked(op, c, path, step, act) {
  const prefixes = $fsChain(c, true, false);
  const capped = prefixes.length > 0;
  const canonical = yield $fsAuthorized(op, prefixes, path, null);
  if (canonical === null) return $ioErrorText(op.fsCode, op.fsKind);
  // Listing reads through links: the whole path is resolved and checked.
  $fsRealpathNow(op, canonical);
  if (op.fsErr !== null || typeof op.fsVal !== "string") {
    const inside = !capped || (yield $fsFailsInside(op, prefixes, path));
    return inside ? $fsCodeError(op.fsErr === null ? $noErrno : $fsCode(op.fsErr)) : $ioSandbox();
  }
  const resolved = op.fsVal;
  const outer = yield $fsAllowed(op, prefixes, resolved, null);
  if (outer === null) return $ioSandbox();
  // Under a narrowing the walk enters the directory itself too, and lists
  // `.`: `readdir` follows a last link, so a directory swapped for one
  // after the checks is refused by the walk, never listed.
  if (outer === "") return yield step(resolved);
  const listed = $fsConfined(op, outer, resolved + "/.", act, $fsListWalkError);
  // The walk, the `readdir` and (for `fs.listInfo`) every lstat ran in
  // this turn of node's event loop, as long as the directory takes. The
  // call ends a turn later, so the task parks and the scheduler sees what
  // came due meanwhile: a `within` deadline that passed or an
  // `h.cancel()` stops the task at its check after the call, as on the
  // root `fs` and natively. Without the turn the call ended at once and
  // the task went on with the result. The turn is an lstat of "/" on
  // node's thread pool, whose result is not read: a `setImmediate`
  // callback never runs under a host that patched what node's own
  // dispatch of it uses (jsgen-runtime-library.js, `$runDeferred`).
  yield (cb) => $fsLstat("/", $fsBigStats, cb);
  return listed;
}

// `fs.listInfo`'s step, which only
// compiler/lsc/carried/fs_listing.lsc calls: as native's
// `lsc_fs_list_stats`, one call checks the directory's path once, lists
// it, and lstats each name in it, where `fs.listInfo` made one `fs.info`
// call a name, each checking its whole path again in its own trips
// through the event loop. On the root
// `fs` the lstats go to node's thread pool together (`$fsLstatEach`), and
// under a narrowing they are synchronous inside the walk that entered the
// directory, as its `readdir` is, and the call ends a turn later
// (`$fsListChecked`). The result is native's bytes: for each name its
// UTF-8 length (8 bytes), the bytes, then fifteen words, all
// little-endian: 0 for an info, 1 for a name not found, 2 for another
// error (fs_listing.lsc then asks `fs.info` for it); the kind
// (`$fsKindCodes`); then the info's mode, mine, size, modified, device,
// inode, rootOwned, modifiedNs, uid, gid, links, changedNs and
// allocatedBytes (-1 for null).
const $fsKindCodes = { __proto__: null, file: 0n, dir: 1n, link: 2n, socket: 3n, other: 4n, pipe: 5n };

// A word, little-endian. A value from 0 to 2**53 is written as a `number`,
// with no `bigint` arithmetic; any other as its 64-bit pattern.
function $fsPutWord(u8, at, v) {
  let n = v === true ? 1 : v === false ? 0 : v;
  if (typeof n === "bigint" && n >= 0n && n <= 9007199254740992n) n = $Number(n);
  if (typeof n === "number" && n >= 0) {
    for (let i = 0; i < 8; i++) {
      u8[at + i] = n % 256;
      n = $mathFloor(n / 256);
    }
    return;
  }
  let x = typeof n === "bigint" ? n : $BigInt(n);
  if (x < 0n) x += 18446744073709551616n;
  for (let i = 0; i < 8; i++) {
    u8[at + i] = $Number(x & 255n);
    x >>= 8n;
  }
}

function* $fsListStatsOp(op, c, path) {
  return yield $fsListChecked(op, c, path, (name) => $fsListStatsAt(op, name), $fsListStatsSync);
}

// The directory `dir` as a prefix of its names' paths: "/" for the root.
function $fsDirPrefix(dir) {
  return $codePointAt(dir, dir.length - 1) === 47 ? dir : dir + "/";
}

// A name as text: `fs.listStats` fails before it lstats a name that is
// not UTF-8 (`$fsNamesUtf8`), as `fs.list` does, so each one is; null
// stays a guard, whose words say "another error".
function $fsStatName(raw) {
  return $utf8Decode(raw, $byteLength(raw), true);
}

function* $fsListStatsAt(op, name) {
  yield (cb) => $fsReaddir(name, $fsAsBuffer, cb);
  if (op.fsErr !== null) return $fsReaddirError(op.fsErr);
  const sorted = $fsSortedNames(op.fsVal);
  if (!$fsNamesUtf8(sorted)) return $ioErrorText($msgNameNotUtf8, "invalidData");
  yield (cb) => $fsLstatEach($fsDirPrefix(name), sorted, cb);
  return $fsStatsBytes(sorted, op.fsVal);
}

function $fsListStatsSync(name) {
  let raw;
  try {
    raw = $fsReaddirSync(name, $fsAsBuffer);
  } catch (e) {
    return $fsReaddirError(e);
  }
  const sorted = $fsSortedNames(raw);
  if (!$fsNamesUtf8(sorted)) return $ioErrorText($msgNameNotUtf8, "invalidData");
  const dir = $fsDirPrefix(name);
  const n = sorted.length;
  const infos = new $Array(0);
  for (let i = 0; i < n; i++) {
    const text = $fsStatName(sorted[i]);
    $listSet(infos, i, text === null ? $fsCodeError("EINVAL") : $fsInfoSync(dir + text));
  }
  return $fsStatsBytes(sorted, infos);
}

// How many lstats `$fsLstatEach` keeps in node's thread pool at once: all
// of a small directory's, and of a large one's no more than the pool
// starts soon, so other tasks' calls do not queue behind every one.
const $fsStatsInFlight = 32;

// Each name's lstat in `dir` (which ends in "/"), several at a time on
// node's thread pool. `cb` runs once, after the last, with each name's
// `FileInfo` or `IoError` in the names' order. An lstat that throws is its
// name's error.
function $fsLstatEach(dir, sorted, cb) {
  const n = sorted.length;
  const infos = new $Array(0);
  const texts = new $Array(0);
  const asked = new $Array(0);
  for (let i = 0; i < n; i++) {
    const text = $fsStatName(sorted[i]);
    $listSet(texts, i, text);
    $listSet(infos, i, text === null ? $fsCodeError("EINVAL") : null);
    if (text !== null) $listSet(asked, asked.length, i);
  }
  const total = asked.length;
  let pending = total;
  let next = 0;
  let running = 0;
  let called = false;
  const settle = () => {
    while (next < total && running < $fsStatsInFlight) {
      const i = asked[next];
      next += 1;
      running += 1;
      try {
        $fsLstat(dir + texts[i], $fsBigStats, (err, st) => {
          let info;
          try {
            info = err === null ? $fileInfo(st) : $fsCodeError($fsCode(err));
          } catch (e) {
            info = $fsCodeError($fsCode(e));
          }
          $listSet(infos, i, info);
          running -= 1;
          pending -= 1;
          settle();
        });
      } catch (e) {
        $listSet(infos, i, $fsCodeError($fsCode(e)));
        running -= 1;
        pending -= 1;
      }
    }
    if (pending === 0 && !called) {
      called = true;
      cb(null, infos);
    }
  };
  settle();
}

// `fs.listStats`'s bytes for the names `sorted` and their `infos`.
// Every name is UTF-8 by now (`$fsListStatsAt`), so its lossy encoding is
// its own bytes; the reply is still sized from the encoded names, as it
// was when a name that is not UTF-8 took U+FFFD's 3 bytes for each maximal
// subpart of a bad sequence (one for each byte, in a run of 0xff) and,
// sized from the raw ones, ran past the end.
function $fsStatsBytes(sorted, infos) {
  const n = sorted.length;
  const names = new $Array(0);
  let total = 0;
  for (let i = 0; i < n; i++) {
    const bytes = $teEncode($utf8Lossy(sorted[i], $byteLength(sorted[i])));
    $listSet(names, i, bytes);
    total += 128 + $byteLength(bytes);
  }
  if (total > $bytesMax) $bytesTooLong();
  const buf = $bytesBuffer(total, total);
  const u8 = buf.u8;
  let at = 0;
  for (let i = 0; i < n; i++) {
    const bytes = names[i];
    const len = $byteLength(bytes);
    $fsPutWord(u8, at, len);
    for (let j = 0; j < len; j++) u8[at + 8 + j] = bytes[j];
    const words = at + 8 + len;
    for (let j = 0; j < 120; j++) u8[words + j] = 0;
    const info = infos[i];
    if ($isIoError(info)) {
      $fsPutWord(u8, words, $stampKindOf(info) === "NotFoundError" ? 1n : 2n);
    } else {
      const fields = [$fsKindCodes[info.kind] ?? 4n, info.mode, info.mine, info.size, info.modified];
      const rest = [info.device, info.inode, info.rootOwned, info.modifiedNs];
      const identity = [info.uid, info.gid, info.links, info.changedNs];
      for (let j = 0; j < 5; j++) $fsPutWord(u8, words + 8 + 8 * j, fields[j]);
      for (let j = 0; j < 4; j++) $fsPutWord(u8, words + 48 + 8 * j, rest[j]);
      for (let j = 0; j < 4; j++) $fsPutWord(u8, words + 80 + 8 * j, identity[j]);
      $fsPutWord(u8, words + 112, info.allocatedBytes === null ? -1n : info.allocatedBytes);
    }
    at = words + 120;
  }
  return $bytesMake(buf, total);
}

// ---------------------------------------------------------------------
// Writes with `createNew:` and `mode:`, appends, `rename`,
// `chmod` and temporary names, as native's runtime-io.c does them. Each
// path is checked as `makeDir`'s is (the parent resolved, the last
// component not), and the last component is never followed.
// ---------------------------------------------------------------------

// Native's flags: 1 is `createNew:`, 2 is an append, 4 is a `mode:`.
const $writeNew = 1;
const $writeAppend = 2;
const $writeMode = 4;

// An open's error as native's `io_open_error`: a link at the path
// (`O_NOFOLLOW`) is "is a symbolic link".
function $fsOpenErrorText(code) {
  return $ioErrorText(code === "ELOOP" ? $msgLink : $fsCodeText(code));
}

// Native's `io_open_for_write`, synchronously: the descriptor, and whether
// this call created the file. With a mode and no `createNew:`, `O_EXCL`
// comes first, so the call knows whether it created the file.
function $fsOpenForWriteSync(name, flags, bits) {
  const base = $O_WRONLY | $O_NOFOLLOW | (flags & $writeAppend ? $O_APPEND : 0);
  const made = { __proto__: null, fd: -1, created: false };
  if (flags & $writeNew) {
    made.fd = $fsOpenSync(name, base | $O_CREAT | $O_EXCL, bits);
    made.created = true;
    return made;
  }
  const existing = base | (flags & $writeAppend ? 0 : $O_TRUNC);
  if (!(flags & $writeMode)) {
    made.fd = $fsOpenSync(name, existing | $O_CREAT, bits);
    return made;
  }
  for (let attempt = 0; attempt < 16; attempt++) {
    try {
      made.fd = $fsOpenSync(name, base | $O_CREAT | $O_EXCL, bits);
      made.created = true;
      return made;
    } catch (e) {
      if ($fsCode(e) !== "EEXIST") throw e;
    }
    try {
      made.fd = $fsOpenSync(name, existing, 0);
      return made;
    } catch (e) {
      if ($fsCode(e) !== "ENOENT") throw e;
    }
  }
  throw $enoent;
}

// The exact mode on a file this call created, as native's `fchmod` on its
// own descriptor. Under node's permission model, which disables `fchmod`,
// the file was created with the mode itself, and its descriptor must show
// exactly that mode; if the umask removed a bit, the file is removed again
// and the call is "permission denied" of kind "permission", as `makeDir`
// does. `null`, or the error, with the descriptor closed.
function $fsCreatedModeSync(name, fd, bits) {
  try {
    if ($permissionModel) {
      if ($Number($fsFstatSync(fd, $fsBigStats).mode & 0o777n) === bits) return null;
    } else {
      $fsFchmodSync(fd, bits);
      return null;
    }
  } catch (e) {
    $fsCloseQuietly(fd);
    return $fsSyncError(e);
  }
  $fsCloseQuietly(fd);
  try {
    $fsUnlinkSync(name);
  } catch (e) {
    // A file changed since is left alone.
  }
  return $ioErrorText($msgDenied, "permission");
}

function $fsCloseQuietly(fd) {
  try {
    $fsCloseSync(fd);
  } catch (e) {
    // The descriptor is ours and open; nothing else can be done.
  }
}

// Under a narrowing, inside a walk: open `name` and set the mode it was
// created with. `null`, with the descriptor in `fsFd`, or the error.
function $fsOpenForWriteIn(op, name, flags, bits) {
  let made;
  try {
    made = $fsOpenForWriteSync(name, flags, bits);
  } catch (e) {
    return $fsOpenErrorText($fsCode(e));
  }
  if (made.created && flags & $writeMode) {
    const failed = $fsCreatedModeSync(name, made.fd, bits);
    if (failed !== null) return failed;
  }
  op.fsFd = made.fd;
  return null;
}

// The same on the root `fs`, with callbacks.
function* $fsOpenForWriteAt(op, name, flags, bits) {
  const base = $O_WRONLY | $O_NOFOLLOW | (flags & $writeAppend ? $O_APPEND : 0);
  const existing = base | (flags & $writeAppend ? 0 : $O_TRUNC);
  let created = false;
  if (flags & $writeNew) {
    yield (cb) => $fsOpen(name, base | $O_CREAT | $O_EXCL, bits, cb);
    created = true;
  } else if (!(flags & $writeMode)) {
    yield (cb) => $fsOpen(name, existing | $O_CREAT, bits, cb);
  } else {
    for (let attempt = 0; attempt < 16; attempt++) {
      yield (cb) => $fsOpen(name, base | $O_CREAT | $O_EXCL, bits, cb);
      if (op.fsErr === null) {
        created = true;
        break;
      }
      if ($fsCode(op.fsErr) !== "EEXIST") break;
      yield (cb) => $fsOpen(name, existing, 0, cb);
      if (op.fsErr === null || $fsCode(op.fsErr) !== "ENOENT") break;
    }
  }
  if (op.fsErr !== null) return $fsOpenErrorText($fsCode(op.fsErr));
  const fd = op.fsVal;
  if (created && flags & $writeMode) {
    if ($permissionModel) {
      yield (cb) => $fsFstat(fd, $fsBigStats, cb);
      if (op.fsErr !== null || $Number(op.fsVal.mode & 0o777n) !== bits) {
        const err = op.fsErr;
        yield (cb) => $fsClose(fd, cb);
        if (err !== null) return $fsCodeError($fsCode(err));
        yield (cb) => $fsUnlink(name, cb);
        return $ioErrorText($msgDenied, "permission");
      }
    } else {
      yield (cb) => $fsFchmod(fd, bits, cb);
      if (op.fsErr !== null) {
        const err = op.fsErr;
        yield (cb) => $fsClose(fd, cb);
        return $fsCodeError($fsCode(err));
      }
    }
  }
  op.fsFd = fd;
  return null;
}

// Writes `buffer`'s `n` bytes to `fd` (an append's position is the end),
// then closes it.
function* $fsWriteAndClose(op, fd, buffer, n) {
  let offset = 0;
  let failure = null;
  while (offset < n) {
    const at = offset;
    yield (cb) => $fsWrite(fd, new $ioDataView(buffer), at, n - at, null, cb);
    if (op.fsErr !== null) {
      failure = $fsCode(op.fsErr);
      break;
    }
    if (typeof op.fsVal !== "number" || op.fsVal <= 0) {
      failure = $noErrno;
      break;
    }
    offset += op.fsVal;
  }
  yield (cb) => $fsClose(fd, cb);
  if (failure === null && op.fsErr !== null) failure = $fsCode(op.fsErr);
  return failure === null ? null : $fsCodeError(failure);
}

// A `mode:` operand: `-1` when it is left out (`null`), the bits when it
// is in `0..0o777`, or `null` when it is outside.
function $fsModeBits(mode) {
  if (mode === null || mode === undefined) return -1;
  const m = $big(mode);
  return m < 0n || m > 0o777n ? null : $Number(m);
}

// `writeText` or `writeBytes` with options, `appendText` and `appendBytes`.
function* $fsWriteFileOp(op, c, path, data, flags, mode) {
  const prefixes = $fsChain(c, false, true);
  const given = $fsModeBits(mode);
  if (given === null) return $ioErrorText($msgMode);
  const all = given < 0 ? flags : flags | $writeMode;
  const bits = given < 0 ? 0o666 : given;
  const canonical = yield $fsAuthorized(op, prefixes, path, null);
  if (canonical === null) return $ioErrorText(op.fsCode, op.fsKind);
  let u8;
  let n;
  if ($isBytes(data)) {
    const rec = $bytesRecord(data);
    u8 = rec.buf.u8;
    n = rec.len;
  } else {
    u8 = $teEncode(data);
    n = $byteLength(u8);
  }
  const buffer = $fsBufferOf(u8, n);
  op.fsFd = -1;
  const opened = yield $fsActChecked(
    op,
    op.fsCode,
    canonical,
    (name) => $fsOpenForWriteAt(op, name, all, bits),
    (name) => $fsOpenForWriteIn(op, name, all, bits),
    $fsWalkError,
  );
  if (opened !== null) return opened;
  return yield $fsWriteAndClose(op, op.fsFd, buffer, n);
}

// `writeBytes(path, bytes)` with no option: `writeText`'s operation, on
// the bytes themselves.
function* $fsWriteBytesOp(op, c, path, bytes) {
  const prefixes = $fsChain(c, false, true);
  const capped = prefixes.length > 0;
  if (!$fsPathOk(path)) return capped ? $ioSandbox() : $fsTextFailed(op, path);
  const canonical = yield $fsCanonicalCreate(op, path);
  if (canonical === null) {
    const inside = !capped || (yield $fsFailsInside(op, prefixes, path));
    return inside ? $fsTextFailed(op, path) : $ioSandbox();
  }
  const outer = yield $fsAllowed(op, prefixes, canonical, null);
  if (outer === null) return $ioSandbox();
  yield $fsOpenChecked(op, outer, canonical, $O_WRONLY | $O_CREAT | $O_TRUNC | $O_NOFOLLOW, 0o666);
  if (op.fsCode === "RACE") return $ioSandbox();
  if (op.fsErr !== null) {
    return capped && $fsCode(op.fsErr) === "ELOOP" ? $ioSandbox() : $fsTextOpenFailed(op, path);
  }
  const rec = $bytesRecord(bytes);
  const n = rec.len;
  const written = yield $fsWriteAndClose(op, op.fsVal, $fsBufferOf(rec.buf.u8, n), n);
  return written === null ? null : $ioErrorText($msgFileFailed);
}

// Native's rename messages.
function $fsRenameError(code, keep) {
  if (code === "EXDEV") return $ioErrorText($msgCrossDevice);
  if (code === "ENOTEMPTY" || (code === "EEXIST" && !keep)) return $ioErrorText($msgNotEmpty);
  if (code === "ENOTDIR") return $ioErrorText($msgNotDir);
  if (code === "ENOTSUP" || code === "EOPNOTSUPP") return $ioErrorText($msgUnsupported);
  return $fsCodeError(code);
}

// macOS's `EOPNOTSUPP`, the error of an open of a socket there, is 102,
// and libuv's error map has no name for it: node gives such an error the
// code "Unknown system error -102", and the `errno` -102. Linux's
// `EOPNOTSUPP` is its `ENOTSUP` (95), which libuv names.
const $fsErrnoNoSupport = -$fsOsConstantsImport.errno.EOPNOTSUPP;

// An error's own `errno` as a platform error number, a whole number from
// -1 to -2999, or undefined: libuv's own numbers (UV_EOF -4095,
// UV_UNKNOWN -4094, the resolver's from -3000) are no platform errno, as
// native's `namedText` names none past 4095.
function $platformErrno(e) {
  const v = $errorErrno(e);
  return typeof v === "number" && v < 0 && v > -3000 && v === (v | 0) ? v : undefined;
}

// The name of platform error number `n` (positive) in node's own table
// (`os.constants.errno`), read with no getter, or undefined.
function $errnoNameOf(n) {
  const table = $ownValue($fsOsConstantsImport, "errno");
  if (table === undefined) return undefined;
  const names = $ObjectKeys(table);
  for (let i = 0; i < names.length; i++) {
    if ($ownValue(table, names[i]) === n) return names[i];
  }
  return undefined;
}

// "I/O failed" naming platform error number `v` (negated, as libuv gives
// it): its name's words where it has them, "I/O failed: operation not
// supported on socket (EOPNOTSUPP)" on macOS for -102, else "I/O failed:
// errno <n>", as native's `namedText`.
function $errnoNumberText(v) {
  const name = $errnoNameOf(-v);
  const words = name === undefined ? undefined : $errnoWords[name];
  return words === undefined ? "I/O failed: errno " + -v : "I/O failed: " + words + " (" + name + ")";
}

// An error's own `errno`, read without a getter.
function $errorErrno(e) {
  if (e === null || typeof e !== "object") return undefined;
  const d = $getOwnPropertyDescriptor(e, "errno");
  return d !== undefined && $hasOwn(d, "value") ? d.value : undefined;
}

// Whether an `O_NOFOLLOW` open that failed with `e` shows that the kernel
// found the last name and it is not a symbolic link: no read bit
// (`EACCES`), or a socket or a device (`ENXIO`, or `EOPNOTSUPP` by its
// `errno`, which macOS gives with no name), or, on Linux, a regular file
// under another process's lease, which fails an `O_NONBLOCK` open with
// EAGAIN (`$fsLeaseRefused`), as native's chmod and rename go on
// past it. Only then may a call go on to `lstat`, the real-path check
// (`$fsIsChecked`) and a call by name. Every other code stops the call
// with that error: `ELOOP` is a link, and
// `EMFILE` or `ENFILE` come before the kernel looks up the name at all.
// Node builds both `lstat`'s answer and the open's error
// in JS, where a setter on `Object.prototype` can write `mode`
// or `code` and `errno`, so neither
// decides alone: the real-path check does.
function $fsOpenFoundFile(e) {
  const code = $fsCode(e);
  if ($fsLeaseRefused(e)) return true;
  return code === "EACCES" || code === "ENXIO" || code === "EOPNOTSUPP" || $errorErrno(e) === $fsErrnoNoSupport;
}

// Whether `name`, as the process finds it now, is the checked path
// `checked`, by libc's `realpath`: a string from the kernel's names, never
// a stats object or an error, whose fields a setter on `Object.prototype`
// can write. A symbolic link's real path is its target's,
// never its own, so a last link fails this, and so does any error. It
// decides when an `O_NOFOLLOW` open failed, since a setter can rewrite that
// error; an open that succeeds is the kernel's own answer. A call by name,
// which follows a last link, comes right after it, in the same
// synchronous stretch under a narrowing. On macOS a last name spelled with
// another case or normalization than the one on disk fails it too, where
// native goes on: that call is refused.
function $fsIsChecked(name, checked) {
  let real;
  try {
    real = $fsRealpathSync(name, $fsAsBuffer);
  } catch (e) {
    return false;
  }
  return $utf8Decode(real, $byteLength(real), true) === checked;
}

// The code an `O_NOFOLLOW` open of `name` fails with, or null when it
// opens, or when `$fsOpenFoundFile` lets the call go on and the real path
// of `name` is the checked path `checked`; "RACE" when it is not.
function $fsNoFollowRefusal(name, checked) {
  let fd;
  try {
    fd = $fsOpenSync(name, $O_RDONLY | $O_NOFOLLOW | $O_NONBLOCK, 0);
  } catch (e) {
    if (!$fsOpenFoundFile(e)) return $fsCode(e);
    return $fsIsChecked(name, checked) ? null : "RACE";
  }
  $fsCloseQuietly(fd);
  return null;
}

// `rename(from, to)` replaces, as rename(2) does. Node has no
// RENAME_NOREPLACE, so `noReplace: true` is `link` then `unlink`: `link`
// refuses an existing target in one step. It works for a file only: a
// directory or a symbolic link (macOS's `link` follows one) is "not
// supported by the file system". When the `O_NOFOLLOW` open of `from`
// fails, `link` runs only once `from`'s real path is its checked path
// `checked` (`$fsIsChecked`); else the call is "permission denied".
// Synchronous, with `from` relative to the directory a walk entered and
// `to` the same when both share a parent.
function $fsRenameSyncIn(from, to, keep, checked) {
  try {
    if (!keep) {
      $fsRenameSync(from, to);
      return null;
    }
    const kind = $fsLstatSync(from, $fsBigStats).mode & 0o170000n;
    if (kind === 0o040000n || kind === 0o120000n) return $ioErrorText($msgUnsupported);
    const refused = $fsNoFollowRefusal(from, checked);
    if (refused === "ELOOP") return $ioErrorText($msgUnsupported);
    if (refused !== null) return $fsRenameError(refused, keep);
    $fsLinkSync(from, to);
    $fsUnlinkSync(from);
  } catch (e) {
    return $fsRenameError($fsCode(e), keep);
  }
  return null;
}

function* $fsRenameAt(op, from, to, keep) {
  if (!keep) {
    yield (cb) => $fsRename(from, to, cb);
    return op.fsErr === null ? null : $fsRenameError($fsCode(op.fsErr), keep);
  }
  yield (cb) => $fsLstat(from, $fsBigStats, cb);
  if (op.fsErr !== null) return $fsRenameError($fsCode(op.fsErr), keep);
  const kind = op.fsVal.mode & 0o170000n;
  if (kind === 0o040000n || kind === 0o120000n) return $ioErrorText($msgUnsupported);
  yield (cb) => $fsOpen(from, $O_RDONLY | $O_NOFOLLOW | $O_NONBLOCK, 0, cb);
  if (op.fsErr !== null) {
    const code = $fsCode(op.fsErr);
    if (code === "ELOOP") return $ioErrorText($msgUnsupported);
    if (!$fsOpenFoundFile(op.fsErr)) return $fsRenameError(code, keep);
    $fsRealpathNow(op, from);
    if (op.fsErr !== null || op.fsVal !== from) return $ioSandbox();
  } else {
    const fd = op.fsVal;
    yield (cb) => $fsClose(fd, cb);
  }
  yield (cb) => $fsLink(from, to, cb);
  if (op.fsErr !== null) return $fsRenameError($fsCode(op.fsErr), keep);
  yield (cb) => $fsUnlink(from, cb);
  return op.fsErr === null ? null : $fsRenameError($fsCode(op.fsErr), keep);
}

function $fsParentOf(path) {
  const slash = $fsLastSlash(path);
  return slash <= 0 ? "/" : $cut(path, 0, slash);
}

function* $fsRenameOp(op, c, from, to, noReplace) {
  const prefixes = $fsChain(c, false, true);
  const keep = noReplace === true;
  const roots = new $Array(0);
  const source = yield $fsAuthorized(op, prefixes, from, roots);
  if (source === null) return $ioErrorText(op.fsCode, op.fsKind);
  const outer = op.fsCode;
  const target = yield $fsAuthorized(op, prefixes, to, null);
  if (target === null) return $ioErrorText(op.fsCode, op.fsKind);
  // Neither name may be the root of a narrowing.
  const n = roots.length;
  for (let i = 0; i < n; i++) if (roots[i] === source || roots[i] === target) return $ioSandbox();
  if (outer === "") return yield $fsRenameAt(op, source, target, keep);
  // Under a narrowing the walk enters `from`'s directory. A target in
  // another directory is named by its checked path, the same race as
  // native's, which renames checked paths.
  const sameParent = $fsParentOf(source) === $fsParentOf(target);
  return $fsConfined(
    op,
    outer,
    source,
    (name) => {
      const up = $fsLastSlash(target);
      return $fsRenameSyncIn(name, sameParent ? $cut(target, up + 1, target.length) : target, keep, source);
    },
    $fsWalkError,
  );
}

// `fs.swap(a, b)`: node has no renameat2 or renamex_np, so it swaps
// nothing. It checks both
// paths as `rename` does, the capability, the narrowings and their roots,
// then `lstat`s each, under a narrowing inside the confined walk as
// `fs.info` does, so a missing one is "not found" as on native. One
// checked path given twice succeeds and changes nothing, as on native; any other pair, two links of one file too, is "not supported
// by the file system", what native gives on a file system that cannot
// swap.
function* $fsSwapOp(op, c, a, b) {
  const prefixes = $fsChain(c, false, true);
  const roots = new $Array(0);
  const first = yield $fsAuthorized(op, prefixes, a, roots);
  if (first === null) return $ioErrorText(op.fsCode, op.fsKind);
  const outerFirst = op.fsCode;
  const second = yield $fsAuthorized(op, prefixes, b, null);
  if (second === null) return $ioErrorText(op.fsCode, op.fsKind);
  const outerSecond = op.fsCode;
  const n = roots.length;
  for (let i = 0; i < n; i++) if (roots[i] === first || roots[i] === second) return $ioSandbox();
  const found = yield $fsActChecked(op, outerFirst, first, (name) => $fsSwapFoundAt(op, name), $fsSwapFoundSync, $fsWalkError);
  if (found !== null) return found;
  const other = yield $fsActChecked(op, outerSecond, second, (name) => $fsSwapFoundAt(op, name), $fsSwapFoundSync, $fsWalkError);
  if (other !== null) return other;
  if (first === second) return null;
  return $ioErrorText($msgUnsupported);
}

// Whether `name` is there, without following a link: `null`, or the
// error native gives for a name it cannot reach (a path through a file is
// "not found", as native's walk to the directory gives it).
function* $fsSwapFoundAt(op, name) {
  yield (cb) => $fsLstat(name, $fsBigStats, cb);
  if (op.fsErr !== null) return $fsCodeError($fsCode(op.fsErr));
  return null;
}

function $fsSwapFoundSync(name) {
  try {
    $fsLstatSync(name, $fsBigStats);
    return null;
  } catch (e) {
    return $fsSyncError(e);
  }
}

// `chmod(path, mode: m)` never follows a link: a link at the path is "is a
// symbolic link". The file itself is opened with `O_NOFOLLOW`, and the
// open decides that: `ELOOP` is a link. `lstat`'s answer alone does not
// decide it, since node builds that object in JS, where a setter on
// `Object.prototype` can write its `mode`. The descriptor
// gets the mode; under node's permission model, which disables `fchmod`,
// or when the open shows a file it cannot open (`$fsOpenFoundFile`: no
// read bit, a socket, or, on Linux, another process's lease), the path is
// checked again with `lstat` and then set by name, as native's last step.
// After a failed open, the real path must also be the checked path
// `checked` (`$fsIsChecked`, else "permission denied"). Any other failed
// open refuses, with its error.
function $fsChmodIn(name, bits, checked) {
  try {
    if (($fsLstatSync(name, $fsBigStats).mode & 0o170000n) === 0o120000n) return $ioErrorText($msgLink);
  } catch (e) {
    return $fsSyncError(e);
  }
  let fd = -1;
  try {
    fd = $fsOpenSync(name, $O_RDONLY | $O_NOFOLLOW | $O_NONBLOCK, 0);
  } catch (e) {
    if (!$fsOpenFoundFile(e)) return $fsOpenErrorText($fsCode(e));
    fd = -1;
  }
  if (fd >= 0 && !$permissionModel) {
    let result = null;
    try {
      $fsFchmodSync(fd, bits);
    } catch (e) {
      result = $fsOpenErrorText($fsCode(e));
    }
    $fsCloseQuietly(fd);
    return result;
  }
  if (fd >= 0) $fsCloseQuietly(fd);
  try {
    if (($fsLstatSync(name, $fsBigStats).mode & 0o170000n) === 0o120000n) return $ioErrorText($msgLink);
    if (fd < 0 && !$fsIsChecked(name, checked)) return $ioSandbox();
    $fsChmodSync(name, bits);
  } catch (e) {
    return $fsOpenErrorText($fsCode(e));
  }
  return null;
}

function* $fsChmodAt(op, name, bits) {
  yield (cb) => $fsLstat(name, $fsBigStats, cb);
  if (op.fsErr !== null) return $fsCodeError($fsCode(op.fsErr));
  if ((op.fsVal.mode & 0o170000n) === 0o120000n) return $ioErrorText($msgLink);
  yield (cb) => $fsOpen(name, $O_RDONLY | $O_NOFOLLOW | $O_NONBLOCK, 0, cb);
  if (op.fsErr !== null && !$fsOpenFoundFile(op.fsErr)) return $fsOpenErrorText($fsCode(op.fsErr));
  const opened = op.fsErr === null;
  if (opened) {
    const fd = op.fsVal;
    if (!$permissionModel) {
      yield (cb) => $fsFchmod(fd, bits, cb);
      const err = op.fsErr;
      yield (cb) => $fsClose(fd, cb);
      return err === null ? null : $fsOpenErrorText($fsCode(err));
    }
    yield (cb) => $fsClose(fd, cb);
  }
  yield (cb) => $fsLstat(name, $fsBigStats, cb);
  if (op.fsErr !== null) return $fsOpenErrorText($fsCode(op.fsErr));
  if ((op.fsVal.mode & 0o170000n) === 0o120000n) return $ioErrorText($msgLink);
  if (!opened) {
    $fsRealpathNow(op, name);
    if (op.fsErr !== null || op.fsVal !== name) return $ioSandbox();
  }
  yield (cb) => $fsChmod(name, bits, cb);
  return op.fsErr === null ? null : $fsOpenErrorText($fsCode(op.fsErr));
}

// `mode:` is 0..0o7777 here: the set-user-ID, set-group-ID and sticky
// bits too, as native's `chmodCall` takes them.
function* $fsChmodOp(op, c, path, mode) {
  const prefixes = $fsChain(c, false, true);
  const m = $big(mode);
  if (m < 0n || m > 0o7777n) return $ioErrorText($msgChmodMode);
  const bits = $Number(m);
  const canonical = yield $fsAuthorized(op, prefixes, path, null);
  if (canonical === null) return $ioErrorText(op.fsCode, op.fsKind);
  return yield $fsActChecked(
    op,
    op.fsCode,
    canonical,
    (name) => $fsChmodAt(op, name, bits),
    (name) => $fsChmodIn(name, bits, canonical),
    $fsWalkError,
  );
}

// `fs.setModifiedMs(path, ms)` and
// `fs.touch(path)`, as native's `lsc_fs_set_modified` and `lsc_fs_touch`.
// Neither follows a link at the path: `lutimes` sets a link's own times, as
// utimensat with AT_SYMLINK_NOFOLLOW does. `lutimes` takes seconds as a
// double and libuv cuts them to whole microseconds, so a time goes as its
// whole seconds plus its milliseconds and half a microsecond: below 2^33
// seconds the double is within that half of the sum, and the cut gives
// exactly `ms` (`$fsMsSeconds`). Node reads a negative time as now, so
// 0..2^33 seconds is the range on both targets. `lutimes` needs both
// times: `setModifiedMs` reads the access time first and gives it back,
// to the microsecond. `touch` makes an empty file where nothing is
// (`O_CREAT | O_EXCL | O_NOFOLLOW`, 0666 less the umask), then sets both
// times to `clock.nowMs()`'s clock.
const $fsModifiedMax = 8589934591999n;

function $fsMsSeconds(ms) {
  return $Number(ms / 1000n) + ($Number(ms % 1000n) + 0.0005) / 1000;
}

function $fsNsSeconds(ns) {
  return $Number(ns / 1000000000n) + $Number(ns % 1000000000n) / 1e9;
}

// A time for `lutimes`: node reads a negative number as now
// (`toUnixTimestamp`), but passes a numeric string through as its number,
// so an access time before 1970 goes as its digits and stays, as native's
// UTIME_OMIT keeps it.
function $fsTimeArg(seconds) {
  return seconds < 0 ? "" + seconds : seconds;
}

const $fsTouchFlags = $O_WRONLY | $O_CREAT | $O_EXCL | $O_NOFOLLOW | $O_NONBLOCK;

// A path that ends in "/" names a directory: what is there must be one,
// by `lstat` (neither operation follows a link), else "not found" or "not
// a directory", as native's `modifiedCall` refuses it.
function $fsSlashed(path) {
  return path.length > 0 && $codePointAt(path, path.length - 1) === 47;
}

function $fsSlashedIn(name) {
  try {
    const st = $fsLstatSync(name, $fsBigStats);
    return (st.mode & 0o170000n) === 0o040000n ? null : $ioErrorText($msgNotDir);
  } catch (e) {
    return $fsSyncError(e);
  }
}

function* $fsSetModifiedAt(op, name, ms, slashed) {
  yield (cb) => $fsLstat(name, $fsBigStats, cb);
  if (op.fsErr !== null) return $fsCodeError($fsCode(op.fsErr));
  if (slashed && (op.fsVal.mode & 0o170000n) !== 0o040000n) return $ioErrorText($msgNotDir);
  const atime = $fsTimeArg($fsNsSeconds(op.fsVal.atimeNs));
  yield (cb) => $fsLutimes(name, atime, $fsMsSeconds(ms), cb);
  return op.fsErr === null ? null : $fsCodeError($fsCode(op.fsErr));
}

function $fsSetModifiedIn(name, ms, slashed) {
  try {
    const st = $fsLstatSync(name, $fsBigStats);
    if (slashed && (st.mode & 0o170000n) !== 0o040000n) return $ioErrorText($msgNotDir);
    $fsLutimesSync(name, $fsTimeArg($fsNsSeconds(st.atimeNs)), $fsMsSeconds(ms));
  } catch (e) {
    return $fsSyncError(e);
  }
  return null;
}

function* $fsSetModifiedOp(op, c, path, ms) {
  const prefixes = $fsChain(c, false, true);
  const m = $big(ms);
  if (m < 0n || m > $fsModifiedMax) return $ioErrorText($msgTime);
  const slashed = $fsSlashed(path);
  const canonical = yield $fsAuthorized(op, prefixes, path, null);
  if (canonical === null) return $ioErrorText(op.fsCode, op.fsKind);
  return yield $fsActChecked(
    op,
    op.fsCode,
    canonical,
    (name) => $fsSetModifiedAt(op, name, m, slashed),
    (name) => $fsSetModifiedIn(name, m, slashed),
    $fsWalkError,
  );
}

function* $fsTouchAt(op, name, slashed) {
  if (slashed) {
    yield (cb) => $fsLstat(name, $fsBigStats, cb);
    if (op.fsErr !== null) return $fsCodeError($fsCode(op.fsErr));
    if ((op.fsVal.mode & 0o170000n) !== 0o040000n) return $ioErrorText($msgNotDir);
  }
  yield (cb) => $fsOpen(name, $fsTouchFlags, 0o666, cb);
  if (op.fsErr === null) {
    const fd = op.fsVal;
    yield (cb) => $fsClose(fd, cb);
  } else if ($fsCode(op.fsErr) !== "EEXIST") {
    return $fsOpenErrorText($fsCode(op.fsErr));
  }
  const now = $fsMsSeconds($BigInt($dateNow()));
  yield (cb) => $fsLutimes(name, now, now, cb);
  return op.fsErr === null ? null : $fsCodeError($fsCode(op.fsErr));
}

function $fsTouchIn(name, slashed) {
  if (slashed) {
    const refused = $fsSlashedIn(name);
    if (refused !== null) return refused;
  }
  try {
    $fsCloseQuietly($fsOpenSync(name, $fsTouchFlags, 0o666));
  } catch (e) {
    if ($fsCode(e) !== "EEXIST") return $fsOpenErrorText($fsCode(e));
  }
  try {
    const now = $fsMsSeconds($BigInt($dateNow()));
    $fsLutimesSync(name, now, now);
  } catch (e) {
    return $fsSyncError(e);
  }
  return null;
}

function* $fsTouchOp(op, c, path) {
  const prefixes = $fsChain(c, false, true);
  const slashed = $fsSlashed(path);
  const canonical = yield $fsAuthorized(op, prefixes, path, null);
  if (canonical === null) return $ioErrorText(op.fsCode, op.fsKind);
  return yield $fsActChecked(
    op,
    op.fsCode,
    canonical,
    (name) => $fsTouchAt(op, name, slashed),
    (name) => $fsTouchIn(name, slashed),
    $fsWalkError,
  );
}

// `makeTempDir(prefix)` and `makeTempFile(prefix)`: native's scheme, so
// both targets make the same names. The base is `$TMPDIR` as the program
// started (`/tmp` when it is unset or empty), resolved; the name is the
// prefix and 16 letters of `a-z2-7` (80 bits from `randomFillSync`). A
// taken name draws new letters; the mode is exactly 0700 or 0600.
const $fsTempBase = (() => {
  const v = $apply($mapGetFn, $envCopy, ["TMPDIR"]);
  return typeof v === "string" && v.length > 0 && $utf8Bytes(v) < 4096 ? v : "/tmp";
})();
const $fsTempLetters = "abcdefghijklmnopqrstuvwxyz234567";
const $fsTempBuffer = new $ArrayBufferCtor(16);
const $fsTempView = new $ioDataView($fsTempBuffer);
const $fsTempBytes = new $Uint8ArrayCtor($fsTempBuffer);

function $fsTempName() {
  $randomFillSync($fsTempView);
  let s = "";
  for (let i = 0; i < 16; i++) s += $cut($fsTempLetters, $fsTempBytes[i] & 31, ($fsTempBytes[i] & 31) + 1);
  return s;
}

// One attempt at `name`: `null` when it is made, "TAKEN" when it exists, or
// the error.
function $fsTempTakenOr(result) {
  return result !== null && result.message === $msgExists ? "TAKEN" : result;
}

function $fsMakeTempSync(op, name, file) {
  if (!file) return $fsTempTakenOr($fsMakeDirSync(name, 0o700));
  const made = $fsOpenForWriteIn(op, name, $writeNew | $writeMode, 0o600);
  if (made !== null) return $fsTempTakenOr(made);
  $fsCloseQuietly(op.fsFd);
  return null;
}

function* $fsMakeTempAt(op, name, file) {
  if (!file) return $fsTempTakenOr(yield $fsMakeDirAt(op, name, 0o700));
  const made = yield $fsOpenForWriteAt(op, name, $writeNew | $writeMode, 0o600);
  if (made !== null) return $fsTempTakenOr(made);
  const fd = op.fsFd;
  yield (cb) => $fsClose(fd, cb);
  return null;
}

// `dir` (S2-01): `null` or `undefined` for `$TMPDIR`, else the directory
// to make the name in, which must resolve, as native's.
function* $fsMakeTempOp(op, c, prefix, file, dir) {
  const prefixes = $fsChain(c, false, true);
  const capped = prefixes.length > 0;
  const n = prefix.length;
  for (let i = 0; i < n; i++) {
    const unit = $codePointAt(prefix, i);
    if (unit === 0 || unit === 47) return $ioErrorText($msgPrefix);
  }
  if (dir === null || dir === undefined) {
    $fsRealpathNow(op, $fsTempBase);
    if (op.fsErr !== null || typeof op.fsVal !== "string") {
      return (capped ? $ioSandbox() : $fsCodeError(op.fsErr === null ? $noErrno : $fsCode(op.fsErr)));
    }
  } else {
    if (!$fsPathOk(dir)) return capped ? $ioSandbox() : $ioErrorText($msgFailed);
    $fsRealpathNow(op, dir);
    if (op.fsErr !== null || typeof op.fsVal !== "string") {
      const err = op.fsErr;
      const inside = !capped || (yield $fsFailsInside(op, prefixes, dir));
      return inside ? $fsCodeError(err === null ? $noErrno : $fsCode(err)) : $ioSandbox();
    }
  }
  const base = op.fsVal;
  if ($utf8Bytes(base) + 1 + $utf8Bytes(prefix) + 16 >= 4096) return $ioErrorText($msgFailed);
  const stem = base === "/" ? "/" + prefix : base + "/" + prefix;
  let outer = "";
  for (let attempt = 0; attempt < 64; attempt++) {
    const path = stem + $fsTempName();
    if (attempt === 0) {
      outer = yield $fsAllowed(op, prefixes, path, null);
      if (outer === null) return $ioSandbox();
    }
    const result = yield $fsActChecked(
      op,
      outer,
      path,
      (name) => $fsMakeTempAt(op, name, file),
      (name) => $fsMakeTempSync(op, name, file),
      $fsWalkError,
    );
    if (result === "TAKEN") continue;
    return result === null ? path : result;
  }
  return $ioErrorText($msgExists);
}

// S2-01: `fs.copyFile(from, to, overwrite: b)`, native's
// io_copy_file_callback (src/runtime-io.c) and runtime/io.lsc's
// `copyFileCall`. The source is read as native reads it: the path checked
// under each narrowing of `cr` (`$fsAuthorized`), resolved whole and
// checked again, opened with `O_NOFOLLOW` and `O_NONBLOCK`, and it must be
// a regular file. The destination is checked against `cw` as a write's
// path is: its parent resolved, its last name never followed. It is
// created with `O_EXCL`, or, with `overwrite`, an existing regular file
// that is not the source is opened without `O_TRUNC`, given the source's
// mode and only then truncated. The bytes move through one buffer; node
// has no clone or `copy_file_range` here, so the copy shares no blocks
// (docs/m11-files.md). The mode is the source's `& 0o777` exactly, by
// `fchmod`; under node's `--permission`, which disables it, a copy whose
// mode came out otherwise is "permission denied", as `makeDir`'s. A file
// this call created is removed on a later failure. An error names `to`
// when it is the destination's (`op.fsPath`), else `from`.
function* $fsCopyFileOp(op, cr, cw, from, to, overwrite) {
  const reads = $fsChain(cr, true, false);
  // Both chains are walked before any host call, so a value that holds
  // no `fs.write`, as an absent optional one's null, is refused before the source opens.
  const writes = $fsChain(cw, false, true);
  const checked = yield $fsAuthorized(op, reads, from, null);
  if (checked === null) return $ioErrorText(op.fsCode, op.fsKind);
  $fsRealpathNow(op, checked);
  if (op.fsErr !== null || typeof op.fsVal !== "string") {
    const err = op.fsErr;
    const inside = reads.length === 0 || (yield $fsFailsInside(op, reads, from));
    return inside ? $fsCodeError(err === null ? $noErrno : $fsCode(err)) : $ioSandbox();
  }
  const source = op.fsVal;
  const outer = yield $fsAllowed(op, reads, source, null);
  if (outer === null) return $ioSandbox();
  yield $fsOpenChecked(op, outer, source, $O_RDONLY | $O_NOFOLLOW | $O_NONBLOCK, 0o666);
  if (op.fsCode === "RACE") return $ioSandbox();
  if (op.fsCode === "NOTREG") {
    return $ioErrorText($fsCode(op.fsErr) === "EISDIR" ? $msgIsDir : $msgNotRegular);
  }
  if (op.fsErr !== null) return $fsCopyOpenError(op.fsErr);
  const src = op.fsVal;
  yield (cb) => $fsFstat(src, $fsBigStats, cb);
  if (op.fsErr !== null) {
    const err = op.fsErr;
    yield (cb) => $fsClose(src, cb);
    return $fsCodeError($fsCode(err));
  }
  const st = op.fsVal;
  const type = st.mode & 0o170000n;
  if (type !== 0o100000n) {
    yield (cb) => $fsClose(src, cb);
    return $ioErrorText(type === 0o040000n ? $msgIsDir : $msgNotRegular);
  }
  const bits = $Number(st.mode & 0o777n);
  op.fsPath = to;
  const target = yield $fsAuthorized(op, writes, to, null);
  if (target === null) {
    const failed = $ioErrorText(op.fsCode, op.fsKind);
    yield (cb) => $fsClose(src, cb);
    return failed;
  }
  const wouter = op.fsCode;
  op.fsFd = -1;
  op.fsCreated = false;
  const opened = yield $fsActChecked(
    op,
    wouter,
    target,
    (name) => $fsCopyOpenAt(op, name, bits, overwrite === true),
    (name) => $fsCopyOpenIn(op, name, bits, overwrite === true),
    $fsWalkError,
  );
  if (opened !== null) {
    yield (cb) => $fsClose(src, cb);
    return opened;
  }
  const dst = op.fsFd;
  const created = op.fsCreated;
  let failure = yield $fsCopyPrepare(op, dst, created, bits, st);
  let theirs = true;
  if (failure === null) {
    const chunk = new $ArrayBufferCtor(131072);
    for (;;) {
      yield (cb) => $fsRead(src, new $ioDataView(chunk), 0, 131072, null, cb);
      if (op.fsErr !== null) {
        failure = $fsCodeError($fsCode(op.fsErr));
        theirs = false;
        break;
      }
      const count = op.fsVal;
      if (typeof count !== "number" || count <= 0) break;
      let done = 0;
      while (done < count) {
        const at = done;
        yield (cb) => $fsWrite(dst, new $ioDataView(chunk), at, count - at, null, cb);
        if (op.fsErr !== null) {
          failure = $fsCodeError($fsCode(op.fsErr));
          break;
        }
        if (typeof op.fsVal !== "number" || op.fsVal <= 0) {
          failure = $fsCodeError($noErrno);
          break;
        }
        done += op.fsVal;
      }
      if (failure !== null) break;
    }
  }
  yield (cb) => $fsClose(dst, cb);
  if (failure === null && op.fsErr !== null) failure = $fsCodeError($fsCode(op.fsErr));
  yield (cb) => $fsClose(src, cb);
  if (failure === null) return null;
  if (created) {
    yield $fsActChecked(
      op,
      wouter,
      target,
      (name) => $fsCopyUnlinkAt(op, name),
      (name) => {
        try {
          $fsUnlinkSync(name);
        } catch (e) {
          // A file changed since is left alone.
        }
        return null;
      },
      () => null,
    );
  }
  if (!theirs) op.fsPath = from;
  return failure;
}

// The destination's open, on the root `fs`, with callbacks: `null`, with
// the descriptor in `fsFd` and whether this call created the file in
// `fsCreated`, or the error.
function* $fsCopyOpenAt(op, name, bits, overwrite) {
  const base = $O_WRONLY | $O_NOFOLLOW | $O_NONBLOCK;
  let created = false;
  for (let attempt = 0; attempt < 16; attempt++) {
    yield (cb) => $fsOpen(name, base | $O_CREAT | $O_EXCL, bits, cb);
    if (op.fsErr === null) {
      created = true;
      break;
    }
    if (!overwrite || $fsCode(op.fsErr) !== "EEXIST") break;
    yield (cb) => $fsOpen(name, base, 0, cb);
    if (op.fsErr === null || $fsCode(op.fsErr) !== "ENOENT") break;
  }
  if (op.fsErr !== null) return $fsCopyOpenError(op.fsErr);
  op.fsFd = op.fsVal;
  op.fsCreated = created;
  return null;
}

// The same under a narrowing, inside the walk, synchronously.
function $fsCopyOpenIn(op, name, bits, overwrite) {
  const base = $O_WRONLY | $O_NOFOLLOW | $O_NONBLOCK;
  for (let attempt = 0; attempt < 16; attempt++) {
    try {
      op.fsFd = $fsOpenSync(name, base | $O_CREAT | $O_EXCL, bits);
      op.fsCreated = true;
      return null;
    } catch (e) {
      if (!overwrite || $fsCode(e) !== "EEXIST") return $fsCopyOpenError(e);
    }
    try {
      op.fsFd = $fsOpenSync(name, base, 0);
      op.fsCreated = false;
      return null;
    } catch (e) {
      if ($fsCode(e) !== "ENOENT") return $fsCopyOpenError(e);
    }
  }
  return $ioErrorText($msgExists);
}

// An open's error `e` in `fs.copyFile`: "not a regular file" when it says
// the name is none, as native's io_not_openable: ENXIO (a socket on Linux,
// a FIFO with no reader opened to write, a device with no driver), ENODEV,
// and EOPNOTSUPP, which libuv calls ENOTSUP on Linux and leaves unnamed on
// macOS (errno -102), where opening a socket gives it. EAGAIN on Linux
// is a lease (`$fsLeaseRefused`), as native's `leaseText`; this is
// `fs.open`'s too (`$fileOpenErrorText`).
const $fsDarwin = process.platform === "darwin";
function $fsCopyOpenError(e) {
  if ($fsLeaseRefused(e)) return $ioErrorText($msgLease, "other");
  const code = $fsCode(e);
  if (code === "ENXIO" || code === "ENODEV" || code === "ENOTSUP" || code === "EOPNOTSUPP") {
    return $ioErrorText($msgNotRegular);
  }
  const errno = e !== null && typeof e === "object" ? $getOwnPropertyDescriptor(e, "errno") : undefined;
  if ($fsDarwin && errno !== undefined && $hasOwn(errno, "value") && errno.value === -102) {
    return $ioErrorText($msgNotRegular);
  }
  return $fsOpenErrorText(code);
}

function* $fsCopyUnlinkAt(op, name) {
  yield (cb) => $fsUnlink(name, cb);
  return null;
}

// The destination, open as `fd`, made ready for the source's bytes: an
// existing file must be a regular file that is not the source (`st`), and
// gets the source's mode `bits` before it is truncated, so its old mode
// never shows the new bytes; a new one gets `bits` exactly. `null`, or
// the error.
function* $fsCopyPrepare(op, fd, created, bits, st) {
  if (!created || $permissionModel) {
    yield (cb) => $fsFstat(fd, $fsBigStats, cb);
    if (op.fsErr !== null) return $fsCodeError($fsCode(op.fsErr));
    const now = op.fsVal;
    if (!created) {
      if ((now.mode & 0o170000n) !== 0o100000n) return $ioErrorText($msgNotRegular);
      if (now.dev === st.dev && now.ino === st.ino) return $ioErrorText($msgSameFile);
    }
    if ($permissionModel) {
      if ($Number(now.mode & 0o777n) !== bits) return $ioErrorText($msgDenied, "permission");
    }
  }
  if (!$permissionModel) {
    yield (cb) => $fsFchmod(fd, bits, cb);
    if (op.fsErr !== null) return $fsCodeError($fsCode(op.fsErr));
  }
  if (!created) {
    yield (cb) => $fsFtruncate(fd, 0, cb);
    if (op.fsErr !== null) return $fsCodeError($fsCode(op.fsErr));
  }
  return null;
}

// ---------------------------------------------------------------------
// The file handle (docs/file-handle.md): `fs.open`, a `FileHandle`'s
// methods, and `fs.syncDir`. A handle is a frozen, null-prototype object
// stamped with its state, as a `Stream` is: its descriptor, whether it may
// write, whether it is closed, and how many of its operations are running.
// It carries the authority of its open, so its methods take no capability.
// Node has no byte-range lock, so `lock` and `unlock` are a compile error
// on this target (S1-03, src/jsgen/capabilities.rs `is_node_lock`), and its
// permission model disables `fsync`, so a sync there is an `IoError`
// ($msgNoSync).
// ---------------------------------------------------------------------

class $FileStamp extends $Stamp {
  #f;
  constructor(o, f) {
    super(o);
    this.#f = f;
  }
  static state(h) {
    return h.#f;
  }
  static is(h) {
    return typeof h === "object" && h !== null && #f in h;
  }
}

const $fileOf = $FileStamp.state;
const $isFileHandle = $FileStamp.is;

function $FileState(fd, write) {
  this.fFd = fd;
  this.fWrite = write;
  this.fClosed = false;
  this.fRunning = 0;
  // A waited close's continuation while operations still run
  // (`$fileCloseWaitOp`), which the last of them resumes.
  this.fIdle = null;
}
$FileState.prototype = $NoProto;

// The largest offset a position takes here, as a `number`.
const $fileMaxOffset = 9007199254740991n;
// A read's first buffer, at most: a larger `n` grows the buffer as the
// bytes come (`$fileReadAtOp`).
const $fileFirstChunk = 1048576;

// A sync's error: the permission model's refusal by its own message.
function $fileSyncError(e) {
  return $errorCode(e) === "ERR_ACCESS_DENIED" ? $ioErrorText($msgNoSync) : $fsCodeError($fsCode(e));
}

// A file handle's open error `e`: "not a regular file" when the open
// itself says the name is none (ENXIO, a socket on Linux or a device with
// no driver; ENODEV; EOPNOTSUPP or ENOTSUP; and macOS's EOPNOTSUPP, 102,
// which node names only by its number), as native's `fileOpenErrorCode` and
// fs.copyFile's open say it (`$fsCopyOpenError`, whose check this is);
// else as `$fsOpenErrorText`; EAGAIN on Linux is a lease
// (`$fsLeaseRefused`).
function $fileOpenErrorText(e) {
  return $fsCopyOpenError(e);
}

// The open's last step, on the root `fs`, with callbacks: open, then keep
// only a regular file (`fstat`). The descriptor is in `fsFd`; the result
// is `null`, or the error with the descriptor closed.
function* $fileOpenAt(op, name, flags) {
  yield (cb) => $fsOpen(name, flags, 0o644, cb);
  if (op.fsErr !== null) return $fileOpenErrorText(op.fsErr);
  const fd = op.fsVal;
  yield (cb) => $fsFstat(fd, $fsBigStats, cb);
  const err = op.fsErr;
  const kind = err === null ? op.fsVal.mode & 0o170000n : -1n;
  if (kind === 0o100000n) {
    op.fsFd = fd;
    return null;
  }
  yield (cb) => $fsClose(fd, cb);
  if (err !== null) return $fsCodeError($fsCode(err));
  return $ioErrorText(kind === 0o040000n ? $msgIsDir : $msgNotRegular);
}

// The same under a narrowing, synchronously inside a walk.
function $fileOpenIn(op, name, flags) {
  let fd;
  try {
    fd = $fsOpenSync(name, flags, 0o644);
  } catch (e) {
    return $fileOpenErrorText(e);
  }
  let kind;
  try {
    kind = $fsFstatSync(fd, $fsBigStats).mode & 0o170000n;
  } catch (e) {
    $fsCloseQuietly(fd);
    return $fsSyncError(e);
  }
  if (kind !== 0o100000n) {
    $fsCloseQuietly(fd);
    return $ioErrorText(kind === 0o040000n ? $msgIsDir : $msgNotRegular);
  }
  op.fsFd = fd;
  return null;
}

// `fs.open(path, write: w, create: c, noFollow: n)`. `cr` is the `fs.read`
// value; `cw` is the `fs.write` value with `write: true`, else `null`.
// The path must lie under every narrowing of both. With `noFollow: true`
// the parent is resolved and the last name is not, and `O_NOFOLLOW`
// refuses a link there ("is a symbolic link"), as `chmod`'s path is
// checked. With `noFollow: false` the path is resolved whole, as
// `readText`'s is. Under a narrowing the open walks to the file's
// directory one component at a time (`$fsConfined`), refusing a link or a
// directory changed since its check, and opens the last name with
// `O_NOFOLLOW`, which covers that name only. So a component swapped for a
// link after the check is refused, never followed out. The open is
// non-blocking, so a FIFO cannot hang it, and only a regular file is kept.
// A created file's mode is 0644 less the umask, SQLite's default.
function* $fsOpenOp(op, cr, cw, path, write, create, noFollow) {
  // A path that ends in "/" names a directory, never a regular file:
  // `not a directory` before any check, as on native.
  if (path.length > 0 && $codePointAt(path, path.length - 1) === 47) return $ioErrorText($msgNotDir);
  const prefixes = $fsChain(cr, true, false);
  if (write) {
    const more = $fsChain(cw, false, true);
    for (let i = 0; i < more.length; i++) $listSet(prefixes, prefixes.length, more[i]);
  }
  const capped = prefixes.length > 0;
  let canonical;
  let outer;
  if (noFollow) {
    canonical = yield $fsAuthorized(op, prefixes, path, null);
    if (canonical === null) return $ioErrorText(op.fsCode, op.fsKind);
    outer = op.fsCode;
  } else {
    if (!$fsPathOk(path)) {
      return capped ? $ioSandbox() : $ioErrorText($msgFailed, path === "" ? "notFound" : undefined);
    }
    // A path that does not resolve inside each narrowing fails as with
    // none (S1-01, `$fsFailsInside`), as native's walk has it.
    if (create) {
      canonical = yield $fsCanonicalCreate(op, path);
      if (canonical === null) {
        const inside = !capped || (yield $fsFailsInside(op, prefixes, path));
        return inside ? $ioErrorText($msgNotFound) : $ioSandbox();
      }
    } else {
      $fsRealpathNow(op, path);
      if (op.fsErr !== null || typeof op.fsVal !== "string") {
        const inside = !capped || (yield $fsFailsInside(op, prefixes, path));
        return inside ? $fsCodeError(op.fsErr === null ? $noErrno : $fsCode(op.fsErr)) : $ioSandbox();
      }
      canonical = op.fsVal;
    }
    outer = yield $fsAllowed(op, prefixes, canonical, null);
    if (outer === null) return $ioSandbox();
  }
  const flags = (write ? $O_RDWR : $O_RDONLY) | (create ? $O_CREAT : 0) | $O_NOFOLLOW | $O_NONBLOCK;
  op.fsFd = -1;
  const opened = yield $fsActChecked(
    op,
    outer,
    canonical,
    (name) => $fileOpenAt(op, name, flags),
    (name) => $fileOpenIn(op, name, flags),
    $fsWalkError,
  );
  if (opened !== null) return opened;
  return $handle($FileStamp, new $FileState(op.fsFd, write === true));
}

// Runs a method's operation `make(op, f)` on handle `h`: an `IoError` once
// the handle is closed. A close while operations run holds the descriptor
// open until the last one ends, so none of them reaches a descriptor that
// was closed, or reused for another file.
function $fileRun(h, make) {
  const f = $fileOf(h);
  return $fsRun((op) => $fileStep(op, f, make));
}

function* $fileStep(op, f, make) {
  if (f.fClosed) return $ioErrorText($msgFileClosed);
  f.fRunning += 1;
  const result = yield make(op, f);
  f.fRunning -= 1;
  if (f.fClosed && f.fRunning === 0) {
    // A waited close makes the close itself, to give its result.
    const idle = f.fIdle;
    if (idle !== null) {
      f.fIdle = null;
      idle(null, undefined);
    } else {
      $fileRelease(f);
    }
  }
  return result;
}

// `f.info()`: `fstat` of the held descriptor, never of a path, as one
// `FileInfo` (docs/file-handle.md, "Held identity").
function* $fileHeldInfoOp(op, f) {
  yield (cb) => $fsFstat(f.fFd, $fsBigStats, cb);
  return op.fsErr === null ? $fileInfo(op.fsVal) : $fsCodeError($fsCode(op.fsErr));
}

function $fileHeldInfo(h) {
  return $fileRun(h, (op, f) => $fileHeldInfoOp(op, f));
}

// `closed <= now f.close()` (docs/file-handle.md, "Closing"): marks the
// handle closed, waits for the operations running on it, then closes the
// descriptor once and gives the close's error. A second close gives null.
function $fileCloseWait(h) {
  const f = $fileOf(h);
  return $fsRun((op) => $fileCloseWaitOp(op, f));
}

function* $fileCloseWaitOp(op, f) {
  if (f.fClosed) return null;
  f.fClosed = true;
  if (f.fRunning > 0) {
    yield (cb) => {
      f.fIdle = cb;
    };
  }
  const fd = f.fFd;
  f.fFd = -1;
  if (fd < 0) return null;
  yield (cb) => $fsClose(fd, cb);
  return op.fsErr === null ? null : $fileCloseError($fsCode(op.fsErr));
}

// A close's error as native's (runtime/files.lsc, `closeCode`): EIO and
// EINTR are "uncertain", since the descriptor is gone and whether the data
// landed is unknown.
function $fileCloseError(code) {
  if (code === "EIO" || code === $noErrno) return $ioErrorText("uncertain: input/output error (EIO)", "uncertain");
  if (code === "EINTR") return $ioErrorText("uncertain: interrupted system call (EINTR)", "uncertain");
  if (code === "ENOSPC") return $ioErrorText("I/O failed: no space left on device (ENOSPC)", "other");
  if (code === "EDQUOT") return $ioErrorText("I/O failed: disk quota exceeded (EDQUOT)", "other");
  return $fsCodeError(code);
}

function $fileRelease(f) {
  if (f.fFd < 0) return;
  $fsCloseQuietly(f.fFd);
  f.fFd = -1;
}

// `f.readAt(offset, n)`: `n` bytes from `offset`, or fewer only at the end
// of the file; short reads are read on. The buffer grows with the bytes
// that come, never from `n` alone: a corrupt page header can ask for any
// `n`. Past 2147483647 bytes, or when node cannot allocate the buffer, the
// read is an `IoError`, never a stop. No file reaches 2^53 - 1 bytes, so
// what lies past that offset is past the end: node takes no position
// there as a `number`, and throws on one past 2^63 - 2 even as a `bigint`.
function* $fileReadAtOp(op, f, offset, n) {
  const at = $big(offset);
  let want = $big(n);
  if (at < 0n || want < 0n) return $ioErrorText($msgNegative);
  if (want > $fileMaxOffset - at) want = at < $fileMaxOffset ? $fileMaxOffset - at : 0n;
  const base = $Number(at < $fileMaxOffset ? at : 0n);
  let buffer = null;
  let u8 = null;
  let size = 0;
  let total = 0;
  while ($BigInt(total) < want) {
    if (total === size) {
      if (size >= $bytesMax) return $ioErrorText($msgOutOfMemory);
      const left = want - $BigInt(total);
      let grow = size === 0 ? $fileFirstChunk : size;
      if ($BigInt(grow) > left) grow = $Number(left);
      if (size + grow > $bytesMax) grow = $bytesMax - size;
      let nextBuffer;
      let next;
      try {
        nextBuffer = new $ArrayBufferCtor(size + grow);
        next = new $Uint8ArrayCtor(nextBuffer);
      } catch (e) {
        return $ioErrorText($msgOutOfMemory);
      }
      for (let i = 0; i < total; i++) next[i] = u8[i];
      buffer = nextBuffer;
      u8 = next;
      size += grow;
    }
    const from = total;
    const view = new $ioDataView(buffer);
    yield (cb) => $fsRead(f.fFd, view, from, size - from, base + from, cb);
    if (op.fsErr !== null) return $fsCodeError($fsCode(op.fsErr));
    const count = op.fsVal;
    if (typeof count !== "number" || count <= 0) break;
    total += count;
  }
  if (u8 === null) return $bytesMake($bytesBuffer(0, 0), 0);
  return $bytesMake(new $BytesBuf(u8, total), total);
}

// `f.writeAt(offset, bytes)`: every byte, written on after a short write.
// Past the end the file grows, and the gap reads as zeros. Never
// `O_APPEND`.
function* $fileWriteAtOp(op, f, offset, bytes) {
  const at = $big(offset);
  if (at < 0n) return $ioErrorText($msgNegative);
  if (!f.fWrite) return $ioErrorText($msgReadOnly);
  const rec = $bytesRecord(bytes);
  const n = rec.len;
  if (at + $BigInt(n) > $fileMaxOffset) return $ioErrorText($msgFailed);
  const buffer = $fsBufferOf(rec.buf.u8, n);
  const base = $Number(at);
  let done = 0;
  while (done < n) {
    const from = done;
    yield (cb) => $fsWrite(f.fFd, new $ioDataView(buffer), from, n - from, base + from, cb);
    if (op.fsErr !== null) return $fsCodeError($fsCode(op.fsErr));
    if (typeof op.fsVal !== "number" || op.fsVal <= 0) return $ioErrorText($msgFailed);
    done += op.fsVal;
  }
  return null;
}

// `f.sync()` and `f.sync(full: true)`: node's `fsync`, which libuv makes
// `F_FULLFSYNC` on macOS whatever `full:` says.
function* $fileSyncOp(op, f) {
  yield (cb) => $fsFsync(f.fFd, cb);
  return op.fsErr === null ? null : $fileSyncError(op.fsErr);
}

// `f.truncate(size)`: `ftruncate`.
function* $fileTruncateOp(op, f, size) {
  const to = $big(size);
  if (to < 0n) return $ioErrorText($msgNegative);
  if (!f.fWrite) return $ioErrorText($msgReadOnly);
  if (to > $fileMaxOffset) return $ioErrorText($msgFailed);
  yield (cb) => $fsFtruncate(f.fFd, $Number(to), cb);
  return op.fsErr === null ? null : $fsCodeError($fsCode(op.fsErr));
}

// `f.size()`: `fstat`'s size.
function* $fileSizeOp(op, f) {
  yield (cb) => $fsFstat(f.fFd, $fsBigStats, cb);
  return op.fsErr === null ? op.fsVal.size : $fsCodeError($fsCode(op.fsErr));
}

// `f.linked()`: whether the file still has a name, `fstat`'s link count
// above 0.
function* $fileLinkedOp(op, f) {
  yield (cb) => $fsFstat(f.fFd, $fsBigStats, cb);
  return op.fsErr === null ? op.fsVal.nlink > 0n : $fsCodeError($fsCode(op.fsErr));
}

// `now f.close()`: a second close does nothing (`$fileStep`).
function $fileClose(h) {
  const f = $fileOf(h);
  if (f.fClosed) return;
  f.fClosed = true;
  if (f.fRunning === 0) $fileRelease(f);
}

// `fs.syncDir(path)`: `fsync` on the directory itself, opened with
// `O_DIRECTORY` and `O_NOFOLLOW`, so that the entries made or removed in
// it last.
function $fsSyncDirError(code) {
  if (code === "ENOTDIR") return $ioErrorText($msgNotDir);
  return $fsOpenErrorText(code);
}

function* $fsSyncDirAt(op, name) {
  yield (cb) => $fsOpen(name, $O_RDONLY | $O_DIRECTORY | $O_NOFOLLOW, 0, cb);
  if (op.fsErr !== null) return $fsSyncDirError($fsCode(op.fsErr));
  const fd = op.fsVal;
  yield (cb) => $fsFsync(fd, cb);
  const err = op.fsErr;
  yield (cb) => $fsClose(fd, cb);
  return err === null ? null : $fileSyncError(err);
}

function $fsSyncDirIn(name) {
  let fd;
  try {
    fd = $fsOpenSync(name, $O_RDONLY | $O_DIRECTORY | $O_NOFOLLOW, 0);
  } catch (e) {
    return $fsSyncDirError($fsCode(e));
  }
  let result = null;
  try {
    $fsFsyncSync(fd);
  } catch (e) {
    result = $fileSyncError(e);
  }
  $fsCloseQuietly(fd);
  return result;
}

function* $fsSyncDirOp(op, c, path) {
  const prefixes = $fsChain(c, false, true);
  const canonical = yield $fsAuthorized(op, prefixes, path, null);
  if (canonical === null) return $ioErrorText(op.fsCode, op.fsKind);
  return yield $fsActChecked(
    op,
    op.fsCode,
    canonical,
    (name) => $fsSyncDirAt(op, name),
    (name) => $fsSyncDirIn(name),
    (code) => $fsSyncDirError(code),
  );
}

// S1-03: `fs.writeAtomic(path, data, mode:)`, native's flag 8 of
// `lsc_fs_write_file`. The path is checked as the writes with options
// check it, and the root of a narrowing is not replaced (`rename`'s rule).
// The data goes to a new file in the same directory, named "." and the
// name (its first 200 bytes at most, whole characters) and ".tmp-" and 16
// letters (`$fsTempName`), made with `O_CREAT|O_EXCL|O_NOFOLLOW` and
// `mode:` exactly, as `writeText(..., createNew: true, mode: m)` makes one
// (`$fsOpenForWriteAt`), or 0o666 less the umask without it. It is written
// whole, synced (`fsync`, which libuv makes `F_FULLFSYNC` on macOS),
// closed and renamed over the name, and then the directory, opened before
// any of it, is synced. Any failure before the rename removes the new file. A
// failed sync of the directory comes after the rename: the file is
// replaced, but the call fails. Node's permission model disables `fsync`,
// so there every `writeAtomic` fails with `$msgNoSync`, kind
// "unsupported", and leaves the old file as it was. Under a narrowing all
// of it runs inside one walk, synchronously, by names relative to the
// directory the walk entered, so the new file, the rename and the
// directory's sync are all in the checked directory.
function $fsAtomicTempName(name) {
  let kept = 0;
  let bytes = 0;
  const n = name.length;
  while (kept < n) {
    const unit = $codePointAt(name, kept);
    const size = unit < 0x80 ? 1 : unit < 0x800 ? 2 : unit > 0xffff ? 4 : 3;
    if (bytes + size > 200) break;
    bytes += size;
    kept += unit > 0xffff ? 2 : 1;
  }
  return "." + $cut(name, 0, kept) + ".tmp-" + $fsTempName();
}

// The directory is opened first, as native opens it, so one that cannot
// be opened for its sync fails the call before anything is written.
function* $fsWriteAtomicAt(op, canonical, buffer, n, given) {
  const slash = $fsLastSlash(canonical);
  const parent = slash <= 0 ? "/" : $cut(canonical, 0, slash);
  const name = $cut(canonical, slash + 1, canonical.length);
  const flags = given < 0 ? $writeNew : $writeNew | $writeMode;
  const bits = given < 0 ? 0o666 : given;
  yield (cb) => $fsOpen(parent, $O_RDONLY | $O_DIRECTORY | $O_NOFOLLOW, 0, cb);
  if (op.fsErr !== null) return $fsCodeError($fsCode(op.fsErr));
  const dir = op.fsVal;
  let temp = "";
  let failure = null;
  for (let attempt = 0; attempt < 64; attempt++) {
    temp = $fsJoin(parent, $fsAtomicTempName(name));
    failure = yield $fsOpenForWriteAt(op, temp, flags, bits);
    if (failure === null || failure.message !== $msgExists) break;
  }
  if (failure !== null) {
    yield (cb) => $fsClose(dir, cb);
    return failure;
  }
  const fd = op.fsFd;
  let offset = 0;
  while (offset < n) {
    const at = offset;
    yield (cb) => $fsWrite(fd, new $ioDataView(buffer), at, n - at, null, cb);
    if (op.fsErr !== null || typeof op.fsVal !== "number" || op.fsVal <= 0) {
      failure = $fsCodeError(op.fsErr === null ? $noErrno : $fsCode(op.fsErr));
      break;
    }
    offset += op.fsVal;
  }
  if (failure === null) {
    yield (cb) => $fsFsync(fd, cb);
    if (op.fsErr !== null) failure = $fileSyncError(op.fsErr);
  }
  yield (cb) => $fsClose(fd, cb);
  if (failure === null && op.fsErr !== null) failure = $fsCodeError($fsCode(op.fsErr));
  if (failure === null) {
    yield (cb) => $fsRename(temp, canonical, cb);
    if (op.fsErr !== null) failure = $fsCodeError($fsCode(op.fsErr));
  }
  if (failure !== null) {
    yield (cb) => $fsUnlink(temp, cb);
    yield (cb) => $fsClose(dir, cb);
    return failure;
  }
  yield (cb) => $fsFsync(dir, cb);
  const err = op.fsErr;
  yield (cb) => $fsClose(dir, cb);
  return err === null ? null : $fileSyncError(err);
}

function $fsWriteAtomicIn(op, name, buffer, n, given) {
  const flags = given < 0 ? $writeNew : $writeNew | $writeMode;
  const bits = given < 0 ? 0o666 : given;
  let dir;
  try {
    dir = $fsOpenSync(".", $O_RDONLY | $O_DIRECTORY | $O_NOFOLLOW, 0);
  } catch (e) {
    return $fsSyncError(e);
  }
  let temp = "";
  let failure = null;
  for (let attempt = 0; attempt < 64; attempt++) {
    temp = $fsAtomicTempName(name);
    failure = $fsOpenForWriteIn(op, temp, flags, bits);
    if (failure === null || failure.message !== $msgExists) break;
  }
  if (failure !== null) {
    $fsCloseQuietly(dir);
    return failure;
  }
  const fd = op.fsFd;
  try {
    let offset = 0;
    while (offset < n) {
      const count = $fsWriteSync(fd, new $ioDataView(buffer), offset, n - offset, null);
      if (typeof count !== "number" || count <= 0) throw $eio;
      offset += count;
    }
    $fsFsyncSync(fd);
  } catch (e) {
    failure = $fileSyncError(e);
  }
  try {
    $fsCloseSync(fd);
  } catch (e) {
    if (failure === null) failure = $fsSyncError(e);
  }
  if (failure === null) {
    try {
      $fsRenameSync(temp, name);
    } catch (e) {
      failure = $fsSyncError(e);
    }
  }
  if (failure !== null) {
    try {
      $fsUnlinkSync(temp);
    } catch (e) {
      // Already gone, or never made: nothing is left to remove.
    }
    $fsCloseQuietly(dir);
    return failure;
  }
  try {
    $fsFsyncSync(dir);
  } catch (e) {
    failure = $fileSyncError(e);
  }
  $fsCloseQuietly(dir);
  return failure;
}

function* $fsWriteAtomicOp(op, c, path, data, mode) {
  const prefixes = $fsChain(c, false, true);
  const given = $fsModeBits(mode);
  if (given === null) return $ioErrorText($msgMode);
  const roots = new $Array(0);
  const canonical = yield $fsAuthorized(op, prefixes, path, roots);
  if (canonical === null) return $ioErrorText(op.fsCode, op.fsKind);
  const outer = op.fsCode;
  const count = roots.length;
  for (let i = 0; i < count; i++) if (roots[i] === canonical) return $ioSandbox();
  // A directory at the path is refused before anything is written; the
  // rename refuses one made after this check.
  if (canonical === "/") return $ioErrorText($msgIsDir);
  $fsLstatNow(op, canonical);
  if (op.fsErr === null && (op.fsVal.mode & 0o170000n) === 0o040000n) return $ioErrorText($msgIsDir);
  let u8;
  let n;
  if ($isBytes(data)) {
    const rec = $bytesRecord(data);
    u8 = rec.buf.u8;
    n = rec.len;
  } else {
    u8 = $teEncode(data);
    n = $byteLength(u8);
  }
  const buffer = $fsBufferOf(u8, n);
  op.fsFd = -1;
  if (outer === "") return yield $fsWriteAtomicAt(op, canonical, buffer, n, given);
  return $fsConfined(op, outer, canonical, (name) => $fsWriteAtomicIn(op, name, buffer, n, given), $fsWalkError);
}

// ---------------------------------------------------------------------
// Entry points for generated code. Each returns the token its frame
// yields; the result is the task's `input`. `path`, when the call names
// one, is the path an `IoError` result carries (S1-01), as native's.
// ---------------------------------------------------------------------

function $fsRun(make, path) {
  const t = $current;
  const op = new $FsOp(t, null);
  if (typeof path === "string") op.fsPath = path;
  op.fsGen = make(op);
  $hostStart(t, true);
  $fsDrive(op);
  op.fsStarting = false;
  return op.fsDone ? $YIELD : $PARK;
}

// S1-01: an `fs` call whose path is empty (`path`, or `rename`'s `other`,
// its `to`) names no file, under a narrowing too, so it fails before it
// starts, with "the path is empty" of kind "notFound": `refuse`'s result,
// `$fsEmptyPath` but for `removeTree` (`exists` makes it itself). Native's
// `call_unless_empty`.
function $fsRunPath(make, path, refuse, other) {
  return $fsRun(path === "" || other === "" ? refuse : make, path);
}

function* $fsEmptyPath(op) {
  return $ioErrorText($msgEmptyPath, "notFound");
}

function* $fsEmptyTree(op) {
  return $treeError($msgEmptyPath, "");
}

function $fsOpReadText(c, path) {
  return $fsRunPath((op) => $fsReadTextOp(op, c, path, false), path, $fsEmptyPath);
}

function $fsOpReadTextLossy(c, path) {
  return $fsRunPath((op) => $fsReadTextOp(op, c, path, true), path, $fsEmptyPath);
}

function $fsOpWriteText(c, path, text) {
  return $fsRunPath((op) => $fsWriteTextOp(op, c, path, text), path, $fsEmptyPath);
}

function $fsOpMakeDir(c, path, mode) {
  return $fsRunPath((op) => $fsMakeDirOp(op, c, path, mode), path, $fsEmptyPath);
}

function $fsOpMakeDirs(c, path, mode) {
  return $fsRunPath((op) => $fsMakeDirsOp(op, c, path, mode), path, $fsEmptyPath);
}

function $fsOpWriteAtomic(c, path, data, mode) {
  return $fsRunPath((op) => $fsWriteAtomicOp(op, c, path, data, mode), path, $fsEmptyPath);
}

function $fsOpInfo(c, path, follow) {
  return $fsRunPath((op) => $fsInfoOp(op, c, path, follow), path, $fsEmptyPath);
}

// S2-01: neither path may be empty, and an error names the one it is
// about (`$fsCopyFileOp`); an empty one's is "".
function $fsOpCopyFile(cr, cw, from, to, overwrite) {
  // An empty `to` after a `from` is the destination's error: it names `to`,
  // as native's does.
  if (from !== "" && to === "") return $fsRun($fsEmptyPath, to);
  return $fsRunPath((op) => $fsCopyFileOp(op, cr, cw, from, to, overwrite), from, $fsEmptyPath);
}

function $fsOpExists(c, path) {
  return $fsRun((op) => $fsExistsOp(op, c, path), path);
}

function $fsOpRemove(c, path) {
  return $fsRunPath((op) => $fsRemoveOp(op, c, path), path, $fsEmptyPath);
}

function $fsOpRemoveDir(c, path) {
  return $fsRunPath((op) => $fsRemoveDirOp(op, c, path), path, $fsEmptyPath);
}

// `device` and `inode` are `fs.info`'s, or both `null`.
// `writable` is `writable:`'s `bool`.
function $fsOpRemoveTree(c, path, device, inode, writable) {
  const pin = device === null || device === undefined ? null : { dev: $big(device), ino: $big(inode) };
  const wr = writable === true ? { __proto__: null, dev: null } : null;
  return $fsRunPath((op) => $fsRemoveTreeOp(op, c, path, pin, wr), path, $fsEmptyTree);
}

function $fsOpList(c, path) {
  return $fsRunPath((op) => $fsListOp(op, c, path, false), path, $fsEmptyPath);
}

// L2.4: `fs.listRaw(dir)`, each name's exact bytes.
function $fsOpListRaw(c, path) {
  return $fsRunPath((op) => $fsListOp(op, c, path, true), path, $fsEmptyPath);
}

function $fsOpListStats(c, path) {
  return $fsRunPath((op) => $fsListStatsOp(op, c, path), path, $fsEmptyPath);
}

// See carried/fs_disk.lsc.
function $fsOpDiskStats(c, path) {
  return $fsRunPath((op) => $fsDiskStatsOp(op, c, path), path, $fsEmptyPath);
}

// `fs.aclStats(path)`, which only carried/fs_acl.lsc calls, as
// native's `lsc_fs_acl_stats`. Node has no getattrlist, so `fs.acl` is
// `unsupported` on node on every system, as native's is off macOS: never
// an empty list.
const $msgAclNode = "fs.acl reads an ACL natively on macOS only: node has no getattrlist";
function* $fsAclStatsOp(op) {
  return $ioErrorText($msgAclNode, "unsupported");
}

function $fsOpAclStats(c, path) {
  return $fsRunPath((op) => $fsAclStatsOp(op), path, $fsEmptyPath);
}

function $fsOpWriteBytes(c, path, bytes) {
  return $fsRunPath((op) => $fsWriteBytesOp(op, c, path, bytes), path, $fsEmptyPath);
}

function $fsOpWriteFile(c, path, data, createNew, mode) {
  return $fsRunPath(
    (op) => $fsWriteFileOp(op, c, path, data, createNew === true ? $writeNew : 0, mode),
    path,
    $fsEmptyPath,
  );
}

function $fsOpAppend(c, path, data, mode) {
  return $fsRunPath((op) => $fsWriteFileOp(op, c, path, data, $writeAppend, mode), path, $fsEmptyPath);
}

function $fsOpRename(c, from, to, noReplace) {
  return $fsRunPath((op) => $fsRenameOp(op, c, from, to, noReplace), from, $fsEmptyPath, to);
}

// `fs.link(existing, new)` and `fs.clone(from, to)` are native only for
// now: node has no linkat or FICLONE relative to a checked descriptor, so
// neither can be held to a narrowing as native holds it. Each is
// `unsupported` on node, with nothing made.
const $msgLinkNode = "fs.link is native only: node can't make the link under the narrowing's checks";
const $msgCloneNode = "fs.clone is native only: node has no clone of its own";
function* $fsNativeOnlyOp(op, message) {
  return $ioErrorText(message, "unsupported");
}

// Each error names the path native's does: `new` for fs.link, and `to`
// for fs.clone's `unsupported` (an empty `from` is `from`'s).
function $fsOpLink(c, from, to) {
  return $fsRunPath((op) => $fsNativeOnlyOp(op, $msgLinkNode), to, $fsEmptyPath, from);
}

function $fsOpClone(cr, cw, from, to) {
  if (from === "") return $fsRun($fsEmptyPath, from);
  return $fsRunPath((op) => $fsNativeOnlyOp(op, $msgCloneNode), to, $fsEmptyPath);
}

function $fsOpSwap(c, a, b) {
  return $fsRunPath((op) => $fsSwapOp(op, c, a, b), a, $fsEmptyPath, b);
}

function $fsOpChmod(c, path, mode) {
  return $fsRunPath((op) => $fsChmodOp(op, c, path, mode), path, $fsEmptyPath);
}

function $fsOpSetModifiedMs(c, path, ms) {
  return $fsRunPath((op) => $fsSetModifiedOp(op, c, path, ms), path, $fsEmptyPath);
}

function $fsOpTouch(c, path) {
  return $fsRunPath((op) => $fsTouchOp(op, c, path), path, $fsEmptyPath);
}

// S2-01: `dir:`, when given and not `null`, is a path: it may not be
// empty, and an error names it.
function $fsOpMakeTempDir(c, prefix, dir) {
  if (typeof dir === "string") return $fsRunPath((op) => $fsMakeTempOp(op, c, prefix, false, dir), dir, $fsEmptyPath);
  return $fsRun((op) => $fsMakeTempOp(op, c, prefix, false, null));
}

function $fsOpMakeTempFile(c, prefix, dir) {
  if (typeof dir === "string") return $fsRunPath((op) => $fsMakeTempOp(op, c, prefix, true, dir), dir, $fsEmptyPath);
  return $fsRun((op) => $fsMakeTempOp(op, c, prefix, true, null));
}

function $fsOpOpen(cr, cw, path, write, create, noFollow) {
  return $fsRunPath((op) => $fsOpenOp(op, cr, cw, path, write, create, noFollow), path, $fsEmptyPath);
}

function $fsOpSyncDir(c, path) {
  return $fsRunPath((op) => $fsSyncDirOp(op, c, path), path, $fsEmptyPath);
}

function $fileReadAt(h, offset, n) {
  return $fileRun(h, (op, f) => $fileReadAtOp(op, f, offset, n));
}

function $fileWriteAt(h, offset, bytes) {
  return $fileRun(h, (op, f) => $fileWriteAtOp(op, f, offset, bytes));
}

function $fileSync(h) {
  return $fileRun(h, (op, f) => $fileSyncOp(op, f));
}

function $fileTruncate(h, size) {
  return $fileRun(h, (op, f) => $fileTruncateOp(op, f, size));
}

function $fileSize(h) {
  return $fileRun(h, (op, f) => $fileSizeOp(op, f));
}

function $fileLinked(h) {
  return $fileRun(h, (op, f) => $fileLinkedOp(op, f));
}

// `task fs.readText(p)` and the like: the operands are already values, and
// the operation is the child's one frame.
function* $fsTask(start, c, a, b, d, e) {
  return yield start(c, a, b, d, e);
}
