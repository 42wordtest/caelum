# Local control API

The desktop that holds the workspace lock listens on `127.0.0.1` while it is
running. Read `~/.caelum/workspace-v1.api.json` for the port and bearer token.
With `CAELUM_STATE` or `CAELUM_RUNE_STATE`, replace the state file's extension
with `api.json`. This owner-only file is replaced at startup and removed on exit.
The token grants access to all workspace sessions. Browser origins are rejected.

```sh
record="$HOME/.caelum/workspace-v1.api.json"
api() {
  curl --noproxy '*' -sS -H "Authorization: Bearer $(jq -r .token "$record")" \
    "http://127.0.0.1:$(jq -r .port "$record")$1" "${@:2}"
}
api /openapi.json
api /api/worktrees
api /api/sessions
api /api/sessions --json '{"worktree":"/path/to/open/checkout","provider":"opencode","prompt":"Review the diff"}'
api "/api/sessions/$id/prompt" --json '{"prompt":"Summarize your findings"}'
api "/api/sessions/$id"
page=$(api "/api/sessions/$id/messages")
if next_cursor=$(jq -er .next_cursor <<<"$page"); then
  api "/api/sessions/$id/messages?cursor=$next_cursor"
fi
api /api/events -N
```

Use an available open checkout and `codex`, `opencode` or `antigravity`.
Creation returns 201 and a session object. Without a prompt, the provider starts
on the first submission. The UUID belongs to the Desktop session, including
before a provider thread exists, and survives workspace restore. The list
includes archived sessions; forgotten sessions are omitted.
Prompts are literal text, limited to 256 KiB including JSON. A 202 submission
means accepted, possibly queued. Check `status`, `queued` and `error` for progress.
On timeout, check history before resending: a prompt may already have been accepted.

The SSE stream sends an initial `change` and coalesced invalidations
for runtime events and API mutations. Refresh the relevant resource on change.

## Multiple local projects

In a local Codex session, open the project selector and choose **Add** beside
a checkout. Choose read-only, read & write, or a new writable worktree with
its own base and branch. Select a member again to change access or remove it.
Create worktrees one at a time; a failed creation leaves earlier worktrees in
place. To save the selection, type a name in the picker and choose **Save
group**. Search for the exact name to replace or delete a group.

Use the canonical paths returned by `worktrees_list`. The primary `worktree`
owns the conversation. All roots must be open, distinct, non-overlapping local
Git checkouts. SSH, Boat, OpenCode and Antigravity do not support this mode.

```sh
api /api/groups --json '{
  "name":"Caelurium",
  "group":{"worktree":"/projects/caelum","projects":[
    {"worktree":"/projects/nova","access":"write"},
    {"worktree":"/projects/conflux","access":"read"}
  ]}
}'
api /api/sessions --json '{"worktree":"/projects/caelum","provider":"codex","group":"Caelurium"}'
api "/api/sessions/$id/projects" --json '{"projects":[]}'
api /api/groups/delete --json '{"name":"Caelurium"}'
```

The corresponding MCP tools are `groups_save`, `sessions_create`,
`sessions_projects` (include `id`) and `groups_delete`. `groups_list` reads
`GET /api/groups`. `sessions_status` includes the session's `projects`.
Passing `projects` at launch replaces the group's additional checkouts for
that session. Saving or deleting the group never updates existing sessions.
Membership changes require an idle session and apply to the next turn.

Codex receives a workspace-write sandbox with the primary checkout as cwd
and only `write` members as extra writable roots. It can read outside these
roots. Network access, implicit writable temporary directories and sandbox
escalation are disabled for these turns, including after clearing the list.
In Changes, use the terminal beside a writable checkout to commit, push or
run `gh pr create` from that repository outside the agent sandbox.

## Session history

`GET /api/sessions/{id}/messages` and MCP `sessions_read` return `messages` in
chronological order, up to 50 at a time, newest page first. Start with just the
session ID. Pass the opaque `next_cursor` as `cursor` on the next request until
it is null. Prepend each older page to reconstruct the conversation.

The cursor points just before the oldest entry returned. New messages and
streaming updates do not move that boundary. For example, after reading 51–100,
the next page is 1–50 even if 101 arrives. Read the latest page again to see
new entries or updated content.

If older provider history needs loading, HTTP 202 (MCP `status: "loading"`)
echoes the requested cursor or offset. Retry with the same arguments.

A rewind, a provider switch or the removal of the boundary entry invalidates
the cursor. An invalid cursor or one from another session returns HTTP 409
(MCP tool error). Restart pagination without the cursor. After a desktop
restart, rediscover the session ID first; old IDs return 404.

Existing clients can still pass `next_offset` as `offset` until null. Offsets
count from the live tail, so changes can repeat or skip entries. Supplying both
`cursor` and `offset` is an error (HTTP 400).

## Saved SSH machines

`GET /api/machines` returns saved IDs, names and addresses. Use an ID when
names repeat. The following routes take JSON and only contact a saved endpoint,
using Desktop's OpenSSH configuration, agent and strict host-key checks.

| POST route | Required fields | Optional fields |
| --- | --- | --- |
| `/api/ssh/worktrees` | `machine` | `worktree` (inspect one absolute Git root) |
| `/api/ssh/worktrees/create` | `machine`, `worktree`, `base`, `branch` | |
| `/api/ssh/sessions` | `machine`, `worktree`, `provider` (`opencode` or `codex`) | `model`, `effort` (alias `variant`), `expected_branch`, `title`, `prompt` |

Worktree rows contain `machine` (ID), `machine_name`, `path`, `branch` (null
for detached HEAD) and `available`. Session results use `worktree` for the
physical path and include the same machine identity, branch, model and effort.
The separate launch route prevents older desktops from treating SSH paths as
local paths. Subsequent reads and prompts use the normal UUID routes above.
See the [five-session MCP example](opencode.md#running-sessions-on-a-saved-ssh-machine).
