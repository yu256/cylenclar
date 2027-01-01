---
name: backend-design
description: >-
  MANDATORY before designing or implementing any non-trivial change in
  the Rust backend.
  Use whenever you design a change (if you are about to implement without
  designing, you should design) and whenever you review one.
  Default LLM code leaves invariants in comments and runtime
  conventions, uses stringly-typed data, and dresses single-use code in trait
  indirection; the instinct that wrote it also judges it fine. Read before
  writing the first line. Derive designs from the principles and their reasons,
  not from a checklist of preferred syntax: semantic ownership, legitimate
  capabilities, real domain laws, and the scope of each guarantee.
---
# Backend Design Principles

Read this as a connected argument for deriving designs, not a checklist for accepting code. A rule remembered without its reason becomes a recipe applied outside its domain. The examples make the reasoning concrete; learn what makes their choices follow, rather than reproducing their shapes. Apply that reasoning while signatures can still change: used only as a post-hoc lint, it tends to find local symptoms inside a model it has already accepted, rather than discover the missing model.

Ground the argument in the affected requirements, actual callers, and persistence paths. Existing code, handoffs, and green tests inform judgment; none makes a recent design choice correct by age or repetition. Understanding this file must never require reading repo code -- an inline example is far cheaper in tokens than sending the reader into the codebase -- so examples are kept to the minimum that makes each idea land on its own.

## Core stance: don't plant seeds of decay

In AI-assisted development, merged code is also material that future agents imitate. A local shortcut can become the apparent convention for the next feature, even when it began in a fixture or supposedly temporary path. Comments are especially vulnerable: the promise can remain unchanged while the code it describes changes, and a later reader may rely on the promise instead of rediscovering the discrepancy. Preserve quality even where an implementation seems inconsequential, because its structure teaches the next implementation.

The response is to **move the judgment to one place**. If every caller must remember a relation, every new caller creates another opportunity to violate it. Let the owner establish and preserve it through a type, signature, constructor, or controlled mutation. The benefit is not more validation or fewer lines: the caller no longer has to decide something the owner already knows. A stored fact may instead need a database constraint; choose the boundary that can actually maintain it.

A type enforces the rule we chose, not the correctness of choosing it. Making a mistaken restriction impossible to bypass can make a model less faithful, not better. Start from "what distinction exists in the domain", not only "what bug am I preventing". Real distinctions deserve representation even before a bug demonstrates them. Conversely, a legitimate operation rejected by the model is evidence to repair the model, not a reason to keep it alive with warnings, exceptions, or tests.

**The urge to comment is a design signal.** Before writing "callers must...", try expressing its content in the code's semantics. If a query must always run in a user context, require a scoped handle that binds the authenticated user to the query. If a cycle count is meaningful only for a limited phase, put it on that variant. The point is to remove the distributed obligation, not the prose. For genuine Why/Why-not that cannot reasonably live in a type -- proofs, external constraints, rejected alternatives -- the risk reverses: omitting it loses the grounds of the decision and invites its accidental reversal. Preserve that context rather than treating all comments as decay.

### Modeling is not a stronger dose of machinery

Enums, newtypes, and parse-don't-validate are ordinary ways to express distinctions the domain already has. Traits with associated types and phantom markers do a different job: they classify types and express relationships between families. They are not merely "more type safety". Hiding real variants behind flags conceals domain structure; inventing a family without a shared law asserts structure that is not there. Both mislead the next reader. A demanding signature may make the system simpler by moving one rule out of every caller, while an unjustified abstraction makes every reader learn an extra rule.

Keep the nature and scope of the fact in view. A value invariant, generation policy, authority to construct a value, current-state permission to act, and ability to interpret stored data answer different questions. A generator using UUIDv4 does not by itself make other UUID versions invalid values, nor does knowing an ID grant authority over its object. Similarly, a planner supporting two members constrains that planner, not the aggregate's membership law. Promote an implementation choice into a broader contract only when the business or protocol supplies the reason; otherwise the type silently excludes valid cases.

Calibrate additional machinery to the consequence it prevents. A tenant-scoped query missing its context can look like a successful empty result; a secret in a log may break no functional test. Silent failures justify structural protection that a cheap, loud local failure might not. Even within one type, operations differ: preventing cross-marker ID assignment can matter while permitting read-only comparison is harmless. This is not a reason to defer ordinary domain modeling, but a reason not to invent proof-token machinery for an already explicit, cheaply checked condition.

Before introducing such machinery, ask who participates in the constraint. If the owner can derive the related value or consolidate the mutation, do that instead of making callers carry proof of an obligation they never needed. When the caller genuinely participates, keep the relation visible in the signature; hiding it in control flow leaves a live promise for future callers to rediscover. Each parameter, bound, and marker should explain a real relationship, not merely make the design look disciplined.

A useful challenge is whether someone could choose a weaker shortcut and still compile, satisfy surface acceptance, and pass existing tests. A warning will not close that escape route. But challenge the proposed repair in the other direction too: what legitimate consumer would it exclude? Follow the concrete operation rather than counting suspicious syntax. The aim is a model that admits the right behavior, not a maximum number of restrictions.

## Make illegal states unrepresentable

A discriminant plus dependent `Option` fields leaves the relationship to every constructor and consumer. Put exactly the valid data in each variant so handling the distinction also handles its data:

```rust
// This allows both a limited phase without a count and an ongoing one with it.
struct DurationFields {
    limited: bool,
    cycles: Option<u32>,
}

enum PhaseDuration {
    Limited { cycles: BillingCycleCount },
    Ongoing,
}
```

This follows the domain's combinations, not a preference for enums everywhere. Mutually exclusive states belong together; independent state axes stay separate. Fusing independent axes into one status enum either multiplies variants or quietly forbids legal combinations -- the opposite error to exposing combinations the domain forbids.

**Parse, don't validate** moves a stable value check to construction and preserves its result through mutation. `BillingCycleCount` wraps a nonzero integer. Consumers can rely on a positive count. No single count proves that a schedule has an ongoing phase at the end. `PricingSchedule::new` checks the sequence as a whole and its deserializer goes through the same constructor. An edit that can fail halfway must leave a valid schedule or withhold the incomplete value from callers. Validate mutable facts such as current ownership where that evidence is available. Rechecking facts already guaranteed by the input type suggests the guarantee was lost along the way.

### Signatures should tell the truth about outcomes

An error branch distributes responsibility just as a comment does: every caller must decide what to do with it. When an owner already establishes the only relation that could fail, advertising that failure creates meaningless handling. An arbitrary list of pricing phases can run out. A validated `PricingSchedule` always ends in an ongoing phase, so `amount_at_cycle` can return the amount and currency for any cycle index without an absence case. Narrow the input and establish the law before removing the `Result`. Replacing errors with `expect` is not the reasoning; an internal assertion is appropriate only for a demonstrated programming invariant.

Each branch belongs to the layer that can state what its alternatives mean. A helper reports what it found (`Option` or a small enum); the semantic owner decides whether absence is an error, a default, or a legal state. Accept `Option<T>` when absence means something to the function, and `T` otherwise. If an edit can leave a field unchanged, clear it, or set a value, a single `Option<T>` cannot distinguish those three instructions. Likewise, if a caller must distinguish a successful cancellation from a reminder that was already delivered, preserve that distinction in the outcome. For example:

```rust
enum FieldEdit<T> { Unchanged, Clear, Set(T) }
enum Cancellation { NotFound, AlreadyDelivered, AlreadyCancelled, Cancelled }
```

Introduce a distinction only when it changes a decision. If cancelling twice has the same meaning to all callers, they need no separate outcome for the second cancellation.

The distinction is what the caller must decide, not the return type preferred by nearby functions. External or persisted data can still violate what internal construction guarantees; keep those real validation and corruption failures at the boundary that interprets the data.

## Aggregates: an invariant needs an owner

Choose representation so the owner can preserve the invariant when its data changes. For example, if a contract determines a billing date, derive that calendar entry from the contract. Allowing an independent edit to that entry would leave two sources for the next billing date.

Consider a calendar that allows editing ordinary events while contract occurrences can only be regenerated from contracts. Separate collections let an edit borrow the events mutably while consulting the occurrences through a shared borrow. Keep mutation inside the owner. A combined display needs no independently editable third collection.

```rust
struct Calendar {
    events: Vec<OrdinaryEvent>,
    occurrences: Vec<ContractOccurrence>,
}

enum Entry<'a> {
    Event(&'a OrdinaryEvent),
    Occurrence(&'a ContractOccurrence),
}

impl Calendar {
    fn entries(&self) -> impl Iterator<Item = Entry<'_>> + '_ {
        let Self { events, occurrences } = self;
        events.iter().map(Entry::Event)
            .chain(occurrences.iter().map(Entry::Occurrence))
    }
}
```

The iterator borrows both collections for display. Exhaustive destructuring makes a new field prompt a review of this view. Separate collections are useful when different operations maintain different rules. A borrowing error alone is insufficient reason to split a collection.

**Duplicate data is not the same as duplicate authority.** History, projections, indexes, and committed responses may legitimately repeat immutable facts. Trouble begins when copies independently decide the fact or can be supplied inconsistently. Materialization is compatible with one owner when its source, update/rebuild responsibility, and consistency contract are explicit. Removing useful history merely because values repeat loses evidence without removing a competing authority.

## Newtypes: behavior and capabilities travel with the type

Domain scalars are newtypes, not bare `Uuid`/`String`, because their meaning includes behavior as well as representation. The trait set travels with every value instead of being re-decided at each containing struct or call site. When "a missing settings row behaves as defaults" is a domain rule, `Default` gives that rule one home. `settings.unwrap_or_default()` inherits it; `.map(|s| s.email_enabled).unwrap_or(true)` copies one field's policy and can become wrong when only `Default` changes. Likewise, a canonical textual grammar belongs in the value's `FromStr`/`Display`, not independent parse/format helpers.

Field-wise derives let decisions compose. Consider a private key and a contact address. Both can redact their `Debug` output, so a containing struct can derive `Debug` without exposing either value. A private key may need `Deserialize` for configuration. Omitting `Serialize` prevents ordinary derived serialization of a struct containing that key. A signing adapter can request explicit access to the key. A contact address may need to appear in an authorized response even though it must stay out of logs. Choose the traits for each consumer and enforce authorization before constructing the response.

For the same reason, constructors, public fields and variants, trait impls, conversions, getters, and visibility form one capability surface. A private constructor does not close reconstruction if `Deserialize` exposes another route. Duplication can be harmless for an immutable observation but defeat an intended lifecycle protocol. Neither trait name diagnoses the problem: trace what the value enables, from its source through the actual operation or commit. A claimed bypass must cross a meaningful boundary, not merely resemble one.

Keep escape hatches explicit, named, and greppable, such as `expose_secret()`. `Deref` and convenience conversions can silently erase meaning. A report may legitimately need the raw identifier. Widening an `EventId` to a `NotificationSourceId::OrdinaryEvent` is unconditional. Going back requires matching the variant because a notification can also refer to a contract occurrence. A shared identifier format supplies no evidence about which kind of record the identifier denotes.

Narrowing is correct only if the right behavior still has a path. Identify the actual persistence and use-case consumers before closing construction or reconstruction, and preserve or provide their owner path in the same change. Caller count is evidence, not semantics: a required operation being connected differs from a speculative future API, and a search index can omit callers. Test convenience alone is no production requirement. Move fixtures through the operation that establishes the relevant invariant instead of reopening a shortcut; otherwise tests teach the next implementation the bypass they were meant to avoid.

## Ownership is API design

**Read the borrow checker's rules in reverse as guarantees available to the design.** Moving a value prevents its old owner from using it; exclusive access constrains simultaneous mutation; owning a resource can couple its cleanup to scope. These are not only memory-safety obstacles to satisfy. `self`, `&self`, and `&mut self` decide what a caller can retain, observe, or change. Asking `source.source_type()` for the classification of a notification source also removes a decision from the caller. Accepting an ID and a separately chosen source type would let the caller pair an event ID with the contract occurrence label.

The value of consuming a state is not that no partial state ever exists during computation. It is that failure need not leave the caller holding a partial state it can continue to use as valid. When that intermediate state is illegal, an `into_` operation returning `Result<T, E>` can make it unobservable on error, provided it has not escaped through aliases or side effects. With `&mut self`, an early `?` may leave it observable. If the intermediate state is legitimate business progress, model an ordered workflow instead of forcing atomicity. Consuming in-memory state does not roll back external writes.

Use the same reasoning for resources. For an adapter with rollback-on-drop semantics, a transaction API can move the transaction into a closure and require its return on success before committing. Error or unwind then follows the cleanup path rather than relying on each caller to remember rollback. The signature and adapter together own the protocol; choose it from the actual cleanup guarantees, not a generic assumption that all transaction types behave identically.

Ownership friction is a diagnostic signal, like the urge to comment. Trace clones before adding more: a value stored in several places, or reconstructed by an entry point that was already handed it, can reveal undecided ownership. Sometimes instance data includes what belongs to the type: a `thiserror` message can live in the error declaration while each value carries only a `Copy` ID. One owner leads to moves and borrows; genuinely shared lifetime may call for `Arc`. If copying exists only to make a transaction candidate, expose the operation that preserves that commit protocol, not unrestricted lifecycle duplication. Renaming `clone` alone changes no guarantee.

## Abstraction: shared laws, not matching syntax

An abstraction lets consumers rely on what several implementations genuinely share. A private trait with one impl, one concrete caller, and no generic use unifies nothing and substitutes nothing. Its method syntax sends the reader searching for an implementation when a free function in the same file would show the operation directly. Multiple real implementations, a generic consumer including substitution at an actual test boundary, or a useful public extension API can justify a trait. An imagined second implementor that would need a different signature does not establish that common contract.

When types must pair, associated types express the correspondence once instead of making every caller combine independent parameters correctly. For example, suppose the same operation must load events by `EventId` and contract occurrences by `ContractOccurrenceId`. A generic lookup can require the ID type selected by its source:

```rust
trait Source {
    type Id;
    type Record;
    fn lookup(&self, id: Self::Id) -> Option<&Self::Record>;
}

fn find<S: Source>(source: &S, id: S::Id) -> Option<&S::Record> {
    source.lookup(id)
}
```

If the event source sets `Id = EventId`, passing a contract occurrence ID fails to compile at each generic call site. The implementation must still choose the right pairing. If all callers already know their concrete source and share no operation, separate functions with concrete ID types express the same constraint more directly.

Semantic families are discovered from the operations and laws that remain after unjustified capabilities are removed, not imposed because implementations look alike. Several `u64 + checked_next` wrappers can have different owners and authority. Shared implementation machinery need not declare shared meaning. A semantic trait states the common law for consumers; a semantic macro, derive or `macro_rules!`, implements that same-named trait and the capability closure it requires. A macro that merely repeats methods leaves consumers without a common law to rely on and makes accidental extra capabilities harder to distinguish from the contract. Generate standard traits only when the role requires them. Shared instant representation, for example, does not imply `Copy`, `Ord`, or a not-in-the-future rule. Concrete inherent methods may coexist for ergonomics when generated from the same law, not independently reimplemented. New consumers may expose reasons to split a family; its current membership is a conclusion, not an eternal classification.

Apply the same reasoning to utility modules, managers, and helpers. Even a request for reuse does not establish a shared domain judgment: existing crates often supply the genuinely generic part, while the remainder differs by feature. Build the real second use before extracting speculative common structure. This concerns abstractions being declared, not a parameter's bounds. A function that serializes needs `T: Serialize` from its first caller because that bound describes its actual operation.

## Preserve guarantees across boundaries

A stable value invariant is not a permanent certificate of mutable state. Domain owns business meaning and transitions; Application owns use-case authorization context and cross-context resolution; Infrastructure owns storage interpretation and atomic commit. These boundaries matter because each has different evidence, not because every check belongs in a fixed layer by name. An internally proven calculation may be total while comparison with a persisted result still detects corruption. A cheap storage sanity constraint likewise does not prove that a reader understands the stored schema version.

When a decision requires current facts, another writer can invalidate them between reading and committing. Protect the dependencies that justify the decision, not only the records it modifies: even a no-op can assert that no action is needed on the basis of mutable state. Conversely, guarding facts the decision did not use creates unrelated conflicts without protecting its reasoning. Carry dependencies from the actual resolution path when the final event or response no longer reveals them. Choose the transaction, lock, version check, or constraint that preserves the relation; another proof object is unnecessary when the owner can enforce it directly.

Human and AI interfaces may differ in how they help compose or explain a command, not in the meaning of the command. A weaker raw mutation path creates a second authority for the same business decision, requiring invariants and fixes to be maintained twice. Keep both against the same Application semantics, authorization, and concurrency guarantees; adapt presentation rather than duplicate the business model.

## Find the type that already enforces the rule

Check existing constructors, conversions, and deserializers before creating a parallel representation. A raw value may compile while bypassing the operation that establishes the guarantee. For example, in Cylenclar:

| Requirement | Existing owner | Where to look |
|---|---|---|
| A positive number of billing cycles | `BillingCycleCount` | `backend/domain/src/contract.rs` |
| A nonempty sequence with exactly one ongoing phase, at the end | `PricingSchedule` | `backend/domain/src/contract.rs` |
| A source kind consistent with its identifier | `NotificationSourceId` | `backend/domain/src/notification.rs` |
| A deduplication key derived from the source and notification kind | `DedupeKey::for_notification` | `backend/domain/src/notification.rs` |
