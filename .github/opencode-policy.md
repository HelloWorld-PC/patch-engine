# OpenCode policy

## Review

- No speculative abstractions for a small change; keep the existing module
  boundaries.
- A behaviour change needs a test that fails without it.
- Catalog or data changes need a test or the signed-manifest check.
- Keep `docs/` in sync when a command, output or check changes.
- Treat generated files, lockfiles and vendor directories as out of scope.

## Fix

- Follow the existing patterns in the touched files.
- Keep the smallest change that addresses the comment.
- Run `scripts/opencode-gate.sh` before committing.
- Do not edit `.github/workflows/**`.

## Skip

- `target/`
- `docs/dist/`
- `docs/node_modules/`
- generated lockfiles unless the change requires them
