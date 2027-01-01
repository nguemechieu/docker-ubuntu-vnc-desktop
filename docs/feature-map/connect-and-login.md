# Connect and log in

How a person or a script reaches the desktop: the page, the web password, sessions, sub-paths and proxies.

Specs: web-gateway: Web client, VNC over WebSocket, Health API, Relative URL root, Reverse proxy, Web password, Login page and sessions, Contrast and landmarks, Password credentials for scripts, Login throttling, Log out, Warning when the web side is open. desktop-runtime: Secrets are not inherited.

## Sub-features

- page: `index.html` loads noVNC in the iframe `#vncFrame` and connects over `/websockify`.
- login: with `WEB_PASSWORD`, browsers get a login page; the session lasts 7 days of disuse or until the container restarts.
- cookie: named `deskduet_session_<port>` after the port in the address, or `COOKIE_NAME`.
- script credentials: `Authorization: Bearer <password>` on every `/api/` path.
- throttling: each wrong password is answered after at least 1 second; the 11th within 15 minutes from one address gets 429.
- login page: one password field and Log in; a wrong password shows "Wrong password" after the 1 s delay.
- connection status: the dock shows Connecting, Connected with the screen size, or Reconnecting. Without `WEB_PASSWORD` the page reconnects by itself after a container restart; with it, the restart ends every session and the page falls back to the login page.
- logout: the dock's Log out, or the bar's `logout` item; it ends the session and shows the login page.
- open warning: without `WEB_PASSWORD`, vncd logs a warning that anyone on the port controls the desktop.
- sub-path: `RELATIVE_URL_ROOT=desk` serves under `/desk/` as well as the root.
- health: `GET /api/health` answers `success` or 503; 127.0.0.1:6079 inside the container serves it without a password for the image health check, and answers 404 to everything else.
- secrets: `PASSWORD`, `WEB_PASSWORD` and `VNC_PASSWORD` are removed from every desktop process's environment.

## How to reach it

Open `http://localhost:<port>/`. Log in on the page, or send the header from a script.

## Driving it

```sh
docker run -d --name dd-login -p 6091:80 -e WEB_PASSWORD="$(cat /tmp/dd/web)" -e RELATIVE_URL_ROOT=desk ghcr.io/fcwu/deskduet:check
curl -s -o /dev/null -w '%{http_code}\n' localhost:6091/api/state                                   # 401
curl -s -H "Authorization: Bearer $(cat /tmp/dd/web)" localhost:6091/desk/api/state | jq .mode       # sub-path
docker exec dd-login curl -s localhost:6079/api/health                                               # success
docker exec dd-login curl -s -o /dev/null -w '%{http_code}\n' 'localhost:6079/api/state?id=-1'         # 404
docker exec dd-login sh -c 'tr "\0" "\n" < /proc/$(pgrep -n -u doro . )/environ | grep -c PASSWORD'  # 0
```

- Log in in a browser, reload: still in. Restart the container: the login page again.
- Two containers on ports 6091 and 6092: log out of one, the other stays logged in.
- Ten wrong passwords in a row, then the right one: each wrong answer takes a second and the eleventh gets 429. Do this last, or from another container, since it locks out your own address for 15 minutes.

## Gotchas

- Cookies on `localhost` are shared across ports by the browser. The per-port name keeps them apart; a check that uses `COOKIE_NAME` on two ports with the same value will log one out with the other, which is the documented behavior.
- Basic credentials with any user name also work, and neither Basic nor Bearer sets a cookie. A check of sessions has to go through `/api/login` or the page.
- The secrets check needs a process of the desktop user, not vncd itself, which starts before the variables are cleared.
- Behind Caddy or nginx, WebSocket upgrades must pass for `/websockify` and `/api/clipboard`; a proxy that drops them shows the page with a black canvas.
