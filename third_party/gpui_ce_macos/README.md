# gpui_ce_macos 0.3.0, vendored for macOS

The macOS platform layer of GPUI CE, from crates.io (`hydralauncher/gpui-ce`,
the git dependency the workspace patches the other GPUI crates from, has no
macOS platform crate at the pinned rev). It is vendored here for one fix:

- `did_finish_launching` invoked the app's finish-launching callback from
  inside `if let Some(callback) = platform.0.lock().finish_launching.take()`.
  The scrutinee's `MutexGuard` temporary lives until the end of the `if let`
  block, so the callback — GPUI runs it to create the first window — blocked
  forever in `MacPlatform::open_window` re-locking the same mutex
  (a self-deadlock: the app launched, showed no window, and never responded).
  The callback is now taken first and invoked after the guard drops. The
  same shape in `window.rs` (`do_command_handled`) is normalized likewise;
  it could not deadlock (the block only returns), but held the guard just as
  confusingly.

Everything else is the crates.io tarball, unmodified (its `Cargo.lock` is not
needed). Re-vendor from a newer `gpui_ce_macos` release when one exists and
re-check whether the callback is still invoked under the guard.
