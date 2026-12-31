# Domain Docs

How the engineering skills should consume this repo's domain documentation when exploring the codebase.

## Before exploring, read these

- **`GLOSSARY.md`** at the repo root — the canonical vocabulary for this single-context repo. Read it before naming anything.

That is the only domain document in the codebase. There is no `GLOSSARY-MAP.md`, no per-context glossary, and no `docs/spec.md`: the old project spec was removed once the app as built became the source of truth, and its proposed layout was never built as written.

## Where things live (as built)

```
/
├── GLOSSARY.md                  ← canonical vocabulary, nothing else
├── docs/
│   ├── agents/                  ← issue tracker, triage labels, and this file
│   └── design.md                ← UI/design standards
└── src/
    ├── core/                    ← pure domain core: Entry/EntryKind, Command,
    │                              Feature, Action, fuzzy/ranking/frecency,
    │                              hotkey model, Settings schema, clipboard model
    ├── app/                     ← AppCore composition root, action execution,
    │                              clipboard actions
    ├── features/                ← the six built-in inline features
    │                              (applications, system_actions, calculator,
    │                              web_search, settings_feature, clipboard),
    │                              registered compile-time in builtin_features()
    ├── palette/                 ← palette window, Root Search, action panel,
    │                              clipboard view, separate Settings window
    ├── platform/                ← OS effects behind platform modules:
    │                              windows/, linux/, and a stub fallback
    ├── storage/                 ← JSON persistence (settings, clipboard,
    │                              currency rates, calculator history)
    ├── ui/                      ← shared design system
    └── main.rs, runtime.rs      ← entry point, agent mode, profile handling
```

There are no `src/search/`, `src/hotkeys/`, `src/actions/`, or `src/settings/` folders: search lives in `core/` (`fuzzy`, `ranking`, `frecency`), hotkeys in `core/hotkey.rs` plus `palette/hotkeys.rs` and the platform modules, actions in `core/action.rs` plus `app/actions.rs`, and settings in `core/settings.rs` plus the palette's settings code. Features are registered at compile time — there is no runtime plugin system, extension store, or dynamic loading.

## Decisions live in Linear, not in the codebase

- **Do not create ADRs in this repo.** No `docs/adr/`, no ADR files anywhere (including `src/<context>/docs/adr/`), and no decision log of any kind in the tree.
- **Do not recreate `docs/spec.md`** or any other spec file in the codebase. Specs, proposals, and architectural decisions — including the trade-off reasoning behind them — live in **Linear** (`linear.app/ardevdts`; see `docs/agents/issue-tracker.md` for the T3 issue tools).
- When work implements a recorded decision, reference the Linear issue key from the commit/PR description; do not copy the decision into the repo.
- `GLOSSARY.md` is vocabulary only: terms and their meanings, no rationale, no history, no implementation decisions. If you find an ADR or spec file in the tree, it is a leftover — flag it for removal instead of following it.

## Use the glossary's vocabulary

When your output names a domain concept (in an issue title, a refactor proposal, a hypothesis, a test name), use the term as defined in `GLOSSARY.md`. Don't drift to synonyms the glossary explicitly avoids.

If the concept you need isn't in the glossary yet, that's a signal: either you're inventing language the project doesn't use (reconsider) or there's a real gap. Note the gap for `/domain-modeling`, which updates `GLOSSARY.md` in the same change that resolves the term.

## Flag decision conflicts

If your output contradicts a term in `GLOSSARY.md` or a decision recorded in a Linear issue, surface it explicitly rather than silently overriding:

> _Contradicts LIN-000 (decision title), but worth reopening because…_
