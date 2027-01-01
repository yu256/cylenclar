# Rust tests

## Discipline in Rust

- `actual` comes from calling the production function or query. DB tests use the production migrations and query path.
- Structured behavior is asserted with `assert_eq!` on the output or error type, not with `is_ok()` / `is_some()`.
- When success and error share the assertion shape, the case carries `Result<Expected, Error>` as data, so the body has one assertion path and no `.expect_err(...)` extraction; add `PartialEq, Eq` to error types when reasonable.
- `rstest` is used only when it reads better: one meaningful case with no fixture benefit stays `#[test]`; examples with the same behavior and assertion shape become labeled `#[case]`s. Normal and error paths are split only when their assertion shapes differ.

For example, a flag such as `if valid { assert!(result.is_ok()) } else { assert!(result.is_err()) }` would accept the wrong count or an error for the wrong field. Here the expected count or complete error is part of each case. Mapping the successful value through its accessor avoids constructing the expectation with the constructor under test.

```rust
use cylenclar_domain::{BillingCycleCount, DomainError, RangeField};
use rstest::rstest;

#[rstest]
#[case::one_cycle(1, Ok(1))]
#[case::zero_cycles(0, Err(DomainError::InvalidRange {
    field: RangeField::BillingCycleCount,
}))]
fn parses_billing_cycle_count(
    #[case] input: u32,
    #[case] expected: Result<u32, DomainError>,
) {
    let actual = BillingCycleCount::new(input).map(BillingCycleCount::get);
    assert_eq!(actual, expected);
}
```

## Where the decisions are

- Call a handler directly with its inputs when it decides how to translate an application outcome into an HTTP response. Mount the router when the risk lies in a route, middleware, or request conversion owned by the application. If a mock fails during setup, check whether the test needs that setup before teaching the mock to support it.
- A path extractor may call your `FromStr` implementation. Test the parser once for that type. Cover a particular route separately if it makes an additional decision, such as whether the authenticated user may access that event.
- A derive macro's output needs a test when another system relies on it. For instance, if old messages are still queued, deserialize a representative old payload. Serializing and reading the new type in the same test can miss a rename that breaks old messages.
- The compiler catches a new variant missing from an exhaustive `match`. A wildcard arm that silently gives it the wrong behavior can justify a test.
- When an outer operation validates input and its helper relies on that guarantee, exercise normal behavior through the outer operation. Check each rejection at the function that owns it. Do not expose a private helper just to recreate an impossible input.

## Time and concurrency

- For a Tokio timer, where Tokio's `test-util` feature is enabled, use `#[tokio::test(start_paused = true)]` and `tokio::time::advance`. First ensure the task has registered its timer, then await the observable effect after advancing. A paused runtime may auto-advance when idle. A timeout on that clock cannot measure wall time.
- When two transactions contend for a lock, wait for evidence that the second is blocked by the first before releasing it. On PostgreSQL, for instance, inspect `pg_blocking_pids(pid)` for the waiting session. Use a separate observer and a bounded wait whose failure names the expected blocker. For a different database, use evidence from that engine. A sleep can let the first transaction finish before the second starts.
- Pausing Tokio does not control `std::time::Instant` or a database clock. For a real deadline, hold the response until the relevant clock has passed it. Confirm that the deadline passed before accepting an absence as evidence.

## Fixtures and assertions

- Name the operation, condition and expected result, for example `rejects_zero_billing_cycles`. For a table, use case labels to distinguish the inputs that matter.
- Use production constructors or domain builders for valid inputs. A shared `#[fixture]` can prepare state used by several tests. Keep the choice that changes the outcome visible in each case.
- For parameterized async tests with Tokio, place `#[rstest]` above `#[tokio::test]`. If several operations have the same contract, a case may supply a function pointer such as `fn(&str) -> Result<LocalDate, DomainError>`.
- A hand-written implementation of the boundary trait often suffices. When using mockall, check the signature it receives. A mock generated before `async_trait` expansion can return the resolved value from `returning`. An explicit `impl Future` signature may require a pinned boxed future.
- Compare the complete error, including any message that forms part of its contract. Compare a collection as a whole. If order is irrelevant, use an unordered assertion that still checks multiplicity, or sort both sides before comparison. Converting to a set would hide duplicate notifications.
