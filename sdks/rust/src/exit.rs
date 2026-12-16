//! The after-all hook Rust's test harness does not have (ADR 0127): every `Janus` given to
//! [`finalise_at_exit`] is finalised when the process exits, which libtest's does after its last test,
//! whether the tests passed (returning from `main`) or not (`process::exit`). A `finalise` that fails
//! there, a withheld contract above all, is written to standard error and fails the run with libtest's
//! own exit status for a failure.

use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Mutex, Once};

use crate::janus::{Janus, lock, panicked};

/// The status libtest exits with when a test failed, so a run the hook failed reads as one.
const FAILED: i32 = 101;

static REGISTERED: Mutex<Vec<Janus>> = Mutex::new(Vec::new());
static HOOK: Once = Once::new();

// The crate's only `unsafe` (ADR 0127): the standard library has no exit hook, nor a way to end the
// process from inside one.
#[allow(unsafe_code)]
pub(crate) fn finalise_at_exit(janus: Janus) {
  lock(&REGISTERED).push(janus);
  // SAFETY: `at_exit` is a plain function that never unwinds out of itself.
  HOOK.call_once(|| unsafe {
    libc::atexit(at_exit);
  });
}

#[allow(unsafe_code)]
extern "C" fn at_exit() {
  let registered = std::mem::take(&mut *lock(&REGISTERED));
  let mut failed = false;
  for janus in registered {
    let finalised = catch_unwind(AssertUnwindSafe(|| janus.finalise()));
    let problem = match finalised {
      Ok(Ok(_)) => continue,
      Ok(Err(error)) => error.to_string(),
      Err(panic) => panicked("finalise", &*panic),
    };
    failed = true;
    let _ = writeln!(
      std::io::stderr(),
      "\nThe Janus tests of {} failed after their last test:\n{problem}\n",
      janus.parties()
    );
  }
  if failed {
    let _ = std::io::stdout().flush();
    // SAFETY: the process is ending, as `exit` was ending it; `_exit` ends it with another status and
    // runs no more exit hooks, which calling `exit` again from one would.
    unsafe { libc::_exit(FAILED) }
  }
}
