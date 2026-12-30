// Browser WebRTC, microphone capture, and remote audio playback (`dom.rtc`),
// carried after jsgen-runtime-dom.js only when a page calls one of its
// operations (compiler/lsc/js.lsc's `jsLazyPageRuntimes()`, part `"rtc"`).
// Pages that never call `dom.rtc.*` carry 0 bytes of this file.
//
// Security boundary:
// 1. Fail-closed on `<script ... data-lsc-rtc="<post paths>">` (`$openRtc`
//    sets `$rtcGranted` and `$rtcFromPosts`, requiring every path to be
//    listed in `data-lsc-posts`). `dom.rtc.setAnswer(sdp)` accepts only an
//    SDP string returned whole by a `net.post` reply from one of those paths
//    (raw reply body or JSON string value), pinning WebRTC egress to peers
//    the server chose.
// 2. `dom.rtc.openMic()` is gesture-gated via `$pageClickAt` (within 5 s of a
//    click the loop took, once a click), matching `dom.notify.ask()`.
// 3. Single active PeerConnection / DataChannel / detached `<audio>` element
//    per island; every browser built-in is captured at load and called through
//    `$apply`; no raw JS object crosses into LightScript.
// 4. Bounded event queue (`$PageFeed` cap 256) with explicit binary-message
//    notice (`"dc:binary:<byte_len>"`). Overflow past 256 is reported as
//    `"dc:dropped:<n>"`; `close()` and a new `createOffer()` discard events not
//    yet taken.
// 5. `$islandOnEnd($rtcShutdown)` stops mic tracks, closes PC/DC, clears remote
//    `<audio>` `srcObject`, clears any pending ICE timer, and closes the feed.

const $rtcDevices = $statusNavigator === undefined || $statusNavigator === null ? null : $statusNavigator.mediaDevices || null;
const $rtcGetUserMedia =
  $rtcDevices !== null && typeof $rtcDevices.getUserMedia === "function" ? $rtcDevices.getUserMedia : null;
const $rtcStreamCtor = typeof globalThis.MediaStream === "function" ? globalThis.MediaStream : null;
const $rtcStreamP = $mProto("MediaStream");
const $rtcStreamAudioTracks = $mMethod($rtcStreamP, "getAudioTracks");
const $rtcStreamAllTracks = $mMethod($rtcStreamP, "getTracks");
const $rtcTrackP = $mProto("MediaStreamTrack");
const $rtcTrackStop = $mMethod($rtcTrackP, "stop");
const $rtcTrackEnabledSet = $mSetter($rtcTrackP, "enabled");

const $rtcPcCtor = typeof globalThis.RTCPeerConnection === "function" ? globalThis.RTCPeerConnection : null;
const $rtcPcP = $mProto("RTCPeerConnection");
const $rtcPcAddTrack = $mMethod($rtcPcP, "addTrack");
const $rtcPcAddTransceiver = $mMethod($rtcPcP, "addTransceiver");
const $rtcPcCreateDc = $mMethod($rtcPcP, "createDataChannel");
const $rtcPcCreateOffer = $mMethod($rtcPcP, "createOffer");
const $rtcPcSetLocal = $mMethod($rtcPcP, "setLocalDescription");
const $rtcPcSetRemote = $mMethod($rtcPcP, "setRemoteDescription");
const $rtcPcClose = $mMethod($rtcPcP, "close");
const $rtcPcConnState = $mGetter($rtcPcP, "connectionState");
const $rtcPcIceState = $mGetter($rtcPcP, "iceGatheringState");
const $rtcPcLocalDesc = $mGetter($rtcPcP, "localDescription");
const $rtcDescSdp = $mGetter($mProto("RTCSessionDescription"), "sdp");

const $rtcDcP = $mProto("RTCDataChannel");
const $rtcDcReadyState = $mGetter($rtcDcP, "readyState");
const $rtcDcSend = $mMethod($rtcDcP, "send");
const $rtcDcClose = $mMethod($rtcDcP, "close");

const $rtcTrackEvP = $mProto("RTCTrackEvent");
const $rtcTrackEvStreams = $mGetter($rtcTrackEvP, "streams");
const $rtcTrackEvTrack = $mGetter($rtcTrackEvP, "track");
const $rtcIceEvCand = $mGetter($mProto("RTCPeerConnectionIceEvent"), "candidate");
const $rtcMsgEvData = $mGetter($mProto("MessageEvent"), "data");
const $rtcAbLen = $mGetter($mProto("ArrayBuffer"), "byteLength");
const $rtcDvLen = $mGetter($mProto("DataView"), "byteLength");
const $rtcTaProto =
  typeof globalThis.Uint8Array === "function" ? $ObjectGetPrototypeOf(globalThis.Uint8Array.prototype) : null;
const $rtcTaLen = $rtcTaProto !== null ? $mGetter($rtcTaProto, "byteLength") : undefined;
const $rtcBlobSize = $mGetter($mProto("Blob"), "size");
const $rtcErrName = $mGetter($mProto("DOMException"), "name");
const $rtcPromiseThen = $mMethod($mProto("Promise"), "then");

const $rtcMediaP = $mProto("HTMLMediaElement");
const $rtcMediaSrcObjectSet = $mSetter($rtcMediaP, "srcObject");
const $rtcMediaVolumeSet = $mSetter($rtcMediaP, "volume");
const $rtcMediaMutedSet = $mSetter($rtcMediaP, "muted");
const $rtcMediaAutoplaySet = $mSetter($rtcMediaP, "autoplay");
const $rtcMediaPlay = $mMethod($rtcMediaP, "play");
const $rtcMediaPause = $mMethod($rtcMediaP, "pause");
const $rtcPlaysInlineSet = $mSetter($mProto("HTMLAudioElement"), "playsInline") || $mSetter($rtcMediaP, "playsInline");

// Bounded ICE gathering fallback for non-trickle HTTP SDP exchange: prevents
// `createOffer` from hanging forever on a slow or unroutable interface by
// falling back to the current `pc.localDescription.sdp`. Always cleared on
// ICE completion, `close()`, cancellation, or island teardown.
const $rtcIceTimeoutMs = 2000;

// Bounded event queue for `dom.rtc.next()`, backed by the shared `$PageFeed`.
// Overflow past 256 is reported as `"dc:dropped:<n>"`; `close()` and a new
// `createOffer()` discard events not yet taken.
const $rtcFeed = new $PageFeed("dom.rtc.next", 256, "dc:dropped:");

// Answer SDPs returned whole by `net.post` replies from `data-lsc-rtc` paths
// (ring of 64 entries, each up to 256 KiB): either the raw reply body
// (`application/sdp`) or any string value in a JSON reply (`{"sdp": "..."}`).
const $rtcSdpMaxLen = 262144;
const $rtcSdpRing = new $TextRing(64);

function $rtcSdpKeep(s) {
  if (typeof s !== "string" || s.length === 0 || s.length > $rtcSdpMaxLen) return;
  $ringKeep($rtcSdpRing, s);
}

function $rtcSawReply(text) {
  if (typeof text !== "string" || text.length === 0 || text.length > 1048576) return;
  $rtcSdpKeep(text);
  $textSawReply(text, $rtcSdpKeep);
}

function $rtcSdpKnown(sdp) {
  return $ringHas($rtcSdpRing, sdp, true);
}

$rtcOnReply = $rtcSawReply;

let $rtcClosed = false;
let $rtcGen = 0;
let $rtcMicGen = 0;
let $rtcMicStream = null;
let $rtcMicTracks = [];
let $rtcPc = null;
let $rtcPcOnState = null;
let $rtcPcOnTrack = null;
let $rtcDc = null;
let $rtcDcOnOpen = null;
let $rtcDcOnMsg = null;
let $rtcDcOnClose = null;
let $rtcIceCancel = null;
let $rtcAudio = null;
let $rtcVolume = 1;
let $rtcAudioMuted = false;

function $rtcCheckGrant(what) {
  if ($domState === 3) return $ioErrorMake(what + ": " + $domStoppedWhy(), "sandbox");
  if (!$rtcGranted) {
    return $ioErrorMake(
      what + ": the page grants no WebRTC: give this module's script data-lsc-rtc=\"<post paths>\"",
      "sandbox"
    );
  }
  return null;
}

function $rtcErrorKind(e) {
  let name = "";
  if (e !== null && typeof e === "object") {
    if ($rtcErrName !== undefined) {
      try {
        const v = $apply($rtcErrName, e, []);
        if (typeof v === "string") name = v;
      } catch (x) {
        // Not a DOMException instance.
      }
    }
    if (name === "" && typeof e.name === "string") name = e.name;
  }
  if (name === "NotAllowedError" || name === "PermissionDeniedError" || name === "SecurityError") return "permission";
  if (name === "NotFoundError" || name === "DevicesNotFoundError") return "notFound";
  if (name === "NotSupportedError") return "unsupported";
  return "other";
}

function $rtcStopTrackList(list) {
  if (list === null || list === undefined) return;
  const n = list.length;
  for (let i = 0; i < n; i++) {
    const tr = list[i];
    if (tr !== null && tr !== undefined && $rtcTrackStop !== null) {
      try {
        $apply($rtcTrackStop, tr, []);
      } catch (e) {
        // Track already ended or stopped.
      }
    }
  }
}

function $rtcStopStream(stream) {
  if (stream === null || stream === undefined) return;
  const getter = $rtcStreamAllTracks !== null ? $rtcStreamAllTracks : $rtcStreamAudioTracks;
  if (getter !== null) {
    try {
      $rtcStopTrackList($apply(getter, stream, []));
    } catch (e) {
      // Ignore cleanup errors on already-ended streams.
    }
  }
}

function $rtcStopMicTracks() {
  const tracks = $rtcMicTracks;
  const stream = $rtcMicStream;
  $rtcMicTracks = [];
  $rtcMicStream = null;
  $rtcStopTrackList(tracks);
  $rtcStopStream(stream);
}

function $rtcReadPcState(pc) {
  if (pc === null || $rtcPcConnState === undefined) return "closed";
  try {
    const s = $apply($rtcPcConnState, pc, []);
    if (s === "new" || s === "connecting" || s === "connected" || s === "disconnected" || s === "failed" || s === "closed") {
      return s;
    }
  } catch (e) {
    // Fall through to closed.
  }
  return "closed";
}

function $rtcReadIceState(pc) {
  if (pc === null || $rtcPcIceState === undefined) return "complete";
  try {
    const s = $apply($rtcPcIceState, pc, []);
    if (typeof s === "string") return s;
  } catch (e) {
    // Fall through.
  }
  return "complete";
}

function $rtcReadSdp(desc) {
  if (desc === null || desc === undefined || typeof desc !== "object") return "";
  if ($rtcDescSdp !== undefined) {
    try {
      const s = $apply($rtcDescSdp, desc, []);
      if (typeof s === "string") return s;
    } catch (e) {
      // Plain RTCSessionDescriptionInit dictionary: read `.sdp`.
    }
  }
  return typeof desc.sdp === "string" ? desc.sdp : "";
}

function $rtcEnsureAudio() {
  if ($rtcAudio !== null) return $rtcAudio;
  if ($mCreateEl === null || $domDocument === undefined || $domDocument === null) return null;
  const el = $apply($mCreateEl, $domDocument, ["audio"]);
  if ($rtcMediaAutoplaySet !== undefined) $apply($rtcMediaAutoplaySet, el, [true]);
  if ($domSetAttribute !== null) $apply($domSetAttribute, el, ["playsinline", ""]);
  if ($rtcPlaysInlineSet !== undefined) $apply($rtcPlaysInlineSet, el, [true]);
  else el.playsInline = true;
  if ($rtcMediaVolumeSet !== undefined) $apply($rtcMediaVolumeSet, el, [$rtcVolume]);
  if ($rtcMediaMutedSet !== undefined) $apply($rtcMediaMutedSet, el, [$rtcAudioMuted]);
  $rtcAudio = el;
  return el;
}

function $rtcClearAudio(dropElement) {
  const el = $rtcAudio;
  if (dropElement) $rtcAudio = null;
  if (el === null) return;
  if ($rtcMediaPause !== null) {
    try {
      $apply($rtcMediaPause, el, []);
    } catch (e) {
      // Ignore pause errors during teardown.
    }
  }
  if ($rtcMediaSrcObjectSet !== undefined) {
    try {
      $apply($rtcMediaSrcObjectSet, el, [null]);
    } catch (e) {
      // Ignore srcObject clear errors during teardown.
    }
  }
}

function $rtcDetachDc() {
  const dc = $rtcDc;
  const onOpen = $rtcDcOnOpen;
  const onMsg = $rtcDcOnMsg;
  const onClose = $rtcDcOnClose;
  $rtcDc = null;
  $rtcDcOnOpen = null;
  $rtcDcOnMsg = null;
  $rtcDcOnClose = null;
  if (dc === null) return;
  if ($mUnlisten !== null) {
    try {
      if (onOpen !== null) $apply($mUnlisten, dc, ["open", onOpen]);
      if (onMsg !== null) $apply($mUnlisten, dc, ["message", onMsg]);
      if (onClose !== null) $apply($mUnlisten, dc, ["close", onClose]);
    } catch (e) {
      // Ignore listener removal errors.
    }
  }
  if ($rtcDcClose !== null) {
    try {
      $apply($rtcDcClose, dc, []);
    } catch (e) {
      // Ignore close errors.
    }
  }
}

function $rtcClosePc() {
  $rtcGen++;
  if ($rtcIceCancel !== null) {
    const cancel = $rtcIceCancel;
    $rtcIceCancel = null;
    cancel();
  }
  $rtcDetachDc();
  const pc = $rtcPc;
  const onState = $rtcPcOnState;
  const onTrack = $rtcPcOnTrack;
  $rtcPc = null;
  $rtcPcOnState = null;
  $rtcPcOnTrack = null;
  if (pc !== null) {
    if ($mUnlisten !== null) {
      try {
        if (onState !== null) $apply($mUnlisten, pc, ["connectionstatechange", onState]);
        if (onTrack !== null) $apply($mUnlisten, pc, ["track", onTrack]);
      } catch (e) {
        // Ignore listener removal errors.
      }
    }
    if ($rtcPcClose !== null) {
      try {
        $apply($rtcPcClose, pc, []);
      } catch (e) {
        // Ignore close errors.
      }
    }
  }
  $rtcClearAudio(false);
}

function $rtcBinaryLength(data) {
  if (data === null || data === undefined || typeof data !== "object") return 0;
  if ($rtcAbLen !== undefined) {
    try {
      const n = $apply($rtcAbLen, data, []);
      if (typeof n === "number" && n >= 0) return n;
    } catch (e) {
      // Not an ArrayBuffer.
    }
  }
  if ($rtcTaLen !== undefined) {
    try {
      const n = $apply($rtcTaLen, data, []);
      if (typeof n === "number" && n >= 0) return n;
    } catch (e) {
      // Not a TypedArray.
    }
  }
  if ($rtcDvLen !== undefined) {
    try {
      const n = $apply($rtcDvLen, data, []);
      if (typeof n === "number" && n >= 0) return n;
    } catch (e) {
      // Not a DataView.
    }
  }
  if ($rtcBlobSize !== undefined) {
    try {
      const n = $apply($rtcBlobSize, data, []);
      if (typeof n === "number" && n >= 0) return n;
    } catch (e) {
      // Not a Blob.
    }
  }
  return 0;
}

function $rtcFeedPut(value) {
  if ($rtcClosed) return;
  $feedPut($rtcFeed, value);
}

function $rtcTearDown(dropAudio) {
  $rtcMicGen++;
  $rtcClosePc();
  $rtcStopMicTracks();
  if (dropAudio) $rtcClearAudio(true);
  $rtcClosed = true;
  $feedClear($rtcFeed);
  if ($rtcFeed.waiter !== null) {
    const w = $rtcFeed.waiter;
    $rtcFeed.waiter = null;
    $pageResume(w, null);
  }
}

function $rtcShutdown() {
  $rtcTearDown(true);
}
$islandOnEnd($rtcShutdown);

function $rtcResumeSafe(w, value) {
  try {
    if (w.task !== null) $pageResume(w, value);
  } catch (e) {
    $stop(e, null, "lsc");
    $flush();
    $sliceIdle();
  }
}

// 1. Microphone capture, gesture-gated via `$pageClickAt`.
function $rtcOpenMic() {
  const t = $current;
  const what = "dom.rtc.openMic";
  const clickAt = $pageClickAt;
  $pageClickAt = -1;
  const refused = $rtcCheckGrant(what);
  if (refused !== null) {
    t.input = refused;
    return $RESUME;
  }
  const since = $pageNowMs() - clickAt;
  if (clickAt < 0 || !(since >= 0 && since <= 5000)) {
    t.input = $ioErrorMake(
      what + ": the browser opens the microphone only for a click: call within 5 s of a click the loop took, once a click",
      "sandbox"
    );
    return $RESUME;
  }
  if ($rtcDevices === null || $rtcGetUserMedia === null) {
    t.input = $ioErrorMake(what + ": this browser has no microphone capture", "unsupported");
    return $RESUME;
  }
  let p;
  try {
    p = $apply($rtcGetUserMedia, $rtcDevices, [{ __proto__: null, audio: true }]);
  } catch (e) {
    t.input = $ioErrorMake(what + ": the browser refused: " + $errorText(e), $rtcErrorKind(e));
    return $RESUME;
  }
  const gen = ++$rtcMicGen;
  const w = new $PageWait(t, null);
  $rtcMicOpened(w, p, gen);
  return $pagePark(w);
}

async function $rtcMicOpened(w, p, gen) {
  const what = "dom.rtc.openMic";
  let stream;
  try {
    stream = await p;
  } catch (e) {
    $rtcResumeSafe(w, $ioErrorMake(what + ": the browser refused: " + $errorText(e), $rtcErrorKind(e)));
    return;
  }
  if ($domState === 3 || gen !== $rtcMicGen) {
    $rtcStopStream(stream);
    $rtcResumeSafe(w, $ioErrorMake(what + ": closed while opening microphone", "other"));
    return;
  }
  let raw = null;
  const getter = $rtcStreamAudioTracks !== null ? $rtcStreamAudioTracks : $rtcStreamAllTracks;
  if (getter !== null && stream !== null && stream !== undefined) {
    try {
      raw = $apply(getter, stream, []);
    } catch (e) {
      $rtcStopStream(stream);
      $rtcResumeSafe(w, $ioErrorMake(what + ": could not read audio tracks: " + $errorText(e), "other"));
      return;
    }
  }
  const tracks = [];
  if (raw !== null && raw !== undefined) {
    for (let i = 0; i < raw.length; i++) {
      if (raw[i] !== null && raw[i] !== undefined) tracks[tracks.length] = raw[i];
    }
  }
  if (tracks.length === 0) {
    $rtcStopStream(stream);
    $rtcResumeSafe(w, $ioErrorMake(what + ": the browser returned no audio track", "other"));
    return;
  }
  $rtcStopMicTracks();
  $rtcMicStream = stream;
  $rtcMicTracks = tracks;
  $rtcResumeSafe(w, null);
}

function $rtcSetMicMuted(muted) {
  const what = "dom.rtc.setMicMuted";
  const refused = $rtcCheckGrant(what);
  if (refused !== null) return refused;
  if ($rtcMicTracks.length === 0) {
    return $ioErrorMake(what + ": no open microphone track: call dom.rtc.openMic first", "other");
  }
  if ($rtcTrackEnabledSet === undefined) {
    return $ioErrorMake(what + ": this browser has no MediaStreamTrack.enabled", "unsupported");
  }
  const enabled = muted !== true;
  try {
    for (let i = 0; i < $rtcMicTracks.length; i++) {
      $apply($rtcTrackEnabledSet, $rtcMicTracks[i], [enabled]);
    }
  } catch (e) {
    return $ioErrorMake(what + ": the browser refused: " + $errorText(e), "other");
  }
  return null;
}

function $rtcStopMic() {
  $rtcMicGen++;
  $rtcStopMicTracks();
  return null;
}

// 2. PeerConnection, non-trickle ICE gathering, SDP, and optional data channel.
function $rtcWaitIce(pc, gen) {
  if ($rtcReadIceState(pc) === "complete") return;
  return new $Promise((resolve) => {
    let done = false;
    let timer = null;
    const onState = () => {
      if (gen !== $rtcGen || $rtcPc !== pc || $rtcReadIceState(pc) === "complete") finish();
    };
    const onCand = (ev) => {
      if (gen !== $rtcGen || $rtcPc !== pc) {
        finish();
        return;
      }
      let cand = null;
      if (ev !== null && ev !== undefined) {
        if ($rtcIceEvCand !== undefined) {
          try {
            cand = $apply($rtcIceEvCand, ev, []);
          } catch (e) {
            cand = ev.candidate;
          }
        } else {
          cand = ev.candidate;
        }
      }
      if (cand === null || cand === undefined) finish();
    };
    const finish = () => {
      if (done) return;
      done = true;
      if (timer !== null) {
        const id = timer;
        timer = null;
        try {
          $apply($clearTimeout, $mGlobal, [id]);
        } catch (e) {
          // Ignore timer clear errors.
        }
      }
      if ($rtcIceCancel === finish) $rtcIceCancel = null;
      if ($mUnlisten !== null) {
        try {
          $apply($mUnlisten, pc, ["icegatheringstatechange", onState]);
          $apply($mUnlisten, pc, ["icecandidate", onCand]);
        } catch (e) {
          // Ignore listener removal errors.
        }
      }
      resolve();
    };
    $rtcIceCancel = finish;
    if ($mListen !== null) {
      try {
        $apply($mListen, pc, ["icegatheringstatechange", onState]);
        $apply($mListen, pc, ["icecandidate", onCand]);
      } catch (e) {
        finish();
        return;
      }
    }
    if ($rtcReadIceState(pc) === "complete") {
      finish();
      return;
    }
    timer = $apply($setTimeout, $mGlobal, [finish, $rtcIceTimeoutMs]);
  });
}

function $rtcBindRemote(ev, pc, gen) {
  if (gen !== $rtcGen || $rtcPc !== pc || $domState === 3) return;
  let remote = null;
  if ($rtcTrackEvStreams !== undefined) {
    try {
      const streams = $apply($rtcTrackEvStreams, ev, []);
      if (streams !== null && streams !== undefined && streams.length > 0) remote = streams[0];
    } catch (e) {
      // Fallback below.
    }
  }
  if (remote === null && ev !== null && ev !== undefined && ev.streams !== undefined && ev.streams !== null && ev.streams.length > 0) {
    remote = ev.streams[0];
  }
  if (remote === null && $rtcStreamCtor !== null) {
    let track = null;
    if ($rtcTrackEvTrack !== undefined) {
      try {
        track = $apply($rtcTrackEvTrack, ev, []);
      } catch (e) {
        track = ev && ev.track ? ev.track : null;
      }
    } else if (ev !== null && ev !== undefined && ev.track) {
      track = ev.track;
    }
    if (track !== null) {
      try {
        remote = new $rtcStreamCtor([track]);
      } catch (e) {
        remote = null;
      }
    }
  }
  if (remote === null) return;
  const audio = $rtcEnsureAudio();
  if (audio === null || $rtcMediaSrcObjectSet === undefined) return;
  try {
    $apply($rtcMediaSrcObjectSet, audio, [remote]);
  } catch (e) {
    return;
  }
  if ($rtcMediaPlay !== null) {
    try {
      const p = $apply($rtcMediaPlay, audio, []);
      // Ignore benign playback interruption (e.g., AbortError if replaced or stopped).
      if (p !== null && p !== undefined && typeof p === "object" && $rtcPromiseThen !== null) {
        $apply($rtcPromiseThen, p, [undefined, () => {}]);
      }
    } catch (e) {
      // Ignore synchronous playback refusal; `remote:ready` still notifies the app.
    }
  }
  $rtcFeedPut("remote:ready");
}

function $rtcCreateOffer(dcLabel) {
  const t = $current;
  const what = "dom.rtc.createOffer";
  const refused = $rtcCheckGrant(what);
  if (refused !== null) {
    t.input = refused;
    return $RESUME;
  }
  if ($rtcPcCtor === null || $rtcPcCreateOffer === null || $rtcPcSetLocal === null) {
    t.input = $ioErrorMake(what + ": this browser has no WebRTC (RTCPeerConnection)", "unsupported");
    return $RESUME;
  }
  // Single active session per island: close any previous PC/DC/audio while
  // keeping an already-open local mic track attached for the new offer.
  $rtcClosePc();
  $rtcClosed = false;
  $feedClear($rtcFeed);
  const gen = ++$rtcGen;
  let pc;
  try {
    pc = new $rtcPcCtor();
  } catch (e) {
    t.input = $ioErrorMake(what + ": the browser refused: " + $errorText(e), "other");
    return $RESUME;
  }
  $rtcPc = pc;
  const onState = () => {
    if (gen !== $rtcGen || $rtcPc !== pc) return;
    $rtcFeedPut("state:" + $rtcReadPcState(pc));
  };
  const onTrack = (ev) => $rtcBindRemote(ev, pc, gen);
  $rtcPcOnState = onState;
  $rtcPcOnTrack = onTrack;
  if ($mListen !== null) {
    try {
      $apply($mListen, pc, ["connectionstatechange", onState]);
      $apply($mListen, pc, ["track", onTrack]);
    } catch (e) {
      $rtcClosePc();
      t.input = $ioErrorMake(what + ": the browser refused: " + $errorText(e), "other");
      return $RESUME;
    }
  }
  try {
    if ($rtcMicTracks.length > 0) {
      if ($rtcPcAddTrack === null) {
        $rtcClosePc();
        t.input = $ioErrorMake(what + ": this browser has no RTCPeerConnection.addTrack", "unsupported");
        return $RESUME;
      }
      for (let i = 0; i < $rtcMicTracks.length; i++) {
        $apply($rtcPcAddTrack, pc, $rtcMicStream !== null ? [$rtcMicTracks[i], $rtcMicStream] : [$rtcMicTracks[i]]);
      }
    } else if ($rtcPcAddTransceiver !== null) {
      // Ensure the offer always includes an `m=audio` section even when no mic
      // track is open yet (recvonly remote audio).
      $apply($rtcPcAddTransceiver, pc, ["audio", { __proto__: null, direction: "recvonly" }]);
    }
    if (dcLabel !== "") {
      if ($rtcPcCreateDc === null) {
        $rtcClosePc();
        t.input = $ioErrorMake(what + ": this browser has no RTCPeerConnection.createDataChannel", "unsupported");
        return $RESUME;
      }
      const dc = $apply($rtcPcCreateDc, pc, [dcLabel]);
      $rtcDc = dc;
      const onOpen = () => {
        if (gen === $rtcGen && $rtcDc === dc) $rtcFeedPut("dc:open");
      };
      const onMsg = (ev) => {
        if (gen !== $rtcGen || $rtcDc !== dc) return;
        let data = null;
        if ($rtcMsgEvData !== undefined) {
          try {
            data = $apply($rtcMsgEvData, ev, []);
          } catch (e) {
            data = ev && ev.data !== undefined ? ev.data : null;
          }
        } else if (ev !== null && ev !== undefined) {
          data = ev.data;
        }
        if (typeof data === "string") $rtcFeedPut("dc:msg:" + data);
        else $rtcFeedPut("dc:binary:" + $rtcBinaryLength(data));
      };
      const onClose = () => {
        if (gen === $rtcGen && $rtcDc === dc) $rtcFeedPut("dc:close");
      };
      $rtcDcOnOpen = onOpen;
      $rtcDcOnMsg = onMsg;
      $rtcDcOnClose = onClose;
      if ($mListen !== null) {
        $apply($mListen, dc, ["open", onOpen]);
        $apply($mListen, dc, ["message", onMsg]);
        $apply($mListen, dc, ["close", onClose]);
      }
    }
  } catch (e) {
    $rtcClosePc();
    t.input = $ioErrorMake(what + ": the browser refused: " + $errorText(e), "other");
    return $RESUME;
  }
  const w = new $PageWait(t, () => {
    if (gen === $rtcGen && $rtcIceCancel !== null) {
      const cancel = $rtcIceCancel;
      $rtcIceCancel = null;
      cancel();
    }
  });
  $rtcRunOffer(w, pc, gen);
  return $pagePark(w);
}

async function $rtcRunOffer(w, pc, gen) {
  const what = "dom.rtc.createOffer";
  let offer;
  try {
    offer = await $apply($rtcPcCreateOffer, pc, []);
  } catch (e) {
    $rtcResumeSafe(w, $ioErrorMake(what + ": createOffer failed: " + $errorText(e), "other"));
    return;
  }
  if ($domState === 3 || gen !== $rtcGen || $rtcPc !== pc) {
    $rtcResumeSafe(w, $ioErrorMake(what + ": closed while creating offer", "other"));
    return;
  }
  try {
    await $apply($rtcPcSetLocal, pc, [offer]);
  } catch (e) {
    $rtcResumeSafe(w, $ioErrorMake(what + ": setLocalDescription failed: " + $errorText(e), "other"));
    return;
  }
  if ($domState === 3 || gen !== $rtcGen || $rtcPc !== pc) {
    $rtcResumeSafe(w, $ioErrorMake(what + ": closed while setting local description", "other"));
    return;
  }
  await $rtcWaitIce(pc, gen);
  if ($domState === 3 || gen !== $rtcGen || $rtcPc !== pc) {
    $rtcResumeSafe(w, $ioErrorMake(what + ": closed while gathering ICE candidates", "other"));
    return;
  }
  let desc = null;
  if ($rtcPcLocalDesc !== undefined) {
    try {
      desc = $apply($rtcPcLocalDesc, pc, []);
    } catch (e) {
      desc = null;
    }
  }
  const sdp = $rtcReadSdp(desc);
  if (sdp === "") {
    $rtcResumeSafe(w, $ioErrorMake(what + ": local description has no SDP", "other"));
    return;
  }
  $rtcResumeSafe(w, sdp);
}

function $rtcSetAnswer(sdp) {
  const t = $current;
  const what = "dom.rtc.setAnswer";
  const refused = $rtcCheckGrant(what);
  if (refused !== null) {
    t.input = refused;
    return $RESUME;
  }
  if (sdp === "") {
    t.input = $ioErrorMake(what + ": answer SDP is empty", "invalid");
    return $RESUME;
  }
  if (!$rtcSdpKnown(sdp)) {
    t.input = $ioErrorMake(what + ": answer SDP must come whole from a data-lsc-rtc net.post reply", "sandbox");
    return $RESUME;
  }
  if ($rtcPc === null) {
    t.input = $ioErrorMake(what + ": no active peer connection: call dom.rtc.createOffer first", "invalid");
    return $RESUME;
  }
  if ($rtcPcSetRemote === null) {
    t.input = $ioErrorMake(what + ": this browser has no setRemoteDescription", "unsupported");
    return $RESUME;
  }
  const pc = $rtcPc;
  const gen = $rtcGen;
  const w = new $PageWait(t, null);
  $rtcRunAnswer(w, pc, sdp, gen);
  return $pagePark(w);
}

async function $rtcRunAnswer(w, pc, sdp, gen) {
  const what = "dom.rtc.setAnswer";
  try {
    await $apply($rtcPcSetRemote, pc, [{ __proto__: null, type: "answer", sdp }]);
  } catch (e) {
    $rtcResumeSafe(w, $ioErrorMake(what + ": setRemoteDescription failed: " + $errorText(e), "other"));
    return;
  }
  if ($domState === 3 || gen !== $rtcGen || $rtcPc !== pc) {
    $rtcResumeSafe(w, $ioErrorMake(what + ": closed while applying answer", "other"));
    return;
  }
  $rtcResumeSafe(w, null);
}

function $rtcState() {
  if ($domState === 3 || !$rtcGranted || $rtcPc === null) return "closed";
  return $rtcReadPcState($rtcPc);
}

function $rtcNext() {
  const t = $current;
  if ($domState === 3 || !$rtcGranted || $rtcClosed) {
    t.input = null;
    return $RESUME;
  }
  return $feedNext($rtcFeed);
}

function $rtcSend(text) {
  const what = "dom.rtc.send";
  const refused = $rtcCheckGrant(what);
  if (refused !== null) return refused;
  if ($rtcDc === null) {
    return $ioErrorMake(what + ": no data channel: pass a non-empty label to dom.rtc.createOffer", "invalid");
  }
  let ready = "";
  if ($rtcDcReadyState !== undefined) {
    try {
      const r = $apply($rtcDcReadyState, $rtcDc, []);
      if (typeof r === "string") ready = r;
    } catch (e) {
      ready = "";
    }
  }
  if (ready !== "open") {
    return $ioErrorMake(what + ": data channel is not open (state: " + (ready === "" ? "unknown" : ready) + ")", "invalid");
  }
  if ($rtcDcSend === null) {
    return $ioErrorMake(what + ": this browser has no RTCDataChannel.send", "unsupported");
  }
  try {
    $apply($rtcDcSend, $rtcDc, [text]);
  } catch (e) {
    return $ioErrorMake(what + ": the browser refused: " + $errorText(e), "other");
  }
  return null;
}

function $rtcClose() {
  $rtcTearDown(false);
  return null;
}

// 3. Detached remote `<audio>` controls.
function $rtcSetVolume(pct) {
  const what = "dom.rtc.setVolume";
  const refused = $rtcCheckGrant(what);
  if (refused !== null) return refused;
  let v;
  if (typeof pct === "bigint") {
    if (pct < 0n || pct > 100n) return $ioErrorMake(what + ": volume must be 0 to 100", "invalid");
    v = $Number(pct);
  } else if (typeof pct === "number") {
    if (!(pct >= 0 && pct <= 100) || pct % 1 !== 0) return $ioErrorMake(what + ": volume must be 0 to 100", "invalid");
    v = pct;
  } else {
    return $ioErrorMake(what + ": volume must be 0 to 100", "invalid");
  }
  $rtcVolume = v / 100;
  if ($rtcAudio !== null && $rtcMediaVolumeSet !== undefined) {
    try {
      $apply($rtcMediaVolumeSet, $rtcAudio, [$rtcVolume]);
    } catch (e) {
      return $ioErrorMake(what + ": the browser refused: " + $errorText(e), "other");
    }
  }
  return null;
}

function $rtcSetAudioMuted(muted) {
  const what = "dom.rtc.setAudioMuted";
  const refused = $rtcCheckGrant(what);
  if (refused !== null) return refused;
  $rtcAudioMuted = muted === true;
  if ($rtcAudio !== null && $rtcMediaMutedSet !== undefined) {
    try {
      $apply($rtcMediaMutedSet, $rtcAudio, [$rtcAudioMuted]);
    } catch (e) {
      return $ioErrorMake(what + ": the browser refused: " + $errorText(e), "other");
    }
  }
  return null;
}
