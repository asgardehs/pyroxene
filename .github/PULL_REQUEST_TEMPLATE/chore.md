<!-- For upkeep that people using Pyroxene won't notice: moving code, new versions of crates, tests, CI, scripts.
Text between these arrows isn't shown, so you can leave it. -->

**Why**

<!-- What this makes easier, safer or faster, and why now. -->

**What changed**

<!-- If code only moved, say so. -->

**How it was checked**

<!-- For code that moved: how you know it does the same as before, such as a diff that ignores spaces, and the same
tests against the old code and the new. -->

**Before it's merged**

- [ ] Nothing changes for people using Pyroxene (if something does, use the bug or feature template)
- [ ] `cargo test` passes, and `cargo clippy --all-targets -- -D warnings` has no warnings
- [ ] If `Cargo.lock` changed, `scripts/make-notices.py` made the licences page again
- [ ] If AI helped, the description says so, and I've read, understood and run what it wrote
