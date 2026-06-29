<!--
  ijsi-desktop pull request template.
  Keep titles and bodies plain text. No emojis. Be specific and meaningful.
  Fill every section; delete a section only if it genuinely does not apply.
-->

## Summary

One or two sentences describing what this PR does, in plain language.

## Why

The motivation. What problem does this solve, or which milestone/task does it advance?
Link the relevant entry in docs/PLAN.md or docs/PROGRESS.md where useful.

## Changes

- Bullet the notable changes, grouped by area (core / cli / gui / docs / build).
- Mention any new files, crates, dependencies, or commands.

## Parity / correctness notes

If this touches behaviour ported from the `ijsi` bash oracle, state which invariant it
preserves (see docs/PARITY.md). Note anything intentionally diverging and why.

## Testing

How this was verified: commands run, tests added/passing, manual checks, screenshots for UI.

## Checklist

- [ ] Small, focused, single-purpose change
- [ ] No emojis in code, commits, or this PR
- [ ] Builds locally (and tests pass, if applicable)
- [ ] docs/PROGRESS.md updated if this completes or advances a milestone
- [ ] No secrets, credentials, or machine-specific paths committed
