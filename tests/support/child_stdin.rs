//! Writing a test's input to a child's standard input, where the child may
//! exit before it reads all of it.
//! A program under test that refuses its input, or that ends on a signal
//! the test sends, closes the pipe's reading end, and a write after that
//! meets EPIPE (Rust's `BrokenPipe`). That is no failure of the program:
//! what each test checks is its output and status. tests/stdin_path.rs
//! flaked 9 times in 24 hours on exactly that write.
//!
//! Only for input a test feeds to the program under test. A write that
//! must reach a live process, such as a poke a test waits on, or data a
//! tool must read whole, such as openssl's, keeps its `unwrap`: there a
//! closed pipe is the failure. Such writes include whole reads by openssl
//! (tests/l8_tls_roots.rs), `gzip -9` (tests/lib_icons.rs) and
//! `ssh-keygen` (tests/serving.rs), and pokes a waiting program reads
//! (tests/l8_tls_handshake.rs's `\n`, tests/lsc_json.rs's `Live::write`).
//! The list is not complete, so judge each write by this rule.

use std::io::{ErrorKind, Write};

/// Writes `input` to `stdin`. A closed pipe (`BrokenPipe`) is no failure:
/// the child has exited or closed its standard input, and the test reads
/// what it did. Any other error panics, naming it.
pub fn feed(stdin: &mut impl Write, input: &[u8]) {
    match stdin.write_all(input) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::BrokenPipe => {}
        Err(e) => panic!("writing the child's standard input: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::feed;
    use std::io::{Error, ErrorKind, Write};

    /// A writer that fails every write with `kind`.
    struct Failing(ErrorKind);

    impl Write for Failing {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(Error::from(self.0))
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_closed_pipe_is_no_failure() {
        feed(&mut Failing(ErrorKind::BrokenPipe), b"input");
    }

    #[test]
    #[should_panic(expected = "writing the child's standard input")]
    fn any_other_error_panics_naming_it() {
        feed(&mut Failing(ErrorKind::PermissionDenied), b"input");
    }

    #[test]
    fn all_of_the_input_is_written() {
        let mut out = Vec::new();
        feed(&mut out, b"input");
        assert_eq!(out, b"input");
    }
}
