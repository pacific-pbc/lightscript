//! `kind_of!()`: the text of a LightScript function `kindOf(e: IoError) ->
//! String`, which names `e`'s member by the word its `kind` field gave
//! before `IoError` became a family of members. A test
//! program that printed `e.kind` calls `kindOf(e)`, so its expected output
//! stays: `concat!(r#"...program..."#, kind_of!())`.
//!
//! A test file loads it with `#[macro_use] #[path = "support/kind_of.rs"]
//! mod kind_of;` before its first use.

macro_rules! kind_of {
    () => {
        r#"
// The kind word of `e`'s member, as this program's output names it.
fn kindOf(e: IoError) -> str:
  if e:
    | is NotFoundError: "notFound"
    | is ExistsError: "exists"
    | is PermissionError: "permission"
    | is SandboxError: "sandbox"
    | is IsDirError: "isDir"
    | is NotDirError: "notDir"
    | is NotEmptyError: "notEmpty"
    | is IsLinkError: "isLink"
    | is CrossDeviceError: "crossDevice"
    | is UnsupportedError: "unsupported"
    | is InvalidError: "invalid"
    | is TooLargeError: "tooLarge"
    | is TimedOutError: "timedOut"
    | is RefusedError: "refused"
    | is ClosedError: "closed"
    | is UnreachableError: "unreachable"
    | is AddressInUseError: "addressInUse"
    | is HostNotFoundError: "hostNotFound"
    | is InvalidDataError: "invalidData"
    | else: "other"
"#
    };
}
