## Why

An agent token with only `browser:observe` and `browser:act` is meant to read and act on web pages, not to act as the person. Three ways led out of that limit:

- The listener on 127.0.0.1:6079 exists for the image health check but served the whole application without the web password. A page opened there could run commands and read and write files as the desktop user. Its `/websockify` was open to pages of other origins too, even with `WEB_PASSWORD` set.
- `goto` and a task's `url` took any URL, so a `file://` page showed files without the `file:read` scope, and a `javascript:` URL ran code in the open page.
- Chromium accepts DevTools clients from pages of its own DevTools port, so a page on 127.0.0.1:9222 had what the `browser:cdp` scope gives.

## What Changes

- The listener on 127.0.0.1:6079 is gone. `GET /api/health` on the web port needs no password, and the image health check asks it there.
- The second web port, 6081, is gone. It was the noVNC port behind nginx before 3.0.0 and has served the same as port 80 since.
- With an agent token, `goto` and a task's `url` take `http://`, `https://` and `about:blank` only.
- A Chromium policy blocks pages on the DevTools ports 9222 and 9230 to 9237.

## Capabilities

### Modified Capabilities
- `web-gateway`: one web port, with the health check on it without a password; limits on the URLs an agent token may open.
- `desktop-runtime`: pages cannot open the DevTools ports.

## Impact

- `vncd/src/main.rs`, `vncd/src/web.rs`, `vncd/src/mcp.rs`, `vncd/src/runs.rs`, `rootfs/etc/chromium/policies/managed/deskduet.json`, `README.md`, `ARCHITECTURE.md`, the feature map.
- Programs in the container that used port 6079 stop working; they use the web port, with a password or an agent token for anything but `/api/health`.
- Containers published with `-p <port>:6081` are published with `-p <port>:80` instead.
- Anyone who reaches the web port can see whether the desktop is healthy.
- Agents with a token that opened `file://` pages serve them over HTTP or use the web password.
- Chromium shows that it is managed, and no site on ports 9222 and 9230 to 9237 opens in it.
- Not part of this change: pages of another origin can still open `/websockify` and `/api/clipboard` on a port without a web password. Chromium sends no `Sec-Fetch-Site` with WebSockets, so a check needs `Origin`, which affects proxies that rewrite `Host`.
