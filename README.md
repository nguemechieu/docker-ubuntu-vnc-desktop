# DeskDuet

English | [繁體中文](README.zh-TW.md)

[![ci](https://github.com/fcwu/deskduet/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/fcwu/deskduet/actions/workflows/ci.yml)

*A desktop for humans and AI, in harmony.*

DeskDuet puts an Ubuntu or Debian desktop in a Docker container and opens it in your browser. Look in whenever you like: the Wayland desktops stream video and sound, and you can take the mouse at any moment.

Your AI agent works on the same desktop at the same time, through MCP or an HTTP API: screenshots, mouse, keyboard, and the browser through the DevTools protocol. You see every click it makes.

<img src="screenshots/agent-working.jpg" width=700 alt="The agent types into Chromium: its pointer is labelled Agent and the bar shows Agent working"/>

The desktop is Xfce, GNOME with the Ubuntu look, or labwc on Wayland.

DeskDuet was called `docker-ubuntu-vnc-desktop` until 6.x. Those images stay at `ghcr.io/fcwu/docker-ubuntu-vnc-desktop` and get no updates; pull `ghcr.io/fcwu/deskduet` instead.

The container runs one Rust program, `vncd`, as its entrypoint. It starts the VNC server and the desktop, keeps them running, and serves the browser client, the VNC WebSocket bridge and a small HTTP API. See [ARCHITECTURE.md](ARCHITECTURE.md).

<!-- @import "[TOC]" {cmd="toc" depthFrom=2 depthTo=2 orderedList=false} -->

<!-- code_chunk_output -->

- [Quick Start](#quick-start)
- [Features](#features)
- [Environment variables](#environment-variables)
- [Wayland desktops: video and sound](#wayland-desktops-video-and-sound)
- [Running behind a reverse proxy](#running-behind-a-reverse-proxy)
- [Extra programs](#extra-programs)
- [Agent API and MCP](#agent-api-and-mcp)
- [Troubleshooting and FAQ](#troubleshooting-and-faq)
- [License](#license)

<!-- /code_chunk_output -->

## Quick Start

Run the container and open port `6080`:

```shell
docker run -p 6080:80 -v /dev/shm:/dev/shm ghcr.io/fcwu/deskduet
```

Browse http://127.0.0.1:6080/

<img src="screenshots/ubuntu-26.04-xfce4.jpg" width=700/>

The toolbar floats at the top center of the page. It slides away two seconds after the pointer leaves it and leaves a small handle; touch the handle with the pointer to bring it back, or click the pin to keep it. Two settings there:

- **Sound starts off.** In `labwc` and `gnome` on Ubuntu 26.04, click the orange speaker button to hear the desktop; the page starts muted every time it opens. The button appears once the WebRTC picture is playing. The other images have no sound.
- **The desktop follows the browser window size.** To keep its size, turn off **Resize desktop with window** in Settings (the gear); the browser remembers the choice.

### Image tags

Images are published to `ghcr.io/fcwu/deskduet` for `linux/amd64` and `linux/arm64`. Each release publishes the tags `<version>-<base>-<flavor>`; `<version>` and `latest` are `<version>-ubuntu-26.04-xfce4` of the newest release.

| Base | Tags |
|------|------|
| Ubuntu 26.04 | `<version>-ubuntu-26.04-xfce4`, `<version>-ubuntu-26.04-gnome`, `<version>-ubuntu-26.04-labwc` |
| Ubuntu 24.04 | `<version>-ubuntu-24.04-xfce4`, `<version>-ubuntu-24.04-gnome` |
| Debian 13 | `<version>-debian-13-xfce4`, `<version>-debian-13-gnome` |

Every tag except `latest` starts with a release version, e.g. `7.0.0-ubuntu-26.04-xfce4`. To build an image yourself, see [DEVELOPMENT.md](DEVELOPMENT.md#build-and-run).

Pick the flavor by what you need:

| Flavor | Desktop | Display | Video and sound | Idle memory |
|--------|---------|---------|-----------------|-------------|
| `xfce4` | Xfce | X11 | no | about 130 MiB |
| `gnome` on 24.04 and Debian 13 | GNOME Shell | X11 | no | about 460 MiB |
| `labwc` | labwc with waybar, light | Wayland | yes, over WebRTC | about 80 MiB |
| `gnome` on 26.04 | Ubuntu Desktop (GNOME Shell 50) | Wayland | yes, over WebRTC | about 950 MiB |

Memory was measured on arm64. On Ubuntu, `gnome` looks like a fresh Ubuntu Desktop install: Yaru, the Ubuntu wallpaper and the dock. Power management and screen lock are not available, as the container has no systemd or logind.

<img src="screenshots/ubuntu-24.04-gnome.jpg" width=700/>

## Features

- **Video and sound** over WebRTC on `labwc` and Ubuntu 26.04 `gnome`; see [Wayland desktops](#wayland-desktops-video-and-sound).
- **Agent API and MCP**: screenshots, mouse, keyboard, windows and the browser; see [Agent API and MCP](#agent-api-and-mcp).
- **Screen size follows the browser window**, or stays fixed with `RESOLUTION=1920x1080`.
- **Drag files onto the desktop** to copy them into the user's home directory.
- **Type Chinese, Japanese and Korean** with your own computer's input method.
- **Clipboard** in both directions; automatic sync needs HTTPS or `localhost`.
- **Chromium** on every image.
- **HTTPS and sub-paths** through a reverse proxy; see [Running behind a reverse proxy](#running-behind-a-reverse-proxy).
- **Extra programs** started and restarted with the desktop; see [Extra programs](#extra-programs).

## Environment variables

The container works without any settings. To put a desktop on your network behind a password and work in it as your own user instead of root:

```shell
docker run -d -p 6080:80 \
  -e WEB_PASSWORD=web-secret \
  -e USER=doro -e PASSWORD=sudo-secret \
  -v /dev/shm:/dev/shm ghcr.io/fcwu/deskduet
```

| Variable | Default | Meaning |
|----------|---------|---------|
| `USER` | `root` | Desktop user, created on first start with `sudo` rights; the desktop runs as this user |
| `PASSWORD` | `ubuntu` | Password of `USER`, for `sudo`; not used for root |
| `LANG` | `C.UTF-8` | Locale of the desktop; set another UTF-8 locale if the image has it |
| `WEB_PASSWORD` | | Password of the web client and the HTTP API; see [Passwords](#passwords) |
| `COOKIE_NAME` | `deskduet_session_<port>` | Name of the login cookie; see [Passwords](#passwords) |
| `HTTP_PORT` | `80` | Port of the web client inside the container |
| `RELATIVE_URL_ROOT` | | Serve under `/<prefix>/` as well; see [Serving under a sub-path](#serving-under-a-sub-path) |
| `MODE` | `person` | `agent` for a desktop an AI agent drives while you watch: take over and hand back, a top bar, agent input recorded; see [A desktop for a person or for an agent](#a-desktop-for-a-person-or-for-an-agent) |
| `AGENT_API` | `true` | `false` turns off the screenshot, input, MCP and browser endpoints for AI agents; see [Agent API and MCP](#agent-api-and-mcp) |
| `OBSERVATION_CHECK` | `implicit` with `MODE=agent`, else `off` | Refuse input aimed at a screen that changed since the agent's screenshot: `implicit`, `strict` (also refuse input before any screenshot) or `off`; see [Input aimed at an old screen](#input-aimed-at-an-old-screen) |
| `BROWSER_PROFILES` | Names of browser profiles agents can open tasks in, separated by commas, such as `work,shop`: lowercase letters, digits and `-`, at most 8. Each is its own Chromium that keeps its sign-ins in `~/.config/deskduet/profiles/<name>`. Default none |
| `APPROVAL_REQUIRED` | Tools whose every agent call waits for the person's approval: any of `click`, `move`, `drag`, `scroll`, `key`, `type`, `exec`, `write_file`, `clipboard_set`, `browser_click_ref`, `browser_fill_ref`, separated by commas. Default none |
| `VNCD_STATE_DIR` | `/var/lib/deskduet` | Where vncd keeps the action journal; see [Retries and cut-off actions](#retries-and-cut-off-actions) |
| `TOP_BAR` | `control,recording,activity` with `MODE=agent` | Show the top bar instead of the dock on every page, e.g. `activity,logout`, `all` or `none`; see [Top bar](#top-bar) |
| `RECORD` | `off`, or `agent` with `MODE=agent` | Record the screen around input: `agent` for agent input, `all` for the person's input too, `off` for nothing; see [Activity log](#activity-log) |
| `RECORD_TEXT` | `false` | `true` stores typed text in the activity log; otherwise only how many characters were typed |
| `ACTION_LOG_DIR` | | Also write the activity log to this directory as `<seq>.json` and `<seq>.jpg` |
| `RESOLUTION` | follows the browser window | Fixed screen size such as `1920x1080` |
| `VNC_PASSWORD` | | Password for VNC viewers on port 5900 only; see [Passwords](#passwords) |
| `XVNC_ARGS` | | Extra [Xvnc](https://tigervnc.org/doc/Xvnc.html) arguments, e.g. `-ZlibLevel 1`; ignored with a warning on Wayland |
| `WEBRTC_PORT` | `8443` | Wayland only: UDP port of the WebRTC stream; publish it with `-p 8443:8443/udp` |
| `WEBRTC_HOST` | host of the page URL | Wayland only: address browsers send the WebRTC stream to; see [Wayland desktops](#wayland-desktops-video-and-sound) |
| `VNCD_LOG` | `info` | Log filter of `vncd`, e.g. `debug` |

`PASSWORD`, `WEB_PASSWORD` and `VNC_PASSWORD` are removed from the environment of every process in the desktop.

### Passwords

`WEB_PASSWORD` guards the page, the VNC WebSocket and every `/api/` path. Browsers get a login page; scripts and agents send `Authorization: Bearer <password>`. Without it, anyone who reaches the port controls the desktop.

A login lasts 7 days of disuse or until the container restarts. Its cookie is named after the port in the address, such as `deskduet_session_6081`, or `deskduet_session` without a port, so containers on different ports of one host stay logged in side by side and logging out of one leaves the others. Behind a reverse proxy, instances on different host names or [sub-paths](#serving-under-a-sub-path) keep separate cookies too. Set `COOKIE_NAME` when a proxy serves several instances under one host name and path, such as on two ports with the same upstream `Host`.

`VNC_PASSWORD` is for VNC viewers on port 5900 only. VNC uses just its first 8 characters with weak encryption, so keep port 5900 unpublished or bound to `127.0.0.1`.

## Wayland desktops: video and sound

`labwc` and `gnome` on Ubuntu 26.04 stream the desktop as H.264 video with Opus sound over WebRTC, with no sound device or kernel module on the host. Keyboard and mouse still go through VNC. Publish the WebRTC UDP port next to the web port, open the page and click the speaker button in the toolbar to turn the sound on:

```shell
docker run -p 6080:80 -p 8443:8443/udp ghcr.io/fcwu/deskduet:<version>-ubuntu-26.04-labwc
```

`labwc` is the light choice: the [labwc](https://labwc.github.io) compositor with a waybar panel, the foot terminal and Chromium, about 80 MiB at idle. To save memory its Chromium has no WebGL and draws in software. `gnome` on 26.04 is the full Ubuntu Desktop session of GNOME Shell 50, about 950 MiB at idle because GNOME Shell draws in software.

<img src="screenshots/ubuntu-26.04-labwc.jpg" width=700/>

- One UDP port, `8443`, serves every viewer; to use another, set `WEBRTC_PORT` and publish that one. If the browser cannot reach it within 5 seconds, the page shows the VNC picture instead. `?webrtc=0` uses VNC only.
- Behind a reverse proxy, set `WEBRTC_HOST` to an address of the Docker host that browsers can reach, since proxies do not forward UDP. There is no TURN server.
- In `labwc` with `VNC_PASSWORD`, VNC viewers on port 5900 also ask for a user name: the desktop user, `root` unless `USER` is set. The viewer has to support Apple Remote Desktop authentication. In `gnome` on 26.04 only the first 8 characters of `VNC_PASSWORD` count.
- In `labwc`, `/api/windows` gives no window position or size, because Wayland does not tell other programs where windows are.
- GNOME Files does not run as root: set `USER` to use it.

## Running behind a reverse proxy

The container serves plain HTTP only. For HTTPS, put a reverse proxy in front of it that terminates TLS and forwards everything, including WebSocket upgrades (`/websockify` and `/api/clipboard`), to the HTTP port.

The browser's automatic clipboard sync needs HTTPS or `http://localhost`, so remote users should put the desktop behind the TLS proxy.

**Caddy** obtains and renews certificates by itself and forwards WebSocket upgrades by default. A `Caddyfile` for a desktop container reachable as `desktop:80`:

```
desktop.example.com {
	reverse_proxy desktop:80
}
```

For a local test, use `localhost` as the site address and add `tls internal` to get a self-signed certificate.

![The desktop over HTTPS through Caddy](screenshots/reverse-proxy-caddy-https.jpg)

**nginx** needs the upgrade headers forwarded explicitly, and long timeouts for idle VNC and `/api/state` connections:

```nginx
map $http_upgrade $connection_upgrade {
    default upgrade;
    ''      close;
}

server {
    listen 443 ssl;
    server_name desktop.example.com;
    ssl_certificate     /etc/nginx/ssl/desktop.crt;
    ssl_certificate_key /etc/nginx/ssl/desktop.key;

    location / {
        proxy_pass http://127.0.0.1:6080;
        proxy_http_version 1.1;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection $connection_upgrade;
        proxy_set_header Host $host;
        proxy_read_timeout 1d;
        proxy_buffering off;
    }
}
```

**Cloudflare Tunnel** (`cloudflared`) needs no certificate or open port: point a public hostname at the container's HTTP service, for example `http://desktop:80`. WebSockets pass through without extra settings. Protect the hostname with Cloudflare Access or `WEB_PASSWORD`, since the desktop is otherwise open to anyone with the URL.

### Serving under a sub-path

To serve the desktop under a sub-path such as `https://example.com/desk/`, set `RELATIVE_URL_ROOT` to the path without leading or trailing slashes, and have the proxy forward `/desk/` unchanged, without stripping the prefix:

```shell
docker run -p 6080:80 -e RELATIVE_URL_ROOT=desk ghcr.io/fcwu/deskduet
```

The desktop is then at `http://127.0.0.1:6080/desk/` as well as at the root.

## Extra programs

Programs in `[program:<name>]` sections of `/etc/supervisor/conf.d/*.conf` are started after the desktop and restarted when they exit. Supported keys: `command`, `user`, `directory`, `environment`, `priority`, `autostart`. `DISPLAY=:1` is set for them; on Wayland they get `WAYLAND_DISPLAY` and Xwayland's `DISPLAY=:0` instead, and in GNOME on Wayland also `XAUTHORITY`.

```ini
[program:clock]
command=/usr/bin/xclock
user=doro
```

```shell
docker run -p 6080:80 -e USER=doro -v ${PWD}/clock.conf:/etc/supervisor/conf.d/clock.conf ghcr.io/fcwu/deskduet
```

To run a command once when the desktop starts, put a `.desktop` file in `~/.config/autostart` of the desktop user.

## Agent API and MCP

AI agents can take screenshots, click, type and list windows over HTTP or [MCP](https://modelcontextprotocol.io), with no VNC client and no `xdotool` in the image.

```shell
docker run -p 6080:80 -e WEB_PASSWORD=secret \
  -v /dev/shm:/dev/shm ghcr.io/fcwu/deskduet
```

Add it to Claude Code as an MCP server:

```shell
claude mcp add --transport http desktop http://localhost:6080/api/mcp \
  --header "Authorization: Bearer secret"
```

Then ask Claude in plain words. Some things to try:

- "Take a screenshot of the desktop and tell me what is open."
- "Open a terminal, run `uname -a` and `df -h /`, and tell me the output."
- "Open Chromium, go to https://example.com, scroll to the bottom and tell me the link text."
- "Drag the Chromium window to the bottom right of the screen."
- "Open http://host.docker.internal:3000 in Chromium, sign up with a test account and tell me if any page looks broken." (`host.docker.internal` is the Docker host; on Linux add `--add-host host.docker.internal:host-gateway` to `docker run`.)

The MCP tools are `screenshot`, `click`, `move`, `drag`, `scroll`, `key`, `type`, `list_windows` and `wait`. The same operations as plain HTTP:

```shell
curl -H 'Authorization: Bearer secret' -o screen.png 'http://localhost:6080/api/screenshot?max_width=1280'
curl -H 'Authorization: Bearer secret' -H 'Content-Type: application/json' http://localhost:6080/api/input -d '{"actions": [
  {"type": "click", "x": 640, "y": 400},
  {"type": "type", "text": "中文 hello"},
  {"type": "key", "keys": "ctrl+s"}
]}'
curl -H 'Authorization: Bearer secret' http://localhost:6080/api/windows
curl -H 'Authorization: Bearer secret' -H 'Content-Type: application/json' http://localhost:6080/api/wait -d '{"until": "idle", "idle_ms": 1000}'
```

- Coordinates are screen pixels. A scaled screenshot reports the real size in `X-Screen-Width`/`X-Screen-Height` (HTTP) or in its text (MCP).
- Actions: `move`, `click` (`button`, `count`), `down`/`up`, `drag` (`from`, `to`), `scroll` (`dx`, `dy` in wheel clicks), `key` (xdotool names such as `Return`, `ctrl+shift+t`, `super`), `type` (any UTF-8 text) and `wait` (`ms`). A request is checked as a whole before anything runs.
- `wait` saves screenshots in a loop. `{"until": "change"}` returns as soon as the screen differs from the last screenshot, or from the screen when the call starts with `"since": "now"` or when there was no screenshot yet. `{"until": "idle", "idle_ms": 1000}` returns once the screen has not changed for that long, e.g. after a page load. A still screen counts too, so right after launching an app or opening a page, before its window is drawn, add `"change_first": true`: the wait first waits for the screen to change from the last screenshot, or from the screen when the call starts with `"since": "now"`, then for it to settle. Both stop at `timeout_ms`, 10000 by default and 60000 at most. `region` (`x`, `y`, `width`, `height`) watches part of the screen, such as a progress bar. The answer has `timed_out` and `changed`, and a screenshot only with `"screenshot": true`, scaled with `max_width`/`max_height`. A blinking cursor or the panel clock does not count as a change, and neither does a single typed character on the whole screen: watch a `region` around the field for that. Changes come from the display server, so a wait costs nothing while the screen is still.
- The agent API controls the desktop like a VNC viewer does. Set `WEB_PASSWORD` whenever the port is reachable from other machines or from a browser you use for other sites. Requests from other web sites are refused. Set `AGENT_API=false` to turn the agent API off.

MCP also has tools for commands, files and the clipboard, so an agent does not have to type into a terminal and read the answer from a screenshot:

- `exec` (`command`, `timeout_ms`, default 30000, at most 600000): runs `sh -c` as the desktop user in their home, with the desktop's `DISPLAY` or `WAYLAND_DISPLAY`, `XDG_RUNTIME_DIR` and session bus, so `xdotool`, `wlr-randr` or `notify-send` reach the desktop. Returns the exit code, stdout and stderr, each cut after 64 KiB with a note. On timeout the whole process group is killed. Output of programs left in the background is not waited for: start a window with `mousepad >/dev/null 2>&1 &`.
- `read_file` (`path`, `encoding`) and `write_file` (`path`, `content`, `encoding`): a file in the desktop user's home, up to 8 MiB. A relative path starts at the home. `encoding` is `text` (UTF-8, the default) or `base64` for binary files. Paths outside the home are refused, also through symlinks. Written files belong to the desktop user, and missing directories are created.
- `clipboard_get` and `clipboard_set` (`text`): the desktop clipboard as text, in every flavor. Text set here is also offered to the browsers that show the desktop.

`exec` can do what the desktop's own terminal can do. `AGENT_API=false` turns these tools off with the rest of the agent API.

With `MODE=agent`, while the person has taken over, `exec`, `write_file` and `clipboard_set` get the same "Taken over by the user" error as the input tools; `read_file` and `clipboard_get` keep working. When they run, the bar and the dock show them as the agent's last action, "Ran a command", "Wrote notes.txt" or "Set the clipboard", never the command, the content or the text.

### Input aimed at an old screen

An agent clicks where it saw something in its last screenshot, a few seconds ago. If a dialog opened there or another window became active in between, the click would land on the wrong thing. With `OBSERVATION_CHECK=implicit`, the default with `MODE=agent`, vncd refuses such input instead:

- Every screenshot an agent gets is kept as an observation with an id such as `obs_12`: in the MCP `screenshot` result, in the `X-Observation-Id` header of `/api/screenshot`, and next to the picture of `wait` with `screenshot: true`.
- Input is checked against the latest screenshot, or the one its `observation_id` names. vncd compares the screen around each point the input aims at, and the active window with its position and size. A take over or hand back makes every screenshot stale.
- Refused input does nothing. MCP tools return an error starting with "Stale observation" and `structuredContent.error` `stale_observation`; `/api/input` answers `409`. The agent takes a new screenshot and tries again.

Keys and typing only check the active window. An agent that opens a menu and clicks an item without a screenshot in between gets the second click refused. `strict` also refuses input before the first screenshot; `off` checks nothing. Screenshots are shared by all clients: two agents on one desktop should pass `observation_id`.

### Retries and cut-off actions

Every action that changes the desktop, an MCP `click`, `move`, `drag`, `scroll`, `key`, `type`, `exec`, `write_file` or `clipboard_set` or a `POST /api/input`, is written into a journal before it runs. It gets an id such as `act_7`, in `_meta.action_id` of the MCP result or `actionId` of the HTTP answer.

- Give an action an `idempotency_key` when doing it twice would hurt, such as submitting a form. If the answer gets lost and the agent sends the same call with the same key, the first result comes back and nothing runs again. The same key with other arguments is refused. A key whose action failed may be used again.
- An action that was cut off, because vncd restarted, an `exec` timed out or you took over during an `exec`, is `uncertain`: it may or may not have happened. Its key is refused. The agent lists such actions with the MCP tool `actions` (`state: "uncertain"`), takes a screenshot, and settles each with `resolve_action` (`action_id`, `happened`).
- `GET /api/journal?state=uncertain&limit=20` lists the journal over HTTP.

The journal keeps the 500 newest actions in `journal.jsonl` under `VNCD_STATE_DIR`. It holds tools, ids, states and summaries; typed text and file contents are kept only in the results of actions with a key, at most 16 KiB each.

### Approving risky steps

Set `APPROVAL_REQUIRED` to the tools whose every call should wait for you, such as `APPROVAL_REQUIRED=exec,write_file`. The agent can also ask before any other step with the MCP tool `request_approval`, for a click that pays or submits.

- The call does not run. The page shows a card: what the agent wants to do, the points it aims at circled on the desktop, and its note, marked as the agent's words.
- Approve once lets exactly that call run, one time, within 10 minutes. Other arguments are refused, and so is input after the screen changed where it aims: the agent has to look again and ask again.
- The agent waits with `wait_approval`, then repeats the call with `approval_id`. Over HTTP, `POST /api/input` answers `202` with `approvalId`; wait on `GET /api/approvals/<id>?wait_ms=60000` and send the actions again with `approval_id`.

An approval stops an agent from approving itself only when the agent uses an agent token. With the web password, or without one, an agent can answer its own card the way the page does.

### Agent tokens

The web password opens everything: the page, every MCP tool, `exec`, files and Chromium with its cookies. Give agents tokens instead. Open the dock settings, choose Agent tokens, and make one per agent with only the scopes it needs:

| Scope | Opens | MCP tools | Can act as you |
|---|---|---|---|
| `desktop:observe` | Screenshots, the window list, waiting for the screen, the action journal | `screenshot`, `list_windows`, `wait`, `actions` |  |
| `desktop:act` | Mouse and keyboard on the desktop, typing into a terminal included | `click`, `move`, `drag`, `scroll`, `key`, `type`, `resolve_action` | yes |
| `browser:observe` | Read web pages as accessibility snapshots | `browser_snapshot`, `browser_wait` |  |
| `browser:act` | Open `http` and `https` pages and act on them through snapshot refs | `browser_click_ref`, `browser_fill_ref`, `browser_run`, `browser_task_start`, `browser_task_stop` |  |
| `browser:profiles` | Browser tasks in the profiles `BROWSER_PROFILES` names, with their sign-ins; needs `browser:act` too | — |  |
| `browser:cdp` | The Browser API at `/api/browser`: all of Chromium, its cookies and saved passwords included | — | yes |
| `exec` | Commands as the desktop user | `exec` | yes |
| `file:read` | Read files in the home | `read_file` |  |
| `file:write` | Write files in the home, startup scripts such as `.bashrc` included | `write_file` | yes |
| `clipboard:read` | Read the clipboard | `clipboard_get` |  |
| `clipboard:write` | Set the clipboard | `clipboard_set` |  |

"Can act as you": on a root desktop or with the default `PASSWORD`, these scopes can reach the web password, so the agent can act as you. See below.

```shell
claude mcp add --transport http desktop http://localhost:6080/api/mcp \
  --header "Authorization: Bearer ddt_1a2b3c4d_..."
```

- A token opens only the agent API. It cannot open the page, take over or hand back, or manage tokens.
- MCP lists only the tools a token allows; other calls get an error naming the missing scope, and HTTP answers `403`.
- Tokens can expire. Revoking one on the same page cuts its agent off at once, open CDP connections included.
- The journal records which token acted.
- The same over HTTP: `GET /api/tokens`, `POST /api/tokens` with `{"label": "...", "scopes": [...], "expires_in_hours": 24}`, `DELETE /api/tokens/<id>`, with the web password.

Tokens need `WEB_PASSWORD`; without it the agent API is open to everybody anyway. They are kept in `tokens.json` under `VNCD_STATE_DIR`, hashed; the token itself is shown once.

Tokens hold an agent back only when the desktop user cannot read the web password. A token with `desktop:act` can type into a terminal, so it can do what `exec` does. Run the desktop as another user with its own sudo password:

```bash
docker run -p 6080:80 -e WEB_PASSWORD=secret -e USER=doro -e PASSWORD=sudo-secret -e AGENT_API=true ghcr.io/fcwu/deskduet
```

- With `USER` left at `root`, a root terminal reads the web password. Only a token that cannot type, run commands, write files or use raw CDP stays limited.
- With `PASSWORD` left at `ubuntu`, the agent can guess the sudo password and become root.
- In both cases vncd logs a warning when a token is made, and the Agent tokens page shows it.

### A desktop for a person or for an agent

DeskDuet has two uses, and `MODE` picks the defaults for each. Settings you give yourself always win, and `MODE` does not turn the agent API on or off; that stays `AGENT_API`.

| | `MODE=person`, the default | `MODE=agent` |
|---|---|---|
| Who controls the desktop | you; agents may act too | the agent, until you take over |
| Top bar | none; the dock | `control,recording,activity`, unless `TOP_BAR` or `?bar=` says otherwise |
| Recording | off, unless `RECORD` is set | agent input, unless `RECORD` is set |

```shell
docker run -d -p 6080:80 -e MODE=agent -e WEB_PASSWORD=web-secret \
  -v /dev/shm:/dev/shm ghcr.io/fcwu/deskduet
```

### Watch the agent and take over

While an agent acts, the page draws its pointer with an "Agent" label and a ripple where it clicks, and the dock or the bar shows "Agent working" with the last action. Typed text shows as a count of characters, never as the text. The pointer shows only while the agent is in control.

With `MODE=agent`, either the agent or you control the desktop. It starts with the agent. As soon as you click, drag, scroll or type on the desktop in the web page, you take over: from then on `/api/input`, `/api/type` and the MCP tools that change the desktop answer `423 Locked` with "Taken over by the user", and MCP clients get it as a tool error the model can read. Any key takes over, a lone Shift or Ctrl included. Moving the mouse alone does not take over. Screenshots, `wait`, the window list and reads keep working, so the agent can see what you did. "Take over" in the bar or the dock does the same without touching the desktop. Only "Hand back" in the bar or the dock lets the agent act again. With `MODE=person` there is nothing to take over: agent input is never refused and `/api/control` answers 404.

<img src="screenshots/agent-taken-over.jpg" width=700 alt="After a click on the desktop the bar shows You are in control and Hand back"/>

`GET /api/control` answers `{"by": "agent"}` or `{"by": "person"}`, and `/api/state` reports it as `control`. The page takes over with `PUT /api/control` and `{"by": "person"}` and hands back with `{"by": "agent"}`, behind the web password like the rest of the API. There is no MCP tool for it, so an agent cannot take control back by itself.

#### What a take over stops

An agent can change the desktop in more than one way. A take over stops all of them:

| Way | While you are in control |
|---|---|
| `/api/input`, `/api/type`, MCP `click`, `move`, `drag`, `scroll`, `key`, `type` | refused with `423` |
| MCP `exec` | refused; a command still running when you take over is killed with its process group |
| MCP `write_file`, `clipboard_set` | refused |
| Browser API (`/api/browser`, `/json`, `/devtools`) | refused with `423`; open CDP connections are closed, so Playwright and other CDP clients have to reconnect after you hand back |
| Screenshots, `wait`, the window list, `read_file`, `clipboard_get` | keep working |

A program that a command started with `setsid` or `nohup` leaves the command's process group and is not killed, so long jobs that should outlive a take over can be started that way.

### Top bar

For a page that embeds DeskDuet, or a person who wants to see at a glance who is in control, the web client can show a bar at the top instead of the dock. It appears when the page URL has `?bar=`, when `TOP_BAR` is set, or with `MODE=agent`, which shows `control,recording,activity`; otherwise the dock stays. The bar shows exactly the items you list. Each item shows a tooltip when you point at it.

<img src="screenshots/top-bar-all.jpg" width=700 alt="The top bar with every item and the Settings popover open"/>

| Item | Shows |
|------|-------|
| `control` | who is in control, and Take over or Hand back; only with `MODE=agent` |
| `recording` | a red dot while the desktop is recorded around an input |
| `activity` | the agent's last action, and a button that opens the [Activity log](#activity-log) |
| `keys` | extra keys for the desktop: Ctrl, Alt, Win, Tab, Esc and Ctrl+Alt+Del |
| `clipboard` | clipboard sync with the desktop: text copied there shows up, text typed here goes there |
| `resize` | fit the desktop to the window, when the desktop can be resized |
| `fullscreen` | full screen |
| `settings` | screen scaling, image quality and view only |
| `logout` | log out, when `WEB_PASSWORD` is set |

List the items after `bar=`, separated by commas: `http://localhost:6080/?bar=activity,logout`, or `-e TOP_BAR=activity,logout` for every page; the URL wins, in either mode. `?bar=all` shows every item that applies. `?bar=none` shows neither bar nor dock, for a host page that builds its own controls on the API.

With `MODE=agent`, a click on the desktop still takes over when the bar leaves out `control`, but then there is no Hand back button. Whoever leaves `control` out hands back themselves, with the `deskduet:handback` message below or `PUT /api/control` and `{"by": "agent"}`.

Inside an `<iframe>` the bar is compact, and the host page can follow the state with `postMessage` and, with `MODE=agent`, take over and hand back:

<img src="screenshots/iframe-host.jpg" width=700 alt="A host page embeds DeskDuet with ?bar=activity and has its own Take over and Hand back buttons"/>

```html
<iframe id="desk" src="https://desk.example.com/?bar=activity"
        allow="clipboard-read; clipboard-write; fullscreen"
        style="width: 100%; height: 720px; border: 0"></iframe>
<script>
  const desk = document.getElementById('desk');
  const origin = 'https://desk.example.com';
  window.addEventListener('message', (e) => {
    if (e.origin === origin && e.data.type === 'deskduet:state') {
      console.log('in control:', e.data.by, 'recording:', e.data.recording);
    }
  });
  desk.addEventListener('load', () => {
    desk.contentWindow.postMessage({ type: 'deskduet:get' }, origin);
  });
  function takeOver() {
    desk.contentWindow.postMessage({ type: 'deskduet:takeover' }, origin);
  }
  function handBack() {
    desk.contentWindow.postMessage({ type: 'deskduet:handback' }, origin);
  }
</script>
```

| Message to DeskDuet | Does |
|---------------------|------|
| `{"type": "deskduet:takeover"}` | take over, like clicking on the desktop; `MODE=agent` only |
| `{"type": "deskduet:handback"}` | hand back to the agent; `MODE=agent` only |
| `{"type": "deskduet:get"}` | ask for the state |

The answer, and every later change, arrives as `{"type": "deskduet:state", "mode", "by", "recording", "agentAction"}`, with `by` null under `MODE=person`, sent only to the origin of the host page's last message. With `WEB_PASSWORD` the login cookie is `SameSite=Strict`, so the host page must be on the same site as DeskDuet, for example behind the same reverse proxy.

### Activity log

DeskDuet can record what the screen showed around each input, so you can see afterwards what an agent did and why. It records agent input with `MODE=agent` or `RECORD=agent`, and nothing by default. Open it with the Activity button in the dock or the `activity` item of the top bar. It lists the 20 newest records, newest first; click a picture to see it full size, and click it or press Escape to close it.

<img src="screenshots/activity-log.jpg" width=700 alt="The Activity panel lists frames before and after each agent input, with the agent note"/>

- Input opens a recording window. The screen just before the input is kept, then a sample every 500 ms is kept only when it differs from the last kept frame, and the screen 5 seconds after the last input is always kept. A blinking cursor or a clock does not count as a change.
- Each frame lists the inputs since the one before it, who made them, agent or person, and the agent's reason. Agents give the reason as `note` on `/api/input` or on any MCP tool:

```shell
curl -H 'Authorization: Bearer secret' -H 'Content-Type: application/json' http://localhost:6080/api/input -d '{
  "note": "open the login form",
  "actions": [{"type": "click", "x": 640, "y": 400}]}'
curl -H 'Authorization: Bearer secret' 'http://localhost:6080/api/actions?since=0'
curl -H 'Authorization: Bearer secret' -o frame.jpg http://localhost:6080/api/actions/12.jpg
```

- `RECORD=agent`, the default with `MODE=agent`, records windows opened by agents only; `RECORD=all` also the person's clicks and keys; `RECORD=off`, the default with `MODE=person`, nothing.
- `RECORD` only sets the mode at start. Change it while the desktop runs with the Off, Agent and All buttons in the Activity panel, where All is `all`, or over HTTP; turning it off ends the current recording at once:

```shell
curl -H 'Authorization: Bearer secret' http://localhost:6080/api/record
curl -X PUT -H 'Authorization: Bearer secret' -H 'Content-Type: application/json' \
  http://localhost:6080/api/record -d '{"mode": "off"}'
```

- There is no MCP tool for the mode on purpose: an agent should not be able to turn off the record of its own actions.
- The MCP tools `exec`, `write_file` and `clipboard_set` count as agent input too. A file is listed by its path and size, never its content.
- Typed text, `exec` commands and clipboard text are not stored unless `RECORD_TEXT=true`, only their length, since `vncd` cannot tell a password from anything else. Frames show whatever was on the screen; they are behind the web password like everything else.
- The last 500 records, at most 64 MiB of frames, are kept in memory. Set `ACTION_LOG_DIR` to keep them on disk as well.
- `RECORD_AFTER_MS`, `RECORD_INTERVAL_MS` and `RECORD_THRESHOLD`, a percentage of changed pixels, tune the window; their defaults are `5000`, `500` and `0.1`.

### Reading web pages: browser snapshot

Over MCP, an agent can read the Chromium tab as text with `browser_snapshot` and act on what it read with `browser_click_ref` and `browser_fill_ref`, with no outside browser tool:

```text
snap_3 of tab 141E3D57… "Sign in" https://example.com/login
- heading "Sign in" [e4]
- textbox "Email" [e6]
- textbox "Password" (password) [e7]
- button "Continue" [e8]
```

- Elements in iframes, cross-site iframes, shadow roots and portals are in the tree. Password fields never show their value.
- A ref works only from the latest snapshot of its tab, and only while the element keeps its role and name. Control changing hands retires every ref.
- A click scrolls the element into view and is refused when something covers it; it sends real mouse events. A fill replaces the field's text as typed input.
- Clicks and fills go through the action journal, stop on a take over, can need approval through `APPROVAL_REQUIRED`, and show in the activity log.
- The agent decides which clicks to ask you about: the tool tells it to call `request_approval` before a click that submits, pays, deletes or publishes. To make every click wait, add `browser_click_ref` to `APPROVAL_REQUIRED`.

On a page with nested and cross-site iframes, shadow roots, a portal and a virtualized list, a snapshot was about half the size of Playwright MCP's and took 9 ms against about 245 ms.

### Browser runs and handing steps to you

For routine flows the agent can send several steps at once with `browser_run`, finding elements by role and name instead of refs:

```json
{"run_id": "profile-1", "steps": [
  {"goto": "https://example.com/profile"},
  {"fill": {"role": "textbox", "name": "Display name", "text": "Ann"}},
  {"click": {"role": "button", "name": "Save"}},
  {"assert": {"text": "Saved"}}
]}
```

- `click`, `fill` and `assert` wait up to 5 seconds for their element, longer with `timeout_ms`. For a result that takes longer, such as a report that is generated after a click, the agent adds `{"wait_for": {"text": "Report ready", "timeout_ms": 60000}}`.
- The run stops at a checkpoint, with the page as a snapshot, when an element is still missing after the wait or more than one matches, when the page moves to a site the run did not name, or when an assertion fails.
- A step the agent marks `"ask": true` waits for your approval. The tool tells the agent to mark every step that submits, pays, deletes or publishes; `APPROVAL_REQUIRED` makes clicks or fills wait whatever the agent marks.
- A sign-in page, a captcha or a `handoff` step is handed to you: a card says what the agent needs. Take over, do it, and hand back, or press Done; "I will not" tells the agent to stop. The agent waits with `browser_wait`.
- Running the same steps again with the same `run_id` skips steps that already acted, so a resumed run does not save or submit twice.

### Browser tasks

An agent can open its own tab with `browser_task_start` and pass the task id to the browser tools, so two tasks, or a task and you, do not act on each other's tabs. Tools called without a task leave every task's tabs alone.

- `isolated_context`, the default, starts with no cookies or sign-ins and is thrown away when the task stops.
- `shared_profile` uses the browser's own profile: the task can use every site you are signed in to there.

Neither is a sandbox. Both run in the same Chromium as your own browsing, and a page in either can do whatever a web page can.

For sites an agent should use signed in, set `BROWSER_PROFILES`, such as `BROWSER_PROFILES=work`. A task started with `"profile": "work"` opens in that profile's own Chromium window, whose sign-ins stay between tasks and restarts; mount `~/.config/deskduet/profiles` to keep them across containers. Sign in once yourself: when a run reaches a sign-in page it hands the step to you, and the next tasks find you signed in. Agent tokens need the `browser:profiles` scope for these tasks.

Open tasks are listed in the dock. Take over pauses one task while the others go on, Hand back resumes it, and Stop closes its tabs.

### Browser API

The Chromium on the desktop also speaks the [Chrome DevTools Protocol](https://chromedevtools.github.io/devtools-protocol/) (CDP), at `/api/browser` on the web port. Browser tools then work with page structure and element references instead of pixels, in the same window the person watches. Three ways to use it:

| | Use it when | Web password |
|---|---|---|
| [Playwright MCP](https://github.com/microsoft/playwright-mcp) | the agent supports MCP, e.g. Claude Code | `Authorization` header |
| [agent-browser](https://github.com/vercel-labs/agent-browser) CLI | the agent only has a shell: scripts, `claude -p`, Codex | `token` in the WebSocket URL |
| CDP directly | your own code, e.g. Playwright or Puppeteer | `Authorization` header |

Playwright MCP gives the agent browser tools next to the desktop's own MCP server. Its answers carry a page snapshot, which costs more context:

```shell
claude mcp add browser -- npx @playwright/mcp@latest \
  --cdp-endpoint http://localhost:6080/api/browser \
  --cdp-header "Authorization: Bearer secret"
```

agent-browser is a shell command, so any agent can run it, and the agent asks for a snapshot only when it needs one. It cannot send headers and drops the path of an `http://` address, so pass the full WebSocket URL with the password as `token`:

```shell
WS=$(curl -s -H 'Authorization: Bearer secret' \
  http://localhost:6080/api/browser/json/version | jq -r .webSocketDebuggerUrl)
agent-browser --cdp "$WS?token=secret" open https://example.com
agent-browser snapshot
```

Without `WEB_PASSWORD`, `agent-browser --cdp http://localhost:6080` is enough. Publish the port on localhost only then: `-p 127.0.0.1:6080:80`.

Your own code connects like to any Chromium:

```js
const browser = await chromium.connectOverCDP('http://localhost:6080/api/browser', {
  headers: { Authorization: 'Bearer secret' },
});
```

- When Chromium is not running, the first request starts it on the desktop. If a Chromium that was started some other way is already open and the answer is 503, close it and try again.
- Chromium listens on 127.0.0.1:9222 inside the container only; agents reach it through the web port with the web password. The same paths are also served at the root (`/json/version`, `/devtools/...`) for clients that drop the path.
- Pages in that Chromium cannot open the DevTools ports, 9222 and 9230 to 9237 on any host: the policy `/etc/chromium/policies/managed/deskduet.json` blocks them, which is why Chromium says it is managed. Mount your own policies as single files next to it, without `URLBlocklist`, or copy its entries into yours.
- `token` works only on these paths. It puts the password in shell history and process lists, so prefer the header where the client can send one.
- CDP controls the whole browser, including the cookies and saved passwords of its profile.

### Keeping browser logins

Chromium keeps cookies and logins in the desktop user's home directory, which is gone when the container is removed. Put the home directory on a volume to keep them: `/root`, or `/home/<USER>` when `USER` is set.

```shell
docker run -p 6080:80 -e WEB_PASSWORD=secret \
  -v deskduet-home:/root -v /dev/shm:/dev/shm ghcr.io/fcwu/deskduet
```

On `docker stop`, `vncd` closes Chromium through the DevTools protocol so it writes its cookies first. Stop the container with `docker stop`; `docker kill` skips that.

## Troubleshooting and FAQ

1. Chromium crashes: give the container more shared memory with `-v /dev/shm:/dev/shm` or `--shm-size 2g`, https://github.com/fcwu/deskduet/issues/112
2. `docker pull` reports `manifest unknown`: add a release version to the tag, e.g. `7.0.0-ubuntu-26.04-xfce4`.
3. Run a program at login: put a `.desktop` file in `~/.config/autostart` of the desktop user, or use an [extra program](#extra-programs).

## Contributing

See [DEVELOPMENT.md](DEVELOPMENT.md) to build and test. To check a change in a running container, follow [`skills/verify-deskduet`](skills/verify-deskduet/SKILL.md) and the area files in [`docs/feature-map`](docs/feature-map/README.md). A pull request that changes something a person or an agent can see or call, such as the page, an environment variable, an endpoint or an MCP tool, updates the matching feature file too.

## License

See the LICENSE file for details.
