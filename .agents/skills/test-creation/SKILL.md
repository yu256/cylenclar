---
name: test-creation
description: >-
  Use when writing or changing tests, including tests written as part of a
  feature or a fix. What a test should protect, and the form that lets it fail
  when the code breaks.
---
# Writing tests

A test exists to detect regressions: it fails when the code breaks, and only then. A test can look right to its writer and still be unable to fail, so apply these principles while writing it.

Read the reference for the code under test. Use the examples that match its actual runtime and dependencies.

- [Rust](references/rust.md)
- [Vitest](references/frontend.md)

## What a test is for

A test is worth writing when behavior that this repository's code decides could break through a change someone would plausibly make, without anything else noticing.

**Behavior this repository decides.** A test that only a change in the compiler, the framework or another dependency could break is not worth writing, even to catch an upgrade: the dependency's owner verifies that behavior. Wiring that only passes values along decides nothing and needs no test. When wiring runs this repository's own code, that code is ours wherever it sits. It runs the same wherever the wiring does, so one test where it first appears covers it, and that test covers only that code.

A decision is tested where it is made. A rule shared by many callers, such as which message an error status shows, is tested once at its owner; each caller's test covers what that caller decides: what it sends, what it does with the result, where it goes next.

**A change someone would plausibly make.** Tests protect against changes made for a reason: a new variant or branch that comes with a feature, a revised default or limit, a reorganized query or call order. An arbitrary rewrite of a constant or condition, made for no reason, is equally likely to touch any line, so it tells nothing about what to test; picture the change a future implementer would make here and ask whether it breaks the behavior. Behavior a framework generates from declarations, such as serialized field names, needs a test only when something outside the code relies on it, such as data already stored or queued in that shape.

**Without anything else noticing.** A change the type checker or compiler rejects is already caught: a new case that an exhaustive check rejects needs no test, while one a default branch absorbs may. Existing tests count too: find the tests that already exercise a behavior before calling it unprotected.

## Form that lets a test fail

- `actual` comes from running the production code. A copy of production logic or of a query in the test still passes when the real one breaks.
- Compare the structured output or error with the value it should have; checking only that a value exists is not enough.
- Cases are declarative: the test body takes one path for every case, and the expected outcome is case data, never a flag the body branches on.
- One behavior check per case, so the test name and case label identify what broke. Cases follow the equivalence classes of the changed behavior (normal, boundary, empty or missing, invalid, ordering and duplicates), not the lines of the implementation.

## Results that depend only on the code

A test's result changes only with the code, never with machine speed or the order tests run in. Below, an absence check means a check that something did not happen.

- Run work the test controls (mocks, in-process code, a fake clock) to completion before asserting, or advance fake time by the duration the code itself defines. Polling against a timeout ties the result to machine speed; a real sleep is slow, and one shorter than the code's own delay lets an absence check pass with the bug.
- For code running concurrently, such as two transactions contending for a lock, bring them into the interleaving under test and confirm it by observing the state (a session blocked on the lock), not by sleeping for a guessed time. Otherwise the later one may start after the earlier one finished, and the test passes without the lock.
- A time bound on waiting for something the test cannot drive only turns a hang into a failure: set it far above the expected time, with a message saying what should have happened.
- When only real time can pass, as with a deadline the database's clock decides, pair an absence check with a control showing the time has passed, so a wait that falls short cannot make it pass.
- An absence check runs after the work that would have caused what it checks for.
- A test leaves nothing for the next one: restore replaced globals by the framework's mechanism and reset module-level fixtures before each test.

## A check that can fail

Each check fails when the decision it covers is broken. Where reading the test cannot settle that, as with an absence check or a check whose wait was changed, break the decision (drop the condition, return another value, act late), see the test fail, and restore the code. When a break changes nothing anyone can observe, such as setting state that another path also sets, the code is equivalent and the test is not missing anything.
