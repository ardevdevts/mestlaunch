# Issue tracker: Linear

Issues and specs for this repo live in Linear at `linear.app/ardevdts`. Use the T3 issue tools for all operations.

## Conventions

- **Create an issue**: `create_issue` with a title and body; pass `labels` and `assignees` when known. Before the first `create_issue` of a session, check the target team/project with `list_issues` and confirm with the user if it isn't clear which one corresponds to mestlaunch (the connected project may belong to a different project, e.g. `PER-*`).
- **Read an issue**: `read_issue` with its `key` or `url`; returns body, state, labels, assignees, comments, and linked pull requests.
- **List issues**: `list_issues` with optional `query`, `state` (`open` by default, `closed`, or `all`), and `limit`; follow `nextCursors` to paginate.
- **Comment on an issue**: `comment_on_issue` with the issue key or URL and `body`.
- **Change state**: `set_issue_state` with the issue key/URL and the target state name (`read_issue` lists available states under `states`).
- **Link to a thread**: `link_issue` so T3 Code shows the issue beside the thread; `unlink_issue` to remove.
- **UI fallback**: use the Linear web UI for steps the T3 issue tools don't support (creating/editing labels, sub-issues, relations). No `linear` CLI is installed in this environment.

File issues only into the user's own workspace.

## Pull requests as a triage surface

**PRs as a request surface: no.** _(Set to `yes` if this repo treats external PRs as feature requests; `/triage` reads this flag.)_

## When a skill says "publish to the issue tracker"

Create a Linear issue.

## When a skill says "fetch the relevant ticket"

Read it with `read_issue`.
