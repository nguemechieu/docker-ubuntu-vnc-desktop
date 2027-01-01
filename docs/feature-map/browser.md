# Browser

The Chromium on the desktop as agents use it: snapshots and refs, batched runs, steps handed to the person, task spaces, named profiles, and raw CDP.

Specs: web-gateway: Browser snapshot, Acting on snapshot refs, Browser runs, Approvals and handoffs in runs, Browser task spaces, Per-task take over, Named browser profiles, Browser API, Browser API at the root, Browser API password in the URL. desktop-runtime: Browser DevTools port, Chromium closes cleanly at shutdown, Lean Chromium in the labwc flavor.

## Sub-features

- snapshot: MCP `browser_snapshot` gives `snap_N` with refs `eN`, iframes, shadow roots and portals included; password fields show `(password)`, never the value.
- refs: `browser_click_ref`, `browser_fill_ref`. A ref works only from the latest snapshot of its tab and while the element keeps its role and name; refused when covered. Journaled, stop on take over, can need approval.
- runs: `browser_run` with `run_id` and `steps` of kinds `goto`, `wait_for`, `click`, `fill`, `extract`, `assert`, `handoff`, each may carry `ask` and `note`. `click`, `fill` and `assert` wait up to 5 s; `wait_for` 10 s by default, at most 120 s. Checkpoints on a missing or ambiguous element, a site the run did not name, or a failed assertion. A tab is opened when none exists. Same `run_id` again skips steps that already acted.
- handoffs: a sign-in page, a captcha or a `handoff` step shows a card; the person takes over and hands back, or presses Done or "I will not". The agent waits with `browser_wait` (`hnd_N`).
- tasks: `browser_task_start` (`name` required; `isolation` `isolated_context` by default, `shared_profile` or `named_profile` with `profile`; `url`) gives `tsk_N` and its tab; pass `task` to the browser tools; `browser_task_stop`. Tools without a task leave task tabs alone. The dock lists open tasks with Take over, Hand back and Stop, through `POST /api/tasks/<id>` with `{"action": "take_over" | "hand_back" | "stop"}`; agent tokens are refused there.
- profiles: `BROWSER_PROFILES=work,shop`; each is its own Chromium with data in `~/.config/deskduet/profiles/<name>`; tokens need `browser:profiles`.
- URL limits: an agent token is refused `file:`, `javascript:` and other schemes in `goto` and in a task's `url`. Pages cannot open the DevTools ports 9222 and 9230 to 9237 ("This page is blocked"), by `/etc/chromium/policies/managed/deskduet.json`.
- Browser API: CDP at `/api/browser` and at the root (`/json`, `/devtools`), with the header or `?token=` on the WebSocket URL; the first request starts Chromium.

## How to reach it

MCP with `browser:observe` and `browser:act`, or the web password. With the web password, write test pages into the desktop user's home and open them as `file://` URLs, so no outside site is involved; an agent token opens only `http`, `https` and `about:blank`, so serve the folder with `python3 -m http.server` for it:

```sh
cat > /tmp/dd/report.html <<'HTML'
<button onclick="setTimeout(()=>document.body.insertAdjacentHTML('beforeend','<p>Report ready</p>'),7000)">Make report</button>
HTML
mcp.sh write_file "$(jq -n --rawfile c /tmp/dd/report.html '{path:"site/report.html",content:$c}')"
PAGE=file:///home/doro/site/report.html      # /root/... on a root desktop
```

## Driving it

```sh
mcp.sh browser_run '{"run_id":"r1","steps":[{"goto":"'"$PAGE"'"},{"click":{"role":"button","name":"Make report"}},{"wait_for":{"text":"Report ready"}}]}'
mcp.sh browser_snapshot '{}'
mcp.sh browser_click_ref '{"ref":"e3"}'
mcp.sh browser_run '{"run_id":"r2","steps":[{"goto":"'"$PAGE"'"},{"click":{"role":"button","name":"Make report"},"ask":true}]}'   # needs_approval
mcp.sh browser_task_start '{"name":"isolated check"}'
mcp.sh browser_run '{"task":"tsk_1","run_id":"r3","steps":[{"goto":"'"$PAGE"'"}]}'
```

- Handoff: a page with a password field, or a `{"handoff":"sign in to the test site"}` step: the run stops with `hnd_N` and the card shows. Press Done (`[data-finish="done"]`), or take over and hand back; `browser_wait` returns done; run again with the same `run_id` and `from`.
- Per-task take over: two tasks, take over one in the dock or with `POST /api/tasks/tsk_1 {"action":"take_over"}`; a run in it is refused ("the person took over browser task tsk_1"), a run in the other finishes.
- Profiles: `BROWSER_PROFILES=work`, start a task with `"profile":"work"`, sign in on a test page, stop the task, start another: still signed in. A token without `browser:profiles` is refused.

## Gotchas

- `/api/state` lists tasks under `.data.tasks`, with their tab ids in `pages`.
- A take over retires every ref; snapshot again after hand back.
- `wait_for` is for results that arrive after the 5 s auto-wait. On the test page above, an `assert` right after the click stops at a checkpoint ("assertion failed") because the text comes after 7 s; that is the expected behavior and the reason for `wait_for`.
- A Chromium started some other way, such as from the desktop menu before the first CDP request, makes the Browser API answer 503 until it is closed.
- `?token=` puts the password in shell history and process lists; use it only where the client cannot send headers.
- Neither task kind is a sandbox; both share the Chromium process with the person's browsing.
