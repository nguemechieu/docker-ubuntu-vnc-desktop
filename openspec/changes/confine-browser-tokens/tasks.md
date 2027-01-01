## 1. Limits

- [x] 1.1 Health-only service for the listener on 127.0.0.1:6079, with a test that every other path answers 404
- [x] 1.2 URL check for agent tokens in `browser_run` and `browser_task_start`, with tests
- [x] 1.3 Chromium policy for the DevTools ports

## 2. Docs

- [x] 2.1 `README.md`, `ARCHITECTURE.md` and the feature map

## 3. Check

- [x] 3.1 On built images of each flavor: a browser-only token runs no command through 6079, opens no `file:` or `javascript:` URL and reaches no DevTools port, also by link, redirect and frame
- [x] 3.2 Container healthy; the web client, browser tasks, a named profile and the Browser API work
