## 1. Limits

- [x] 1.1 Health check on the web port without a password, no listener on 6079, with a test that only its path is open
- [x] 1.2 Remove the second web port 6081
- [x] 1.3 URL check for agent tokens in `browser_run` and `browser_task_start`, with tests
- [x] 1.4 Chromium policy for the DevTools ports

## 2. Docs

- [x] 2.1 `README.md`, `ARCHITECTURE.md` and the feature map

## 3. Check

- [x] 3.1 On built images of each flavor: a browser-only token finds nothing on 6079, opens no `file:` or `javascript:` URL and reaches no DevTools port, also by link, redirect and frame
- [x] 3.2 Container healthy, also with `HTTP_PORT` and `WEB_PASSWORD`; the web client, browser tasks, a named profile and the Browser API work
