# Vitest tests

## Run the work that decides the result

A synchronous event handler can be checked as soon as it returns. If it starts a request, an immediate check that no error appeared may pass before the request fails. Resolve the controlled request and await the operation that handles its response before checking for the absence of an error.

Choose the wait from the actual scheduling mechanism:

- Await the promise returned by the operation. A single `await Promise.resolve()` does not establish that a chain of callbacks, a zero-delay timer, and a render have all finished.
- For a query with retries, drive the retry delays and wait for the relevant query to finish. The first mocked response can arrive before a retry or a subscriber notification.
- For a callback scheduled with `requestAnimationFrame`, advance the frame after the callback has been registered. If that callback schedules another frame, drive that one too.
- With React, wrap work that changes rendered state in `await act(async () => { ... })`. Once the work has completed, use a synchronous assertion such as `getByRole` for presence or `queryByRole` for absence when using Testing Library. Polling the DOM is no substitute for advancing a fake timer.

## Choose what the clock controls

Freeze the date when code reads the current day. Build the test date in the same time basis as the requirement. For example, the new event form uses the user's local calendar day. The following example belongs beside `event-form.ts`:

```ts
import { afterEach, expect, it, vi } from "vitest";
import { createEventFormState } from "./event-form";

afterEach(() => {
  vi.useRealTimers();
});

it("defaults to 09:00 on the current local day when no date was selected", () => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date(2026, 2, 17, 23, 30));

  expect(createEventFormState(null, null).local_at).toBe("2026-03-17T09:00");
});
```

Run a local-date case in a time zone where the local and UTC dates differ at that instant. For a requirement tied to a specific time zone, supply that zone explicitly and choose an instant close to its date boundary.

Setting the clock does not fire pending timers. For a debounce, use `await vi.advanceTimersByTimeAsync(ms)` with the configured delay. When the delay itself matters, check just before the deadline and again at the deadline. Use `vi.runAllTimersAsync()` only for a finite chain when the intermediate times do not matter.

## Separate UI content from motion

If a test checks the contents of a tooltip or dialog, use the library's delay and transition settings to make it appear immediately. If the delay or transition is the behavior under test, keep the normal setting and advance the fake clock by its actual duration. A tooltip library may shorten the next delay after a recent hover, so reset shared state or isolate the tests that need the normal timing.

## State between tests

- Replace globals and environment variables with `vi.stubGlobal` and `vi.stubEnv`. Restore them with `vi.unstubAllGlobals()` and `vi.unstubAllEnvs()` in teardown unless the test configuration already does this. Restore real timers after each test that uses fake timers.
- Reset values read by module-level mocks in `beforeEach`. When files share a worker with isolation disabled, imported dependencies can retain state across files. Run `vitest run --sequence.shuffle` to expose order dependence.
- Supply server data through controlled responses in component tests. Only tests explicitly exercising the real API should contact it. Keep the target and credentials for those tests separate from the default test run.
