## MODIFIED Requirements

### Requirement: Health API
`GET /api/health` SHALL return status 200 with body `success` when every supervised program is running, and status 503 otherwise. The same endpoint SHALL be served without authentication on 127.0.0.1:6079 so the image health check works when a web password is set. That listener SHALL serve nothing else: every other path SHALL be answered with 404, since programs and web pages on the desktop can reach it.

#### Scenario: Docker health
- **WHEN** the desktop has been up for 30 seconds
- **THEN** `docker inspect` reports the container health as `healthy`

#### Scenario: Health listener serves only the health check
- **WHEN** a container runs with a web password and a program in it requests `/api/state`, `/api/mcp` or `/websockify` on 127.0.0.1:6079
- **THEN** the answer is 404, and `/api/health` still answers `success`

#### Scenario: Browser token cannot act through the health listener
- **WHEN** an agent with a token of only `browser:observe` and `browser:act` opens `http://127.0.0.1:6079/api/health` in a browser task and a script on that page posts an `exec` call to `/api/mcp`
- **THEN** the answer is 404 and no command runs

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
