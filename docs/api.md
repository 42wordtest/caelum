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
api "/api/sessions/$id/messages?offset=0"
api /api/events -N
```

Use an available open checkout and `codex`, `opencode` or `antigravity`.
Creation returns 201 and a session object. Without a prompt, the provider starts
on the first submission. IDs last for this run of the desktop; rediscover them
after restart. The list includes archived sessions; forgotten sessions are omitted.
Prompts are literal text, limited to 256 KiB including JSON. A 202 submission
means accepted, possibly queued. Check `status`, `queued` and `error` for progress.
On timeout, check history before resending: a prompt may already have been accepted.

History returns up to 50 entries in chronological order, starting with the latest
page. Pass `next_offset` as `offset` for older entries until null. Offsets count
from the live tail. A 202 history response means retry the same offset after
loading. The SSE stream sends an initial `change` and coalesced invalidations
for runtime events and API mutations. Refresh the relevant resource on change.
