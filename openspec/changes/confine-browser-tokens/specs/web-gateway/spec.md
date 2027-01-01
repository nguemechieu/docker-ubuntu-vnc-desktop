## MODIFIED Requirements

### Requirement: Health API
`GET /api/health` SHALL return status 200 with body `success` when every supervised program is running, and status 503 otherwise. It SHALL need no credentials when a web password is set, so the image health check, which asks `HTTP_PORT` on 127.0.0.1, works. vncd SHALL NOT listen on a port of its own for it, and no listener SHALL serve any other API path without the web password when one is set.

#### Scenario: Docker health
- **WHEN** the desktop has been up for 30 seconds
- **THEN** `docker inspect` reports the container health as `healthy`

#### Scenario: Health with a web password
- **WHEN** a container runs with `WEB_PASSWORD` and a client without credentials requests `/api/health` and `/api/state`
- **THEN** the first answers `success` and the second 401, and nothing listens on port 6079

#### Scenario: Another web port
- **WHEN** a container runs with `HTTP_PORT=8080` and `WEB_PASSWORD`
- **THEN** `docker inspect` reports the container as `healthy`

### Requirement: Web password
`WEB_PASSWORD` SHALL be the password of the web side. An empty value SHALL count as unset. `HTTP_PASSWORD`, its former name, SHALL NOT be read as a password: when `HTTP_PASSWORD` is set to a non-empty value and `WEB_PASSWORD` is not, `vncd` SHALL exit at start with an error that names `WEB_PASSWORD`, before starting any program, so a container that relied on the old name does not come up without a password. When both are set, `WEB_PASSWORD` SHALL be used and `HTTP_PASSWORD` SHALL be ignored without a warning. When a web password is set, every request on the public HTTP ports SHALL be served only with a valid session or valid password credentials, except `POST /api/login`, `GET /api/health` and the login page; this covers the web client and its static files, the VNC WebSocket, and every other `/api/` path including the agent endpoints and `/api/mcp`. The password SHALL be compared over its full length in constant time. A request without access SHALL get the login page with status 401 when it is a `GET` for a page path outside `/api/` and other than the WebSocket endpoints, and status 401 with no body otherwise. No response SHALL carry `WWW-Authenticate: Basic`.

#### Scenario: Login page instead of the browser popup
- **WHEN** the container runs with `WEB_PASSWORD=secret` and a browser opens `/`
- **THEN** the DeskDuet login page is shown and the browser shows no credentials popup

#### Scenario: Paths without a session
- **WHEN** the container runs with `WEB_PASSWORD=secret` and a client without a session or credentials opens `/websockify`, `/api/state`, `/api/upload` or `/api/mcp`
- **THEN** each request gets status 401

#### Scenario: Alias
- **WHEN** the container starts with only `HTTP_PASSWORD=secret`
- **THEN** `vncd` exits with an error that names `WEB_PASSWORD`, and nothing listens on the web port

#### Scenario: Both set
- **WHEN** the container runs with `WEB_PASSWORD=a` and `HTTP_PASSWORD=b`
- **THEN** the password `a` logs in and `b` is refused

#### Scenario: No web password
- **WHEN** neither `WEB_PASSWORD` nor `HTTP_PASSWORD` is set
- **THEN** the page and the API are served without a login, as before

## ADDED Requirements

### Requirement: URLs an agent token may open
With an agent token, a `goto` step of `browser_run` and the `url` of `browser_task_start` SHALL be an `http://` or `https://` URL or `about:blank`. Any other URL, such as `file:`, `javascript:`, `view-source:` or `chrome:`, SHALL be refused with an error before a tab opens or any step of the run acts. Callers with the web password, or any caller when none is set, SHALL NOT be limited.

#### Scenario: File of the desktop user
- **WHEN** an agent with a token of only `browser:observe` and `browser:act` starts a task or runs a `goto` with `file:///home/doro/private.txt`
- **THEN** the call is refused and no page opens

#### Scenario: Script URL
- **WHEN** that agent runs the steps `click` and then `goto` a `javascript:` URL
- **THEN** the run is refused before the click

#### Scenario: Web password
- **WHEN** a client with the web password runs a `goto` with a `file://` URL
- **THEN** the page opens
