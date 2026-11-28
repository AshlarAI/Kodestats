# kodestats Project Instructions

## Language

- Default to English for all code, comments, commit messages, documentation, and changelog entries unless the user explicitly asks for another language.

## Engineering and Verification

- Target Rust 1.80+ (MSRV defined in `Cargo.toml`). Prefer standard library primitives (such as `std::sync::LazyLock`) over redundant crates.
- Run Rust tests with `cargo nextest` (for example `cargo nextest run --workspace`), not bare `cargo test`, unless running doc tests separately (`cargo test --doc`).
- Keep changes tightly scoped to the request. Remove dead modules, legacy fork artifacts, and unused code when refactoring rather than leaving them behind.
- Design CLI flags intended for AI agents (such as `--tracked-only` and `--changed`) to fail with explicit, clear errors and non-zero exit codes when prerequisites are missing rather than silently falling back to misleading output.
- For substantial code or workflow changes, run a verification pass with a subagent before concluding.
- Never run `git commit` or `git push` without explicit user approval.

## Documentation and Release Notes Style

- Write documentation and release notes in plain, direct, concise, accurate, human English.
- Organize documentation into clear sections and keep technical jargon minimal.
- Never use em dashes in documentation, changelog entries, or release notes.
- Write release notes in the first-person singular (`I` instead of `we`) and keep the `Automatic release methodology & checks` section brief.

## Git Commits

- Format commit titles using the Bricks bracket convention: `[Type : scope] <infinitive verb> <what was done>` (omit `: scope` only when the change is repository-wide, for example `[Docs] update README`).
- For breaking changes, prepend `!` at the start inside the brackets: `[!Type : scope] <infinitive verb> <what was done>`.
- Do not use parenthesized lowercase headers like `perf(UI): ...`.
- Allowed commit types:
  - `Feat`: add a new user-facing feature (example: `[Feat : cli] add directory grouping`)
  - `Fix`: fix a bug (example: `[Fix : git] fail explicitly outside git repo`)
  - `Docs`: update documentation only (example: `[Docs] update README`)
  - `Refactor`: restructure code without changing behavior (example: `[Refactor : fs] reuse per-thread read buffer`)
  - `Style`: formatting, whitespace, or indentation only (example: `[Style : cli] wrap help text`)
  - `Test`: add or fix tests (example: `[Test : cli] cover directory depth output`)
  - `Chore`: maintenance or configuration outside shipped code (example: `[Chore] update .gitignore`)
  - `Ci`: continuous integration workflows and scripts (example: `[Ci] cache cargo build artifacts`)
  - `Build`: build tooling or dependencies (example: `[Build : deps] bump MSRV to 1.80`)
  - `Perf`: improve performance (example: `[Perf : fs] skip report allocation in summary mode`)
- Write the commit body as short, direct, effective paragraphs rather than bloated lists.

## Changelog (`CHANGELOG.md`)

- Update `CHANGELOG.md` on every commit.
- Each entry must include the version or commit identifier, date (`YYYY/MM/DD`), and a concise summary of what the commit adds or changes.

## Versioning

- Use SemVer (`MAJOR.MINOR.PATCH`, for example `0.2.0`) for package and crate releases.
- Never commit secrets such as API keys into the repository or rule files.
