# axle-proxy

Serves several dev servers on one local address, sending each request to a dev server by its path, for the `[proxy]` section of `axle.toml`. It passes requests through as they are, WebSocket upgrades included, so hot reloading keeps working, and answers with a page that says why when no route matches or a dev server isn't listening yet.
