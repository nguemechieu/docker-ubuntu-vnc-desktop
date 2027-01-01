## MODIFIED Requirements

### Requirement: Browser DevTools port
When the agent API is on, which it is unless `AGENT_API` is `false`, Chromium started on the desktop by any means (desktop menu, dock, terminal, or `vncd` for the Browser API) SHALL listen for the Chrome DevTools Protocol on 127.0.0.1:9222 and on no other address. When `AGENT_API` is `false`, Chromium SHALL start without a DevTools port. The runtime SHALL tell the Chromium wrapper through `DESKDUET_BROWSER_API=1` in the environment of the desktop session and of the extra supervised programs, and SHALL NOT set it when `AGENT_API` is `false`. A Chromium policy of the image SHALL block pages on port 9222 and on the named profiles' DevTools ports 9230 to 9237, on every host and whether they are typed, linked, redirected to or framed, since Chromium accepts DevTools clients from pages of its own port.

#### Scenario: Browser from the desktop menu
- **WHEN** the container runs without `AGENT_API` and the user starts Chromium from the desktop menu
- **THEN** `curl -s 127.0.0.1:9222/json/version` in a desktop terminal returns Chromium's version JSON, and nothing listens on port 9222 on the container's other addresses

#### Scenario: Agent API off
- **WHEN** the container runs with `AGENT_API=false` and the user starts Chromium
- **THEN** nothing listens on port 9222

#### Scenario: Page on the DevTools port
- **WHEN** a page in the desktop's Chromium redirects or links to `http://127.0.0.1:9222/json/version`, or an agent with a browser token opens it
- **THEN** Chromium shows that the page is blocked, and `curl` in a desktop terminal and the Browser API still reach the port
