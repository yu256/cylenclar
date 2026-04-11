# Agent Guidelines

## Code Comments Guidelines

**Avoid redundant comments:**

- Do NOT write comments that simply restate what the code obviously does
- Do NOT write comments that describe the structure (e.g., `{/* Header */}`, `// Footer section`)
- Do NOT write changelog-style comments (e.g., `// Added 2024-01-01`, `// Fixed bug`)

**Write comments only when:**

- Explaining WHY something is done (not WHAT is done)
- Documenting non-obvious business logic, algorithms, or Cloudflare Worker/Wasm specific behaviors
- Clarifying complex or counterintuitive code
- Providing context that cannot be expressed in code

**Prefer self-documenting code:**

- Use descriptive variable and function names
- Extract complex logic into well-named functions
- Structure code to be readable without comments

## Testing Rule

- Use t-wada style TDD for tests
- Domain layer must be 100% testable without external dependencies
- All domain types must derive `PartialEq, Eq` for test assertions
- Keep D1 and Worker-specific bindings in the Infrastructure layer to allow the Domain to remain pure

## Default Commands

- Run only commands for changed layers (impact-based):
  - Backend files changed: `mise run fmt-backend && mise run lint-backend && mise run test-backend`
  - Frontend files changed: `mise run fmt-frontend && mise run lint-frontend`
  - Both changed: run both
  - Docs-only / non-runtime changes: skip unless explicitly requested
- Prefer one-liner fail-fast commands with `&&`
- In reports, summarize command execution briefly (pass/fail + key error only)

## Architecture Rule (Backend)

- The project adopts Tactical DDD aimed at a Cloudflare Worker environment (Rust/Wasm)
- Layer dependencies: `Presenter (Worker API) → Application → Domain ← Infrastructure (D1 / Cloudflare bindings)`
- Domain layer has zero external dependencies (no serde, no async, no IO)
- Parse, Don't Validate - use types to make invalid states unrepresentable
- **Cloudflare limits:** No long-lived server process. No local SQLite file. D1 is the only persistence.
- Keep the Rust Worker narrow: request parsing, auth checks, D1/Cron orchestration, notification scheduling. Avoid general-purpose rendering or SSR in the Worker.

## Domain & Data Rules

- **Event Separation:** Explicitly distinguish "direct events" (user explicitly created) and "derived events" (projected from contracts). Do not flatten into one table.
- **Contract Lifecycle:** Distinguish milestone dates correctly (e.g., `free_trial_end`, `cancellation_deadline`, `first_charge`).
- **User Ownership:** Every primary record must be user-owned to prepare for multi-user isolation.
- **Query Strategy:** Use targeted range queries and index-friendly patterns for D1. Do not use full-table scans for notifications.

## Feature-based Rule (Frontend)

- The frontend (React Router v7 + shadcn/ui) codebase follows Vertical Slice (package-by-feature)
- All feature-specific code MUST live under `frontend/src/features/<feature>/`
- Cross-feature imports MUST go through the feature's public API only:
  - Allowed: `import { X } from "@/features/<feature>"`
  - Forbidden: `import { X } from "@/features/<feature>/ui/X"` (no deep imports)
- Render calendar aggregates on the frontend by mapping both explicit events and contract milestones from the API response

## Public API Rule

- Every feature directory MUST provide a single public entry:
  - `frontend/src/features/<feature>/index.ts`
- Only symbols exported from `index.ts` are considered stable and importable from outside the feature.

## Dependency Boundary Rule

- A feature MUST NOT import from another feature's internal folders.
- Shared modules are allowed, but must stay domain-agnostic:
  - Allowed: `frontend/src/shared/**` (pure UI primitives like shadcn/ui, generic hooks, utilities)
  - Forbidden: domain/feature-specific logic in `shared/` (move it back to its feature)

## Co-location Rule

- Keep UI, state, API, and tests close to the feature:
  - `features/<feature>/ui/`
  - `features/<feature>/model/`
  - `features/<feature>/api/`
  - `features/<feature>/**/*.test.ts(x)`

## Enforcement

- Enforce the above rules via lint tooling:
  - No deep imports into `features/**` from outside the feature
  - Only `features/<feature>/index.ts` is importable externally
