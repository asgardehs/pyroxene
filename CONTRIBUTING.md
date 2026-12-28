# Contributing to Pyroxene

Thank you for helping. A clear bug report is worth as much as code. Pyroxene is looked after by one person in
their own time, so an answer can take a while.

Everyone here follows the [code of conduct](https://asgardehs.github.io/code-of-conduct/).

## Report a bug

First look through the open issues and [TODO.md](TODO.md), which lists the known bugs. Then open an issue with:

- what you did, what you expected, and what happened instead
- Pyroxene's version (☰ > Help > About) and your system
- a small note that shows the problem, if it's about one note. Issues are public, so take out anything private.

**A security problem isn't for an issue.** [SECURITY.md](SECURITY.md) says how to report it privately.

## Suggest a feature

[FEATURES.md](FEATURES.md) says what Pyroxene is for and what's planned. Pyroxene keeps notes next to your work
and turns them into finished documents. It isn't an IDE. If your idea fits, open an issue that says what you're
trying to get done, not only what you'd add.

## Change the code

**Ask first about anything bigger than a small fix.** Open an issue before you start, so you don't spend an
evening on something that won't go in.

You need [Rust](https://rustup.rs) 1.92 or newer and a C compiler, and for the tests also
[Git](https://git-scm.com) and Typst 0.15.1 (`cargo install --locked typst-cli --version 0.15.1`). Tests that
need a program you don't have skip themselves.

```sh
cargo run -- path/to/note.md                 # build and start it
cargo test                                   # all the tests
cargo clippy --all-targets -- -D warnings    # has to finish without a warning
```

On Linux, `scripts/check.sh` runs the tests, and clippy for Linux, Windows and macOS.
[CLAUDE.md](CLAUDE.md) says what it needs. It also explains how the code is laid out, and
[DESIGN.md](DESIGN.md) says why. They're worth reading before a first change.

A pull request's description starts from a template. GitHub fills in the general one by itself. For a bug fix, a
feature, upkeep or documents there's [a closer one](.github/PULL_REQUEST_TEMPLATE): add
`?expand=1&template=bug.md` (or `feature.md`, `chore.md`, `docs.md`) to the end of the address of the page where
you write it.

What a pull request needs:

- **One thing per pull request**, on a branch from an up-to-date `main`.
- **Why the change is made, and how you checked it**, in the description. Add a picture if it changes how the
  window looks.
- **A test.** For a bug, one that fails without your fix.
- **A line in [CHANGELOG.md](CHANGELOG.md)**, if people using Pyroxene will notice the change.
- **No warnings** from clippy, and passing tests.
- **The licences page made again** if `Cargo.lock` changed: `scripts/make-notices.py`. Think twice before adding
  a crate, and say in the description why it's needed.

**Using AI is fine.** Much of Pyroxene was written with it. You answer for what you send in, though: read it,
understand it, run it, and say in the description that you used it.

## Licence

What you contribute is under Pyroxene's own licence: the GNU General Public License, version 3 or later, with
the exception for exported documents in [LICENSING.md](LICENSING.md). You keep the copyright to your work. Only
send in what you wrote yourself or are allowed to share this way, and say where anything else comes from.
