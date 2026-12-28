<!-- For a bug fix. Text between these arrows isn't shown, so you can leave it. A security problem isn't for a
public pull request: SECURITY.md says how to report it privately. -->

**What went wrong**

<!-- What you did, what you expected, and what happened instead. If it's listed, name the issue ("Fixes #" and its number) or
the item in TODO.md. -->

**Why it happened**

<!-- The cause in the code, not only where it showed. -->

**How it's fixed**

<!-- And why this way, if there was another. -->

**How it was checked**

<!-- Name the new test. Say that it failed without the fix, and which systems you tried it on. -->

**Before it's merged**

- [ ] A new test fails without the fix and passes with it
- [ ] `cargo test` passes, and `cargo clippy --all-targets -- -D warnings` has no warnings
- [ ] There's a line in `CHANGELOG.md`, unless no released version had the bug
- [ ] If it was in `TODO.md`, it's ticked and moved to `TODO-COMPLETE.md`
- [ ] If AI helped, the description says so, and I've read, understood and run what it wrote
