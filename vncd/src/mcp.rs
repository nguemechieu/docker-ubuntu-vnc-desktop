//! MCP server over the Streamable HTTP transport, without sessions: one
//! JSON-RPC message per POST, answered with JSON.
//!
//! The screen and input tools wrap the same [`Agent`] calls as the HTTP
//! API; `exec`, the file tools and the clipboard tools are MCP only.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::agent::{self, Action, Agent, Bounds};
use crate::control::TAKEN_OVER;
use crate::wait;

/// Where agent input meets the person: the take over, and the record of
/// what the agent did.
pub trait InputGate: Send + Sync {
    fn taken_over(&self) -> bool;
    /// Note actions that ran.
    fn acted(&self, actions: &[Action]);
    /// Note an action that is not input, in words.
    fn did(&self, text: String);
}
use crate::clipboard::{self, ClipboardHub, Origin};
use crate::config::Config;
use crate::exec;
use crate::homefs::{self, Home};
use crate::record;
use crate::state::AppState;

/// Protocol versions this server speaks, newest first.
pub const PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26"];

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

fn point_props() -> Value {
    json!({
        "x": {"type": "integer", "minimum": 0, "description": "Screen x in pixels"},
        "y": {"type": "integer", "minimum": 0, "description": "Screen y in pixels"},
    })
}

fn button_prop() -> Value {
    json!({"type": "string", "enum": ["left", "middle", "right"], "default": "left"})
}

fn pair() -> Value {
    json!({"type": "array", "items": {"type": "integer", "minimum": 0}, "minItems": 2, "maxItems": 2})
}

/// Every tool takes `note`, the agent's reason, for the action log.
/// The tools `grant` may call.
pub fn tools_for(grant: &crate::tokens::Grant) -> Value {
    let mut all = tools();
    if let Some(list) = all.as_array_mut() {
        // Approvals are for tools that change something.
        let acts = SIDE_EFFECTS
            .iter()
            .filter_map(|t| crate::tokens::Scope::for_tool(t))
            .any(|s| grant.allows(s));
        list.retain(|t| match t["name"].as_str() {
            Some("request_approval" | "wait_approval") => acts,
            n => n
                .and_then(crate::tokens::Scope::for_tool)
                .is_none_or(|s| grant.allows(s)),
        });
    }
    all
}

pub fn tools() -> Value {
    let mut tools = tool_list();
    if let Some(list) = tools.as_array_mut() {
        for t in list {
            if t["name"]
                .as_str()
                .is_some_and(|n| SIDE_EFFECTS.contains(&n))
            {
                t["inputSchema"]["properties"]["idempotency_key"] = json!({
                    "type": "string",
                    "description": "Give a retry the key of the first try: if that try ran, its result comes back and nothing runs again",
                });
                t["inputSchema"]["properties"]["approval_id"] = json!({
                    "type": "string",
                    "description": "An approval the person granted for exactly this call, from request_approval or an earlier refusal",
                });
            }
            t["inputSchema"]["properties"]["note"] = json!({
                "type": "string",
                "description": "Why you take this step, e.g. \"open the login form\". Shown in the activity log.",
            });
        }
    }
    tools
}

/// Add the optional `observation_id` to an input tool's properties.
fn with_observation(mut props: Value) -> Value {
    props["observation_id"] = json!({
        "type": "string",
        "description": "The screenshot this input is aimed at; the latest when left out",
    });
    props
}

/// A stale observation as a tool error.
fn stale_error(s: &crate::observe::Stale) -> Value {
    let mut r = tool_error(s.message());
    r["structuredContent"] = json!({
        "error": "stale_observation",
        "observation_id": s.observation_id,
        "reason": s.reason,
    });
    r
}

fn tool_list() -> Value {
    let mut click = point_props();
    click["button"] = button_prop();
    click["count"] =
        json!({"type": "integer", "minimum": 1, "maximum": agent::MAX_CLICKS, "default": 1});
    let mut scroll = point_props();
    scroll["dx"] = json!({"type": "integer", "description": "Wheel clicks right (negative: left)"});
    scroll["dy"] = json!({"type": "integer", "description": "Wheel clicks down (negative: up)"});
    json!([
        {
            "name": "screenshot",
            "description": "Capture the desktop as PNG. Coordinates of the other tools are in screen pixels; the result says the screen size, which can differ from a scaled image, and an observation id. Input is checked against the latest screenshot, or the one its observation_id names: if the screen changed where it aims or another window became active, it is refused as a stale observation and you take a new screenshot.",
            "inputSchema": {"type": "object", "properties": {
                "max_width": {"type": "integer", "minimum": 1},
                "max_height": {"type": "integer", "minimum": 1},
            }},
            "annotations": {"readOnlyHint": true},
        },
        {
            "name": "click",
            "description": "Click a mouse button, at x/y if given, else at the current pointer position. count 2 is a double click.",
            "inputSchema": {"type": "object", "properties": with_observation(click)},
        },
        {
            "name": "move",
            "description": "Move the pointer to x/y.",
            "inputSchema": {"type": "object", "properties": with_observation(point_props()), "required": ["x", "y"]},
        },
        {
            "name": "drag",
            "description": "Press a button at from, move to to, release.",
            "inputSchema": {"type": "object", "properties": with_observation(json!({
                "from": pair(), "to": pair(), "button": button_prop(),
            })), "required": ["from", "to"]},
        },
        {
            "name": "scroll",
            "description": "Turn the mouse wheel, at x/y if given.",
            "inputSchema": {"type": "object", "properties": with_observation(scroll)},
        },
        {
            "name": "key",
            "description": "Press a key or chord in xdotool syntax, e.g. Return, ctrl+l, ctrl+shift+t, super, Page_Down, F5.",
            "inputSchema": {"type": "object", "properties": with_observation(json!({"keys": {"type": "string"}})), "required": ["keys"]},
        },
        {
            "name": "type",
            "description": "Type UTF-8 text into the focused window, including text that is not on the keyboard such as Chinese.",
            "inputSchema": {"type": "object", "properties": with_observation(json!({"text": {"type": "string"}})), "required": ["text"]},
        },
        {
            "name": "list_windows",
            "description": "List the open windows with title, class, geometry in screen pixels, and which one is active. On the labwc (Wayland) desktop x, y, width and height are null: Wayland does not tell other programs where windows are.",
            "inputSchema": {"type": "object", "properties": {}},
            "annotations": {"readOnlyHint": true},
        },
        {
            "name": "wait",
            "description": "Wait for the screen instead of taking screenshots in a loop. until \"change\" returns as soon as the screen differs from the last screenshot (or, with since \"now\" or without a screenshot, from the screen when the call starts); until \"idle\" returns once the screen has not changed for idle_ms, e.g. after a page load. After launching an app or opening a page, which may take a moment to start drawing, use until \"idle\" with change_first: true, so the wait does not return on the old screen before the new window shows. A blinking cursor or a clock does not count as a change. region watches part of the screen in screen pixels. The result says timed_out and changed; it holds a screenshot only with screenshot: true.",
            "inputSchema": {"type": "object", "properties": {
                "until": {"type": "string", "enum": ["change", "idle"]},
                "timeout_ms": {"type": "integer", "minimum": 1, "maximum": wait::MAX_TIMEOUT_MS, "default": wait::DEFAULT_TIMEOUT_MS},
                "idle_ms": {"type": "integer", "minimum": wait::MIN_IDLE_MS, "default": wait::DEFAULT_IDLE_MS, "description": "For until idle: quiet time, below timeout_ms"},
                "change_first": {"type": "boolean", "default": false, "description": "For until idle: first wait for the screen to change, then for it to settle; timeout_ms still applies"},
                "since": {"type": "string", "enum": ["screenshot", "now"], "default": "screenshot", "description": "For until change, or idle with change_first: what the screen is compared with"},
                "region": {"type": "object", "properties": {
                    "x": {"type": "integer", "minimum": 0},
                    "y": {"type": "integer", "minimum": 0},
                    "width": {"type": "integer", "minimum": 1},
                    "height": {"type": "integer", "minimum": 1},
                }, "required": ["x", "y", "width", "height"]},
                "screenshot": {"type": "boolean", "default": false},
                "max_width": {"type": "integer", "minimum": 1},
                "max_height": {"type": "integer", "minimum": 1},
            }, "required": ["until"]},
            "annotations": {"readOnlyHint": true},
        },
        {
            "name": "exec",
            "description": format!("Run a shell command with sh -c as the desktop user, in their home, with the desktop's display, runtime directory and session bus. Returns the exit code, stdout and stderr, each cut after {} KiB. On timeout the command's process group is killed. Output of programs left running in the background is not waited for; start GUI programs with `prog >/dev/null 2>&1 &`, then call wait with until \"idle\" and change_first: true to see their window.", exec::MAX_OUTPUT / 1024),
            "inputSchema": {"type": "object", "properties": {
                "command": {"type": "string"},
                "timeout_ms": {"type": "integer", "minimum": 1, "maximum": exec::MAX_TIMEOUT.as_millis() as u64, "default": exec::DEFAULT_TIMEOUT.as_millis() as u64},
            }, "required": ["command"]},
        },
        {
            "name": "read_file",
            "description": format!("Read a file in the desktop user's home; a relative path starts at the home. encoding text (UTF-8) or base64 for binary files. At most {} MiB.", homefs::MAX_FILE_BYTES >> 20),
            "inputSchema": {"type": "object", "properties": {
                "path": {"type": "string"},
                "encoding": encoding_prop(),
            }, "required": ["path"]},
            "annotations": {"readOnlyHint": true},
        },
        {
            "name": "write_file",
            "description": format!("Write a file in the desktop user's home, owned by that user; a relative path starts at the home. Missing directories are created and an existing file is replaced. content is text, or base64 with encoding base64. At most {} MiB.", homefs::MAX_FILE_BYTES >> 20),
            "inputSchema": {"type": "object", "properties": {
                "path": {"type": "string"},
                "content": {"type": "string"},
                "encoding": encoding_prop(),
            }, "required": ["path", "content"]},
        },
        {
            "name": "clipboard_get",
            "description": "Read the desktop clipboard as text.",
            "inputSchema": {"type": "object", "properties": {}},
            "annotations": {"readOnlyHint": true},
        },
        {
            "name": "clipboard_set",
            "description": "Put text on the desktop clipboard, ready to paste with ctrl+v.",
            "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]},
        },
        {
            "name": "browser_snapshot",
            "description": "Read the Chromium tab as text: its accessibility tree with a ref such as e12 on each element, across iframes, shadow roots and portals. Cheaper and more exact than a screenshot for web pages. Password fields show no value. Refs act only while this is the latest snapshot of the tab and the element still has the same role and name.",
            "inputSchema": {"type": "object", "properties": {
                "task": {"type": "string", "description": "A browser task id from browser_task_start: act only in that task's tabs"},
                "page": {"type": "string", "description": "A tab id from an earlier snapshot; the most recently used tab when left out"},
            }},
            "annotations": {"readOnlyHint": true},
        },
        {
            "name": "browser_click_ref",
            "description": "Click an element of the latest browser snapshot by its ref, with real mouse events. Refused when the element changed, moved under something else, or a newer snapshot exists: take a new snapshot. Before a click that cannot be undone, such as one that submits, pays, deletes or publishes, get the person's approval with request_approval.",
            "inputSchema": {"type": "object", "properties": {
                "task": {"type": "string", "description": "A browser task id from browser_task_start: act only in that task's tabs"},
                "ref": {"type": "string"},
                "snapshot_id": {"type": "string", "description": "The snapshot the ref comes from; the latest when left out"},
            }, "required": ["ref"]},
        },
        {
            "name": "browser_fill_ref",
            "description": "Replace the text of a field from the latest browser snapshot by its ref, as typed input.",
            "inputSchema": {"type": "object", "properties": {
                "task": {"type": "string", "description": "A browser task id from browser_task_start: act only in that task's tabs"},
                "ref": {"type": "string"},
                "text": {"type": "string"},
                "snapshot_id": {"type": "string"},
            }, "required": ["ref", "text"]},
        },
        {
            "name": "browser_run",
            "description": "Run up to 50 browser steps in the tab, finding elements by role and name as browser_snapshot shows them. Each step is one of goto, wait_for, click, fill, extract, assert or handoff (see the step schema). click, fill and assert wait up to 5 s for their element (timeout_ms); when a click starts work whose result the page shows later, such as a spinner and then \"Saved\", add a wait_for step for that result before going on. Mark with \"ask\": true every step that cannot be undone, one that submits, sends, pays, buys, deletes, publishes, or changes an account or settings: the run stops there for the person's approval, then resume with approval_id. The run stops at a checkpoint, with a snapshot, when an element is missing or ambiguous, the page moves to another site or an assertion fails, and hands sign-ins, captchas and handoff steps to the person. Run the same steps again with the same run_id and from to resume: steps that already acted are not repeated.",
            "inputSchema": {"type": "object", "properties": {
                "task": {"type": "string", "description": "A browser task id from browser_task_start: act only in that task's tabs"},
                "steps": {"type": "array", "items": crate::runs::step_schema(), "minItems": 1, "maxItems": crate::runs::MAX_STEPS},
                "run_id": {"type": "string", "description": "Name a run to resume it; a new one when left out"},
                "from": {"type": "integer", "minimum": 0, "default": 0},
                "approval_id": {"type": "string", "description": "The approval for the step the run stopped at"},
                "page": {"type": "string", "description": "A tab id; the most recently used tab when left out"},
            }, "required": ["steps"]},
        },
        {
            "name": "browser_task_start",
            "description": "Open a browser task: a new tab only this task acts on. isolated_context (the default) starts with no cookies or sign-ins and is thrown away when the task stops; shared_profile uses the browser's own profile with its sign-ins; profile names a profile the person set up, with its own sign-ins. None is a sandbox. Pass the task id to browser_snapshot, browser_click_ref, browser_fill_ref and browser_run.",
            "inputSchema": {"type": "object", "properties": {
                "name": {"type": "string", "description": "What the task is for, shown to the person"},
                "isolation": {"type": "string", "enum": ["isolated_context", "shared_profile", "named_profile"], "default": "isolated_context"},
                "profile": {"type": "string", "description": "A name from BROWSER_PROFILES: the task opens in that profile's own Chromium, which keeps its sign-ins between tasks and restarts"},
                "url": {"type": "string", "default": "about:blank", "description": "With an agent token, http or https only"},
            }, "required": ["name"]},
        },
        {
            "name": "browser_task_stop",
            "description": "Stop a browser task: close its tabs and, for isolated_context, throw away its cookies.",
            "inputSchema": {"type": "object", "properties": {
                "task": {"type": "string"},
            }, "required": ["task"]},
        },
        {
            "name": "browser_wait",
            "description": "Wait for the person to finish a handoff from browser_run: returns done, cancelled or still waiting.",
            "inputSchema": {"type": "object", "properties": {
                "handoff_id": {"type": "string"},
                "timeout_ms": {"type": "integer", "minimum": 0, "maximum": 600000, "default": 60000},
            }, "required": ["handoff_id"]},
            "annotations": {"readOnlyHint": true},
        },
        {
            "name": "actions",
            "description": "List the journal of actions that changed the desktop, newest first: action_id, tool, state (dispatched, confirmed, failed, uncertain, reconciled), times and a summary. An uncertain action was cut off while it ran, by a vncd restart, a timeout or a take over: look at the screen and settle it with resolve_action before acting on what it did.",
            "inputSchema": {"type": "object", "properties": {
                "state": {"type": "string", "enum": ["dispatched", "confirmed", "failed", "uncertain", "reconciled"]},
                "limit": {"type": "integer", "minimum": 1, "maximum": crate::journal::KEEP, "default": 20},
            }},
            "annotations": {"readOnlyHint": true},
        },
        {
            "name": "request_approval",
            "description": "Ask the person to approve one exact call before you make it, e.g. a click that submits, pays or deletes. Returns an approval_id; call wait_approval, then make the call with the same arguments and approval_id. The approval runs that call once, only while the screen still matches.",
            "inputSchema": {"type": "object", "properties": {
                "tool": {"type": "string", "enum": SIDE_EFFECTS},
                "arguments": {"type": "object"},
                "note": {"type": "string", "description": "What the call does and why, for the person"},
            }, "required": ["tool", "arguments"]},
        },
        {
            "name": "wait_approval",
            "description": "Wait for the person to approve or deny an approval: returns its status, pending, approved, denied, used or expired.",
            "inputSchema": {"type": "object", "properties": {
                "approval_id": {"type": "string"},
                "timeout_ms": {"type": "integer", "minimum": 0, "maximum": 600000, "default": 60000},
            }, "required": ["approval_id"]},
            "annotations": {"readOnlyHint": true},
        },
        {
            "name": "resolve_action",
            "description": "Settle an uncertain action after looking at the screen: happened true if it took effect, false if not.",
            "inputSchema": {"type": "object", "properties": {
                "action_id": {"type": "string"},
                "happened": {"type": "boolean"},
            }, "required": ["action_id", "happened"]},
        },
    ])
}

/// What an approval binds: the arguments without the note, keys and
/// the observation the agent named.
fn approval_md5(tool: &str, args: &Value) -> String {
    let mut what = args.clone();
    if let Some(o) = what.as_object_mut() {
        for k in ["note", "idempotency_key", "approval_id", "observation_id"] {
            o.remove(k);
        }
    }
    crate::journal::fingerprint(tool, &what)
}

/// The input action of a call to an input tool.
fn input_action(tool: &str, args: &Value) -> Option<Action> {
    if !matches!(tool, "click" | "move" | "drag" | "scroll" | "key" | "type") {
        return None;
    }
    let mut obj = args.as_object().cloned().unwrap_or_default();
    obj.remove("note");
    obj.remove("observation_id");
    obj.insert("type".into(), json!(tool));
    serde_json::from_value(Value::Object(obj)).ok()
}

/// Ask the person to approve `tool` with `args`; the pending approval.
pub async fn ask_approval(
    state: &Arc<AppState>,
    tool: &str,
    args: &Value,
    reason: String,
    agent: Option<&str>,
) -> Result<crate::approvals::Approval, String> {
    let action = input_action(tool, args);
    // Input is bound to the screen as it is when vncd asks.
    let observation_id = match &action {
        Some(_) => state.observe_now().await,
        None => None,
    };
    let targets = action
        .as_ref()
        .map(crate::observe::points)
        .unwrap_or_default();
    let mut shown = args.clone();
    let note = shown
        .as_object_mut()
        .and_then(|o| {
            o.remove("idempotency_key");
            o.remove("approval_id");
            o.remove("note")
        })
        .and_then(|v| v.as_str().map(String::from));
    let r = state.approvals.request(
        crate::approvals::Ask {
            tool: tool.to_string(),
            arguments: shown,
            args_md5: approval_md5(tool, args),
            targets,
            observation_id,
            reason,
            note,
            agent: agent.map(String::from),
        },
        record::now_ms(),
    );
    state.notify();
    r
}

fn pending_answer(a: &crate::approvals::Approval) -> Value {
    json!({
        "content": [{"type": "text", "text": format!(
            "Waiting for the person to approve {} ({}). Call wait_approval with approval_id {}, then make this call again with the same arguments and approval_id {}.",
            a.id, a.reason, a.id, a.id
        )}],
        "isError": true,
        "structuredContent": {"approval_id": a.id, "status": "pending", "expires_ms": a.expires_ms},
    })
}

/// `None` lets the call run; otherwise the answer that stops it.
async fn approval_gate(
    state: &Arc<AppState>,
    tool: &str,
    args: &Value,
    approval: Option<String>,
    agent: Option<&str>,
) -> Option<Value> {
    // A call that cannot run now neither asks nor spends an approval.
    if state.taken_over() {
        return None;
    }
    if let Some(id) = approval {
        let used = state
            .approvals
            .consume(&id, tool, &approval_md5(tool, args), record::now_ms());
        state.notify();
        let a = match used {
            Ok(a) => a,
            Err(r) => return Some(tool_error(r.message(&id))),
        };
        if let (Some(obs), Some(action)) = (&a.observation_id, input_action(tool, args))
            && let Err(s) = state
                .check_approved(obs, std::slice::from_ref(&action))
                .await
        {
            return Some(tool_error(format!(
                "The screen changed since the person approved {id}: {}. Take a screenshot and ask again.",
                s.reason
            )));
        }
        return None;
    }
    if !state.cfg.approval_required.contains(tool) {
        return None;
    }
    let reason = format!("APPROVAL_REQUIRED names {tool}");
    Some(match ask_approval(state, tool, args, reason, agent).await {
        Ok(a) => pending_answer(&a),
        Err(e) => tool_error(e),
    })
}

async fn request_approval_tool(state: &Arc<AppState>, args: Value, agent: Option<&str>) -> Value {
    #[derive(Deserialize)]
    struct Req {
        tool: String,
        arguments: Value,
        note: Option<String>,
    }
    let req: Req = match serde_json::from_value(args) {
        Ok(r) => r,
        Err(e) => return tool_error(format!("invalid arguments: {e}")),
    };
    if !SIDE_EFFECTS.contains(&req.tool.as_str()) {
        return tool_error(format!("{} needs no approval", req.tool));
    }
    if !req.arguments.is_object() {
        return tool_error("arguments must be an object".into());
    }
    let mut arguments = req.arguments;
    if let (Some(n), Some(o)) = (req.note, arguments.as_object_mut()) {
        o.insert("note".into(), json!(n));
    }
    match ask_approval(
        state,
        &req.tool,
        &arguments,
        "the agent asked".into(),
        agent,
    )
    .await
    {
        Ok(a) => json!({
            "content": [{"type": "text", "text": format!(
                "Asked the person: approval {} is pending. Call wait_approval with approval_id {}.", a.id, a.id
            )}],
            "structuredContent": {"approval_id": a.id, "status": "pending", "expires_ms": a.expires_ms},
        }),
        Err(e) => tool_error(e),
    }
}

async fn wait_approval_tool(state: &Arc<AppState>, args: Value) -> Value {
    #[derive(Deserialize)]
    struct Req {
        approval_id: String,
        timeout_ms: Option<u64>,
    }
    let req: Req = match serde_json::from_value(args) {
        Ok(r) => r,
        Err(e) => return tool_error(format!("invalid arguments: {e}")),
    };
    let timeout = Duration::from_millis(req.timeout_ms.unwrap_or(60_000).min(600_000));
    let Some(a) = state.approvals.wait(&req.approval_id, timeout).await else {
        return tool_error(format!("unknown approval {}", req.approval_id));
    };
    let status = serde_json::to_value(a.status).unwrap_or_default();
    let next = match a.status {
        crate::approvals::Status::Approved => {
            "make the call now, with the same arguments and approval_id"
        }
        crate::approvals::Status::Pending => "the person has not answered yet; wait again",
        _ => "do not make the call",
    };
    json!({
        "content": [{"type": "text", "text": format!("approval {} is {}: {next}", a.id, status.as_str().unwrap_or(""))}],
        "structuredContent": {"approval_id": a.id, "status": status},
    })
}

/// The browser a task's tabs are in: a named profile's, or the default.
fn browser_of(state: &AppState, task: Option<&str>) -> Arc<crate::browser::Browser> {
    task.and_then(|t| state.tasks.profile_of(t))
        .flatten()
        .and_then(|p| state.profiles.get(&p).cloned())
        .unwrap_or_else(|| state.browser.clone())
}

async fn browser_tool(state: &Arc<AppState>, name: &str, args: Value) -> Value {
    let browser = browser_of(state, args.get("task").and_then(Value::as_str));
    if let Err(e) = browser.ensure().await {
        return tool_error(format!("Chromium is not running: {e}"));
    }
    let port = browser.port();
    let s = |k: &str| args.get(k).and_then(Value::as_str);
    let snaps = &state.snapshots;
    let tabs = crate::snapshot::pages(port).await.unwrap_or_default();
    let open: Vec<String> = tabs.iter().map(|p| p.id.clone()).collect();
    let task = s("task");
    // The tab this call acts on must be the task's, or no task's.
    let page = match name {
        "browser_snapshot" => s("page").map(String::from),
        _ => snaps.page_of(s("snapshot_id")),
    };
    let page = match (name, page) {
        ("browser_snapshot", page) => match state.tasks.resolve(task, page.as_deref(), &open) {
            Ok(p) => p,
            Err(e) => return tool_error(e),
        },
        (_, Some(p)) => match state.tasks.resolve(task, Some(&p), &open) {
            Ok(p) => p,
            Err(e) => return tool_error(e),
        },
        (_, None) => None,
    };
    let done = match name {
        "browser_snapshot" => {
            return match crate::snapshot::take(snaps, port, page.as_deref()).await {
                Ok(t) => {
                    let mine = |id: &str| match task {
                        Some(t) => state.tasks.holder(id).as_deref() == Some(t),
                        None => state.tasks.holder(id).is_none(),
                    };
                    let others: Vec<String> = tabs
                        .iter()
                        .filter(|p| p.id != t.page.id && mine(&p.id))
                        .map(|p| format!("{} \"{}\"", p.id, p.title))
                        .collect();
                    let mut head = format!(
                        "{} of tab {} \"{}\" {}",
                        t.id, t.page.id, t.page.title, t.page.url
                    );
                    if !others.is_empty() {
                        head.push_str(&format!("\nOther tabs: {}", others.join(", ")));
                    }
                    if t.truncated {
                        head.push_str(&format!(
                            "\nCut at {} characters; the rest of the page is left out.",
                            crate::snapshot::MAX_CHARS
                        ));
                    }
                    json!({
                        "content": [{"type": "text", "text": format!("{head}\n{}", t.text)}],
                        "structuredContent": {
                            "snapshot_id": t.id, "page": t.page.id, "url": t.page.url,
                            "title": t.page.title, "refs": t.refs, "truncated": t.truncated,
                        },
                    })
                }
                Err(e) => tool_error(format!("{e:#}")),
            };
        }
        "browser_click_ref" => match s("ref") {
            Some(r) => crate::snapshot::click(snaps, port, s("snapshot_id"), r).await,
            None => return tool_error("ref is required".into()),
        },
        _ => match (s("ref"), s("text")) {
            (Some(r), Some(t)) => crate::snapshot::fill(snaps, port, s("snapshot_id"), r, t).await,
            _ => return tool_error("ref and text are required".into()),
        },
    };
    match done {
        Ok(t) => text(t),
        Err(e) => tool_error(format!("{e:#}")),
    }
}

async fn browser_task_start_tool(state: &Arc<AppState>, args: Value, agent: Option<&str>) -> Value {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Req {
        name: String,
        isolation: Option<crate::tasks::Isolation>,
        url: Option<String>,
        profile: Option<String>,
    }
    let req: Req = match serde_json::from_value(args) {
        Ok(r) => r,
        Err(e) => return tool_error(format!("invalid arguments: {e}")),
    };
    let url = req.url.unwrap_or_else(|| "about:blank".into());
    if let Err(e) = crate::runs::check_url(&url, agent) {
        return tool_error(e);
    }
    if let Err(e) = state.tasks.check_room() {
        return tool_error(e);
    }
    use crate::tasks::Isolation;
    let (isolation, browser) = match (&req.profile, req.isolation) {
        (Some(p), None | Some(Isolation::NamedProfile)) => match state.profiles.get(p) {
            Some(b) => (Isolation::NamedProfile, b.clone()),
            None => {
                return tool_error(format!(
                    "no browser profile {p:?}; BROWSER_PROFILES names: {}",
                    state
                        .profiles
                        .keys()
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
        },
        (Some(_), Some(_)) => {
            return tool_error("a profile task is always isolation named_profile".into());
        }
        (None, Some(Isolation::NamedProfile)) => {
            return tool_error("isolation named_profile needs a profile".into());
        }
        (None, i) => (
            i.unwrap_or(Isolation::IsolatedContext),
            state.browser.clone(),
        ),
    };
    if let Err(e) = browser.ensure().await {
        return tool_error(format!("Chromium is not running: {e}"));
    }
    let isolated = isolation == Isolation::IsolatedContext;
    let (tab, context) = match crate::snapshot::new_tab(browser.port(), &url, isolated).await {
        Ok(r) => r,
        Err(e) => return tool_error(format!("cannot open a tab: {e:#}")),
    };
    let t = state.tasks.add(
        &req.name,
        crate::tasks::Opened {
            isolation,
            context,
            profile: req.profile,
            page: tab,
        },
        agent,
        record::now_ms(),
    );
    state.notify();
    let iso = serde_json::to_value(isolation).unwrap_or_default();
    json!({
        "content": [{"type": "text", "text": format!(
            "Browser task {} opened tab {} ({}). Pass task {} to the browser tools.",
            t.id, t.pages[0], iso.as_str().unwrap_or(""), t.id
        )}],
        "structuredContent": {"task": t.id, "page": t.pages[0], "isolation": iso},
    })
}

async fn browser_task_stop_tool(state: &Arc<AppState>, args: Value) -> Value {
    let Some(id) = args.get("task").and_then(Value::as_str) else {
        return tool_error("task is required".into());
    };
    let t = match state.tasks.act(id, crate::tasks::Action::Stop) {
        Ok(t) => t,
        Err(e) => return tool_error(e),
    };
    state.notify();
    stop_task_tabs(state, &t).await;
    text(format!("Stopped browser task {id} and closed its tabs"))
}

/// Close a stopped task's tabs and context.
pub async fn stop_task_tabs(state: &AppState, t: &crate::tasks::Task) {
    let browser = t
        .profile
        .as_ref()
        .and_then(|p| state.profiles.get(p).cloned())
        .unwrap_or_else(|| state.browser.clone());
    if let Err(e) =
        crate::snapshot::close_tabs(browser.port(), &t.pages, t.context.as_deref()).await
    {
        tracing::warn!("browser task {}: cannot close its tabs: {e:#}", t.id);
    }
}

static RUNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

async fn browser_run_tool(state: &Arc<AppState>, args: Value, agent: Option<&str>) -> Value {
    #[derive(Deserialize)]
    struct Req {
        steps: Vec<Value>,
        run_id: Option<String>,
        from: Option<usize>,
        approval_id: Option<String>,
        page: Option<String>,
        task: Option<String>,
    }
    let req: Req = match serde_json::from_value(args) {
        Ok(r) => r,
        Err(e) => return tool_error(format!("invalid arguments: {e}")),
    };
    if req.steps.is_empty() || req.steps.len() > crate::runs::MAX_STEPS {
        return tool_error(format!("give 1 to {} steps", crate::runs::MAX_STEPS));
    }
    if let Some(e) = req
        .steps
        .iter()
        .filter_map(|s| s["goto"].as_str())
        .find_map(|u| crate::runs::check_url(u, agent).err())
    {
        return tool_error(e);
    }
    let from = req.from.unwrap_or(0);
    if from >= req.steps.len() {
        return tool_error(format!("from must be below {}", req.steps.len()));
    }
    let browser = browser_of(state, req.task.as_deref());
    if let Err(e) = browser.ensure().await {
        return tool_error(format!("Chromium is not running: {e}"));
    }
    let open: Vec<String> = crate::snapshot::pages(browser.port())
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.id)
        .collect();
    let page = match state
        .tasks
        .resolve(req.task.as_deref(), req.page.as_deref(), &open)
    {
        Ok(p) => p,
        Err(e) => return tool_error(e),
    };
    let run_id = req.run_id.unwrap_or_else(|| {
        format!(
            "run_{}_{}",
            record::now_ms(),
            RUNS.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1
        )
    });
    crate::runs::Run {
        state,
        run_id,
        steps: req.steps,
        from,
        page,
        port: browser.port(),
        approval_id: req.approval_id,
        agent,
    }
    .go()
    .await
    .to_value()
}

async fn browser_wait_tool(state: &Arc<AppState>, args: Value) -> Value {
    #[derive(Deserialize)]
    struct Req {
        handoff_id: String,
        timeout_ms: Option<u64>,
    }
    let req: Req = match serde_json::from_value(args) {
        Ok(r) => r,
        Err(e) => return tool_error(format!("invalid arguments: {e}")),
    };
    let timeout = Duration::from_millis(req.timeout_ms.unwrap_or(60_000).min(600_000));
    let Some(h) = state.handoffs.wait(&req.handoff_id, timeout).await else {
        return tool_error(format!("unknown handoff {}", req.handoff_id));
    };
    let status = serde_json::to_value(h.status).unwrap_or_default();
    let next = match h.status {
        crate::runs::HandoffStatus::Done => {
            "the person is done; take a snapshot and run the remaining steps"
        }
        crate::runs::HandoffStatus::Waiting => "the person has not finished yet; wait again",
        crate::runs::HandoffStatus::Cancelled => {
            "the person will not do it; do not go on with this run"
        }
    };
    json!({
        "content": [{"type": "text", "text": format!("handoff {} is {}: {next}", h.id, status.as_str().unwrap_or(""))}],
        "structuredContent": {"handoff_id": h.id, "status": status},
    })
}

fn encoding_prop() -> Value {
    json!({"type": "string", "enum": ["text", "base64"], "default": "text"})
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn result(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn taken_over_error() -> Value {
    tool_error(format!(
        "{TAKEN_OVER}. Take a screenshot to see what they did, and try again after they hand back control."
    ))
}

fn tool_error(message: String) -> Value {
    json!({"content": [{"type": "text", "text": message}], "isError": true})
}

/// Handle one JSON-RPC message. `None` means it was a notification or a
/// response and gets no reply (HTTP 202).
/// Handle one JSON-RPC message from a client with `grant`.
pub async fn handle(
    state: Arc<AppState>,
    body: &[u8],
    grant: &crate::tokens::Grant,
) -> Option<Value> {
    let msg: Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => return Some(error(Value::Null, PARSE_ERROR, &e.to_string())),
    };
    let Some(obj) = msg.as_object() else {
        return Some(error(
            Value::Null,
            INVALID_REQUEST,
            "expected one JSON-RPC message",
        ));
    };
    let Some(method) = obj.get("method").and_then(Value::as_str) else {
        // A response from the client: nothing to do.
        return None;
    };
    let id = obj.get("id")?.clone();
    let params = obj.get("params").cloned().unwrap_or(json!({}));
    Some(match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str);
            let version = asked
                .filter(|v| PROTOCOL_VERSIONS.contains(v))
                .unwrap_or(PROTOCOL_VERSIONS[0]);
            result(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "vncd", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": "Linux desktop in a container. Take a screenshot first, then act with screen pixel coordinates.",
                }),
            )
        }
        "ping" => result(id, json!({})),
        "tools/list" => result(id, json!({"tools": tools_for(grant)})),
        "tools/call" => {
            let Some(name) = params.get("name").and_then(Value::as_str) else {
                return Some(error(id, INVALID_PARAMS, "missing tool name"));
            };
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            // Asking to approve a call needs what the call needs.
            let target = if name == "request_approval" {
                args["tool"].as_str().unwrap_or("")
            } else {
                name
            };
            // Named profiles keep sign-ins: they need a scope of their own.
            let profiled = target.starts_with("browser_")
                && (args["profile"].as_str().is_some()
                    || args["task"]
                        .as_str()
                        .and_then(|t| state.tasks.profile_of(t))
                        .flatten()
                        .is_some());
            let needs = crate::tokens::Scope::for_tool(target)
                .into_iter()
                .chain(profiled.then_some(crate::tokens::Scope::BrowserProfiles));
            if let Some(scope) = needs.into_iter().find(|s| !grant.allows(*s)) {
                return Some(result(
                    id,
                    tool_error(format!(
                        "This agent token does not allow {}; ask the person for a token with that scope",
                        scope.name()
                    )),
                ));
            }
            match call(state, name, args, grant.label()).await {
                Some(r) => result(id, r),
                None => error(id, INVALID_PARAMS, &format!("unknown tool {name:?}")),
            }
        }
        _ => error(
            id,
            METHOD_NOT_FOUND,
            &format!("method {method:?} not found"),
        ),
    })
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> anyhow::Result<T> {
    tokio::task::spawn_blocking(f).await?
}

fn text(text: impl Into<String>) -> Value {
    json!({"content": [{"type": "text", "text": text.into()}]})
}

/// Parse the arguments of a tool.
fn parse<T: serde::de::DeserializeOwned>(args: Value) -> Result<T, Value> {
    let args = if args.is_null() { json!({}) } else { args };
    serde_json::from_value(args).map_err(|e| tool_error(format!("invalid arguments: {e}")))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExecArgs {
    command: String,
    timeout_ms: Option<u64>,
}

/// `stop` reads `true` once the person took over and the command must end.
async fn exec_tool(
    cfg: &Config,
    args: Value,
    stop: Option<tokio::sync::watch::Receiver<bool>>,
) -> Value {
    let a: ExecArgs = match parse(args) {
        Ok(a) => a,
        Err(e) => return e,
    };
    let timeout = match a.timeout_ms {
        None => exec::DEFAULT_TIMEOUT,
        Some(ms) if ms >= 1 && ms <= exec::MAX_TIMEOUT.as_millis() as u64 => {
            Duration::from_millis(ms)
        }
        Some(_) => {
            return tool_error(format!(
                "timeout_ms must be between 1 and {}",
                exec::MAX_TIMEOUT.as_millis()
            ));
        }
    };
    let spec = exec::command_spec(cfg, &a.command);
    match exec::run(&spec, timeout, stop).await {
        Ok(o) => {
            let mut summary = match (o.timed_out, o.exit_code) {
                _ if o.taken_over => format!("{TAKEN_OVER}: the command was killed"),
                (true, _) => format!("timed out after {} ms, killed", timeout.as_millis()),
                (false, Some(c)) => format!("exit code {c}"),
                (false, None) => "exit code unknown".into(),
            };
            for (name, out, cut) in [
                ("stdout", &o.stdout, o.stdout_truncated),
                ("stderr", &o.stderr, o.stderr_truncated),
            ] {
                if out.is_empty() {
                    continue;
                }
                summary.push_str(&format!("\n--- {name} ---\n{out}"));
                if cut {
                    summary.push_str(&format!(
                        "\n[{name} cut after {} KiB]",
                        exec::MAX_OUTPUT / 1024
                    ));
                }
            }
            let mut r = text(summary);
            r["structuredContent"] = json!(o);
            if o.timed_out || o.taken_over {
                r["isError"] = json!(true);
            }
            r
        }
        Err(e) => tool_error(format!("{e:#}")),
    }
}

#[derive(Deserialize, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Encoding {
    #[default]
    Text,
    Base64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadArgs {
    path: String,
    #[serde(default)]
    encoding: Encoding,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WriteArgs {
    path: String,
    content: String,
    #[serde(default)]
    encoding: Encoding,
}

async fn read_file_tool(home: Home, args: Value) -> Value {
    let a: ReadArgs = match parse(args) {
        Ok(a) => a,
        Err(e) => return e,
    };
    let data = match blocking(move || home.read(&a.path)).await {
        Ok(d) => d,
        Err(e) => return tool_error(format!("{e:#}")),
    };
    match a.encoding {
        Encoding::Base64 => text(base64::engine::general_purpose::STANDARD.encode(&data)),
        Encoding::Text => match String::from_utf8(data) {
            Ok(s) => text(s),
            Err(_) => tool_error("the file is not UTF-8 text; read it with encoding base64".into()),
        },
    }
}

async fn write_file_tool(home: Home, args: Value) -> Value {
    let a: WriteArgs = match parse(args) {
        Ok(a) => a,
        Err(e) => return e,
    };
    let data = match a.encoding {
        Encoding::Text => a.content.into_bytes(),
        Encoding::Base64 => match base64::engine::general_purpose::STANDARD.decode(&a.content) {
            Ok(d) => d,
            Err(e) => return tool_error(format!("content is not base64: {e}")),
        },
    };
    let len = data.len();
    match blocking(move || home.write(&a.path, &data)).await {
        Ok(p) => text(format!("wrote {len} bytes to {}", p.display())),
        Err(e) => tool_error(format!("{e:#}")),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ClipboardArgs {
    text: String,
}

fn clipboard_set_tool(hub: &ClipboardHub, args: Value) -> Value {
    let a: ClipboardArgs = match parse(args) {
        Ok(a) => a,
        Err(e) => return e,
    };
    if a.text.len() > clipboard::MAX_TEXT_BYTES {
        return tool_error(format!(
            "the text has {} bytes, more than the limit of {}",
            a.text.len(),
            clipboard::MAX_TEXT_BYTES
        ));
    }
    hub.set(&a.text, Origin::Agent);
    text("done")
}

/// Tools that change the desktop: written in the journal before they run.
pub const SIDE_EFFECTS: &[&str] = &[
    "click",
    "move",
    "drag",
    "scroll",
    "key",
    "type",
    "exec",
    "write_file",
    "clipboard_set",
    "browser_click_ref",
    "browser_fill_ref",
];

/// Every tool's schema offers `note`; the tools that have no use for it
/// drop it before reading their arguments.
fn without_note(mut args: Value) -> Value {
    if let Some(o) = args.as_object_mut() {
        o.remove("note");
    }
    args
}

/// Run a tool, through the journal when it changes the desktop. `None`
/// for an unknown tool.
async fn call(
    state: Arc<AppState>,
    name: &str,
    mut args: Value,
    agent: Option<&str>,
) -> Option<Value> {
    use crate::journal::{Begin, State};
    match name {
        "actions" => return Some(actions_tool(&state, without_note(args))),
        "resolve_action" => return Some(resolve_tool(&state, without_note(args))),
        "request_approval" => return Some(request_approval_tool(&state, args, agent).await),
        "wait_approval" => return Some(wait_approval_tool(&state, without_note(args)).await),
        // Each step is journaled on its own, under the agent's name.
        "browser_task_start" => {
            if state.taken_over() {
                return Some(taken_over_error());
            }
            let gate: &dyn InputGate = state.as_ref();
            gate.did("Opened a browser task".into());
            return Some(browser_task_start_tool(&state, without_note(args), agent).await);
        }
        "browser_run" => {
            if state.taken_over() {
                return Some(taken_over_error());
            }
            let gate: &dyn InputGate = state.as_ref();
            gate.did("Ran browser steps".into());
            return Some(browser_run_tool(&state, args, agent).await);
        }
        _ => {}
    }
    if !SIDE_EFFECTS.contains(&name) {
        return call_tool(state, name, args).await;
    }
    let key = match args
        .as_object_mut()
        .and_then(|o| o.remove("idempotency_key"))
    {
        None | Some(Value::Null) => None,
        Some(Value::String(k)) => Some(k),
        Some(_) => return Some(tool_error("idempotency_key must be a string".into())),
    };
    let approval = match args.as_object_mut().and_then(|o| o.remove("approval_id")) {
        None | Some(Value::Null) => None,
        Some(Value::String(k)) => Some(k),
        Some(_) => return Some(tool_error("approval_id must be a string".into())),
    };
    let observation = args
        .get("observation_id")
        .and_then(Value::as_str)
        .map(String::from);
    // Why the agent acts is not part of what it does.
    let mut what = args.clone();
    if let Some(o) = what.as_object_mut() {
        o.remove("note");
    }
    let id = match state.journal.begin(
        name,
        &what,
        key.as_deref(),
        observation.as_deref(),
        agent,
        record::now_ms(),
    ) {
        Begin::Run(id) => id,
        Begin::Replay(r) => {
            let r = *r;
            let mut v = r.result.unwrap_or_else(|| {
                text(format!(
                    "{} already ran with this idempotency_key: {}",
                    r.action_id,
                    r.summary.unwrap_or_default()
                ))
            });
            v["_meta"] = json!({"action_id": r.action_id, "replayed": true});
            return Some(v);
        }
        Begin::Refuse(m) => return Some(tool_error(m)),
    };
    let mut r = match approval_gate(&state, name, &args, approval, agent).await {
        Some(refused) => refused,
        None => call_tool(state.clone(), name, args).await?,
    };
    let cut =
        r["structuredContent"]["timed_out"] == true || r["structuredContent"]["taken_over"] == true;
    let ended = if cut {
        State::Uncertain
    } else if r["isError"] == true {
        State::Failed
    } else {
        State::Confirmed
    };
    let summary = r["content"][0]["text"].as_str().unwrap_or("").to_string();
    state
        .journal
        .finish(&id, ended, &summary, &r, record::now_ms());
    r["_meta"] = json!({"action_id": id});
    Some(r)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ActionsArgs {
    state: Option<String>,
    limit: Option<usize>,
}

fn actions_tool(state: &AppState, args: Value) -> Value {
    let a: ActionsArgs = match parse(args) {
        Ok(a) => a,
        Err(e) => return e,
    };
    let filter = match a.state.as_deref() {
        None => None,
        Some(s) => match crate::journal::State::parse(s) {
            Some(s) => Some(s),
            None => return tool_error(format!("unknown state {s:?}")),
        },
    };
    let list = state
        .journal
        .list(filter, a.limit.unwrap_or(20).min(crate::journal::KEEP));
    let mut r = text(serde_json::to_string_pretty(&list).unwrap_or_default());
    r["structuredContent"] = json!({ "actions": list });
    r
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ResolveArgs {
    action_id: String,
    happened: bool,
}

fn resolve_tool(state: &AppState, args: Value) -> Value {
    let a: ResolveArgs = match parse(args) {
        Ok(a) => a,
        Err(e) => return e,
    };
    match state
        .journal
        .resolve(&a.action_id, a.happened, record::now_ms())
    {
        Ok(rec) => {
            let mut r = text(format!("{} resolved", rec.action_id));
            r["structuredContent"] = json!(rec);
            r
        }
        Err(e) => tool_error(e),
    }
}

/// Run a tool. `None` for an unknown tool.
async fn call_tool(state: Arc<AppState>, name: &str, args: Value) -> Option<Value> {
    let agent: Arc<dyn Agent> = state.agent.clone();
    let gate: &dyn InputGate = state.as_ref();
    let recorder = state.recorder.clone();
    // Tools that change the desktop wait for the user to resume; reads
    // keep working.
    if gate.taken_over()
        && matches!(
            name,
            "click"
                | "move"
                | "drag"
                | "scroll"
                | "key"
                | "type"
                | "exec"
                | "write_file"
                | "clipboard_set"
                | "browser_click_ref"
                | "browser_fill_ref"
                | "browser_run"
                | "browser_task_start"
                | "browser_task_stop"
        )
    {
        return Some(taken_over_error());
    }
    let (args, note) = match args {
        Value::Object(mut o) => {
            let note = o.remove("note");
            (
                Value::Object(o),
                note.and_then(|n| n.as_str().map(str::to_owned)),
            )
        }
        v => (v, None),
    };
    // Commands, files and the clipboard act on the desktop like input.
    if let Some(input) = record::tool_input(
        name,
        &args,
        note.as_deref(),
        recorder.text(),
        record::now_ms(),
    ) {
        recorder.agent_input(vec![input]).await;
    }
    if let Some(words) = crate::activity::tool_words(name, &args) {
        gate.did(words);
    }
    match name {
        "exec" => Some(exec_tool(&state.cfg, args, state.take_over_watch()).await),
        "read_file" | "write_file" => {
            let home = match Home::for_desktop(&state.cfg) {
                Ok(h) => h,
                Err(e) => return Some(tool_error(format!("{e:#}"))),
            };
            Some(if name == "read_file" {
                read_file_tool(home, args).await
            } else {
                write_file_tool(home, args).await
            })
        }
        "clipboard_get" => Some(text(state.clipboard.current().to_string())),
        "browser_snapshot" | "browser_click_ref" | "browser_fill_ref" => {
            Some(browser_tool(&state, name, args).await)
        }
        "browser_wait" => Some(browser_wait_tool(&state, args).await),
        "browser_task_stop" => Some(browser_task_stop_tool(&state, args).await),
        "clipboard_set" => Some(clipboard_set_tool(&state.clipboard, args)),
        "screenshot" => {
            let bounds: Bounds = match serde_json::from_value(args) {
                Ok(b) => b,
                Err(e) => return Some(tool_error(format!("invalid arguments: {e}"))),
            };
            let seen = state.clone();
            Some(
                match blocking(move || {
                    let s = agent.screenshot(bounds)?;
                    let id = seen.observed(&s.thumb);
                    Ok((s, id))
                })
                .await
                {
                    Ok((s, id)) => {
                        wait::SEEN.remember(&s.thumb);
                        json!({"content": [
                            {
                                "type": "image",
                                "mimeType": "image/png",
                                "data": base64::engine::general_purpose::STANDARD.encode(&s.png),
                            },
                            {
                                "type": "text",
                                "text": format!("screen {}x{}, image {}x{}, observation {id}", s.screen_width, s.screen_height, s.width, s.height),
                            },
                        ], "structuredContent": {
                            "screen_width": s.screen_width,
                            "screen_height": s.screen_height,
                            "width": s.width,
                            "height": s.height,
                            "observation_id": id,
                        }})
                    }
                    Err(e) => tool_error(format!("{e:#}")),
                },
            )
        }
        "wait" => {
            let req = match wait::Request::parse(args) {
                Ok(r) => r,
                Err(e) => return Some(tool_error(format!("invalid arguments: {e}"))),
            };
            Some(
                match blocking({
                    let seen = state.clone();
                    move || {
                        let mut a = wait::run(agent.as_ref(), &wait::SEEN, &req)?;
                        a.observation_id = a.shot.as_ref().map(|s| seen.observed(&s.thumb));
                        Ok(a)
                    }
                })
                .await
                {
                    Ok(a) => {
                        let summary = a.summary();
                        let mut content =
                            vec![json!({"type": "text", "text": summary.to_string()})];
                        if let Some(s) = &a.shot {
                            content.push(json!({
                                "type": "image",
                                "mimeType": "image/png",
                                "data": base64::engine::general_purpose::STANDARD.encode(&s.png),
                            }));
                        }
                        json!({"content": content, "structuredContent": summary})
                    }
                    Err(e) => tool_error(format!("{e:#}")),
                },
            )
        }
        "list_windows" => Some(match blocking(move || agent.windows()).await {
            Ok(w) => {
                let text = serde_json::to_string_pretty(&w).unwrap_or_default();
                json!({"content": [{"type": "text", "text": text}], "structuredContent": w})
            }
            Err(e) => tool_error(format!("{e:#}")),
        }),
        "click" | "move" | "drag" | "scroll" | "key" | "type" => {
            let mut obj = match args {
                Value::Object(o) => o,
                Value::Null => Default::default(),
                _ => return Some(tool_error("arguments must be an object".into())),
            };
            let observation = match obj.remove("observation_id") {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) => Some(s),
                Some(_) => return Some(tool_error("observation_id must be a string".into())),
            };
            obj.insert("type".into(), json!(name));
            let action: Action = match serde_json::from_value(Value::Object(obj)) {
                Ok(a) => a,
                Err(e) => return Some(tool_error(format!("invalid arguments: {e}"))),
            };
            let size = match blocking({
                let agent = agent.clone();
                move || agent.screen_size()
            })
            .await
            {
                Ok(s) => s,
                Err(e) => return Some(tool_error(format!("{e:#}"))),
            };
            let steps = match agent::plan(std::slice::from_ref(&action), size) {
                Ok(s) => s,
                Err(e) => return Some(tool_error(format!("{e:#}"))),
            };
            if let Err(s) = state
                .check_input(observation.as_deref(), std::slice::from_ref(&action))
                .await
            {
                return Some(stale_error(&s));
            }
            let done = action.clone();
            let inputs = record::agent_inputs(
                &[action],
                note.as_deref(),
                recorder.text(),
                record::now_ms(),
            );
            recorder.agent_input(inputs).await;
            Some(match blocking(move || agent.run(&steps)).await {
                Ok(()) => {
                    gate.acted(&[done]);
                    json!({"content": [{"type": "text", "text": "done"}]})
                }
                Err(e) => tool_error(format!("{e:#}")),
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn cfg_with_home(home: &std::path::Path) -> Config {
        let m: HashMap<String, String> = HashMap::new();
        let mut cfg = Config::from_lookup(|k| m.get(k).cloned()).unwrap();
        cfg.home = home.to_path_buf();
        cfg
    }

    fn text_of(v: &Value) -> &str {
        v["content"][0]["text"].as_str().unwrap()
    }

    #[test]
    fn new_tools_are_listed() {
        let tools = tools();
        let names: Vec<&str> = tools
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        for n in [
            "exec",
            "read_file",
            "write_file",
            "clipboard_get",
            "clipboard_set",
        ] {
            assert!(names.contains(&n), "{n}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn exec_runs_in_the_home() {
        crate::procs::become_subreaper();
        crate::procs::start_reaper().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let cfg = cfg_with_home(dir.path());
        let r = exec_tool(&cfg, json!({"command": "pwd; echo e >&2; exit 2"}), None).await;
        let real = dir.path().canonicalize().unwrap();
        assert_eq!(r["structuredContent"]["exit_code"], 2);
        assert_eq!(
            r["structuredContent"]["stdout"],
            format!("{}\n", real.display())
        );
        assert_eq!(r["structuredContent"]["stderr"], "e\n");
        assert!(r.get("isError").is_none());
        assert!(text_of(&r).starts_with("exit code 2\n--- stdout ---\n"));

        let r = exec_tool(
            &cfg,
            json!({"command": "sleep 10", "timeout_ms": 200}),
            None,
        )
        .await;
        assert_eq!(r["isError"], true);
        assert_eq!(r["structuredContent"]["timed_out"], true);
        assert!(text_of(&r).starts_with("timed out after 200 ms"));

        for bad in [
            json!({"command": "true", "timeout_ms": 0}),
            json!({"command": "true", "timeout_ms": 600_001}),
            json!({}),
            json!({"command": "true", "shell": "bash"}),
        ] {
            assert_eq!(
                exec_tool(&cfg, bad.clone(), None).await["isError"],
                true,
                "{bad}"
            );
        }

        let (_tx, taken) = tokio::sync::watch::channel(true);
        let r = exec_tool(&cfg, json!({"command": "echo hi; sleep 10"}), Some(taken)).await;
        assert_eq!(r["isError"], true);
        assert_eq!(r["structuredContent"]["taken_over"], true);
        assert!(text_of(&r).starts_with("Taken over by the user"), "{r}");
    }

    #[tokio::test]
    async fn file_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let home = || Home::new(dir.path().to_path_buf(), None);
        let r = write_file_tool(
            home(),
            json!({"path": "a/b.bin", "content": "AAEC/w==", "encoding": "base64"}),
        )
        .await;
        assert!(r.get("isError").is_none(), "{r}");
        assert_eq!(
            std::fs::read(dir.path().join("a/b.bin")).unwrap(),
            [0, 1, 2, 255]
        );
        let r = read_file_tool(home(), json!({"path": "a/b.bin", "encoding": "base64"})).await;
        assert_eq!(text_of(&r), "AAEC/w==");
        let r = read_file_tool(home(), json!({"path": "a/b.bin"})).await;
        assert_eq!(r["isError"], true);
        assert!(text_of(&r).contains("base64"));

        write_file_tool(home(), json!({"path": "t.txt", "content": "中文\n"})).await;
        assert_eq!(
            text_of(&read_file_tool(home(), json!({"path": "t.txt"})).await),
            "中文\n"
        );

        let r = read_file_tool(home(), json!({"path": "/etc/passwd"})).await;
        assert_eq!(r["isError"], true);
        let r = write_file_tool(
            home(),
            json!({"path": "x", "content": "!!", "encoding": "base64"}),
        )
        .await;
        assert_eq!(r["isError"], true);
        let r = read_file_tool(home(), json!({"path": "t.txt", "encoding": "hex"})).await;
        assert_eq!(r["isError"], true);
    }

    #[test]
    fn clipboard_set_reaches_the_desktop_bridges() {
        let hub = ClipboardHub::new();
        let mut rx = hub.subscribe();
        let r = clipboard_set_tool(&hub, json!({"text": "你好"}));
        assert_eq!(text_of(&r), "done");
        let c = rx.try_recv().unwrap();
        assert_eq!(&*c.text, "你好");
        assert_eq!(c.origin, Origin::Agent);
        assert!(c.origin.is_remote());
        assert_eq!(&*hub.current(), "你好");

        let big = "a".repeat(clipboard::MAX_TEXT_BYTES + 1);
        assert_eq!(
            clipboard_set_tool(&hub, json!({"text": big}))["isError"],
            true
        );
        assert_eq!(clipboard_set_tool(&hub, json!({}))["isError"], true);
    }
}
