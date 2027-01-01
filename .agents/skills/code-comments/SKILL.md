---
name: code-comments
description: Use when writing or changing code, one-line fixes included, when writing its PR description, and before adding a Markdown file that explains code. Decides what the code itself expresses, what goes in a comment, and what goes in the PR description or the issue instead.
---

# Where an explanation goes

Each fact about the code goes in exactly one of the places below. A copy elsewhere, such as a comment repeating what the code, a test, the PR description or the issue already says, becomes wrong when the original changes and nobody updates the copy. A new Markdown file is not one of these places: an explanation of the change you are making goes into one of them.

1. **Put a rule the code can express into the code**: a type, a signature, a variant or a name. The reader sees it where they read the code, and a type or signature also rejects code that breaks it, so no comment repeats it. For Rust code, the backend-design skill shows how to move a rule that every caller must remember into the owner.
2. **Write a Why or Why-not that the code cannot express as a comment at that place.** This covers a simpler form that a later change would likely return to, a constraint set by a browser, protocol or dependency, and reasoning the code relies on. For each reason, state what it avoids or what sets it, and what would break. Leave out what the code already shows. A test does not replace the comment: the test fails after someone makes the change, and the comment is read before they make it.
3. **Write the intent and history of this change in the PR description or the issue**: what was asked, how the scope was decided, what was tried. These records describe one version, so later code cannot make them wrong. The difference from 2 is the reader: someone changing the code later needs 2 to avoid breaking it, and 3 only explains how this change came about.
4. **Let the code say what it does.** A comment that narrates the next lines, or a doc comment that repeats the signature, is a copy of the code. Doc comments that become API documentation, such as utoipa descriptions, stay even when they repeat the signature.

## Examples

This comment repeats the name:

```rust
/// None means there is no pending reminder.
async fn next_pending_reminder(&self, user_id: UserId)
    -> Result<Option<Reminder>, DbError>;
```

The name and return type already say when the result is absent. Delete the comment.

Most of this doc comment repeats the signature:

```ts
/**
 * Updates the title of an event.
 * @param eventId The event ID.
 * @param title The new title.
 * @param updatedAt The current updatedAt timestamp for optimistic locking.
 */
export declare function renameEvent(eventId: string, title: string, updatedAt: string): Promise<void>;
```

The names leave one question open. Does `updatedAt` describe the version the caller read, or the time of this edit? Keep the reason and the distinction in one line: `@param updatedAt Timestamp read with the event, used for optimistic locking.`

Keep this Why-not. Splitting by `/` is the obvious rewrite, and it breaks a case the code does not show:

```rust
/// A parameter may follow a literal prefix inside a segment (`/pre{id}`), so
/// the pattern is scanned rather than split by `/`.
fn first_path_parameter(route: &str) -> Option<&str> {
```

## Comments already in the file

The next agent copies merged code, and the existing comments include ones these rules would delete. Judge each new comment by the rules above, not by the comments around it. Of the existing comments about the code you change, delete the ones these rules would delete, and fix or delete the ones your change makes wrong.
