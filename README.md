<img alt="" src="assets/icon.svg" width="96">

# mariastew

Paste a magnet on a phone, and later open Infuse and watch the thing.

A small Rust service in front of aria2. aria2 does the downloading and holds
all the state — there is no database on this side, so a restart re-reads
reality instead of reconciling with it, and a signed-in session lives only in
memory, so a deploy signs everyone out. The frontend is server-rendered HTML
patched over SSE ([Datastar](https://data-star.dev), the copy the
[`askama_datastar`](https://github.com/radiosilence/askama-datastar) crate
vendors), not a client-side app.

Files land straight in the media library under a name you pick, so nothing has
to be moved afterwards. Why it behaves as it does — the polling rates, what a
row's status actually means, why cancel has two meanings — is in
[docs/design.md](docs/design.md).

## Deploying

Kubernetes, via the Pulumi component this repo publishes:

```ts
import { createMariastew } from "@radiosilence/mariastew-pulumi";

createMariastew(provider, namespace, {
  roots: [{ name: "tv", hostPath: "/mnt/media/tv" }],
}, {
  hostname: "dl.example.com",
  nodeLabel: "example.com/file-node",
  oidcClientSecret: secret,
  oidc: { issuer: "https://auth.example.com", clientId: "mariastew" },
});
```

See [deploy/pulumi/README.md](deploy/pulumi/README.md). Anything else — plain
docker, compose — needs the image and the environment below;
`docker-compose.yml` is a working example.

Single replica, `Recreate` strategy: the pod holds `hostPath` mounts on one
node, and a rolling surge would put the incoming pod on the same directories as
the one it is replacing.

## What it needs

Read once at boot (`src/config.rs`); a missing or malformed value fails startup
rather than the request that first needs it.

| Variable | Required | Default | What |
|---|---|---|---|
| `ROOTS` | Yes | — | `name:/path,name:/path` — each is both a mount and a root the picker may browse into or write under. The name is what the picker calls the place: a destination reads `tv/some-show`, never the mount above it |
| `PUBLIC_URL` | Yes | — | Where this is reached from outside; must match the OIDC redirect URI, since the pod cannot infer it from a request it has not had yet |
| `OIDC_ISSUER` | Yes | — | The issuer URL |
| `OIDC_CLIENT_ID` | Yes | — | |
| `OIDC_CLIENT_SECRET` | Yes | — | |
| `BIND_ADDR` | No | `0.0.0.0:8080` | |
| `ARIA2_RPC_URL` | No | `http://127.0.0.1:6800/jsonrpc` | |
| `POLL_MS` | No | `100` | How often aria2 is sampled while a page is open |
| `IDLE_POLL_MS` | No | `5000` | The same, with nobody watching |
| `STATE_DIR` | No | — | A directory the service keeps what must survive a restart in: the record of which files were in the library before each download, without which the garbage sweep deletes nothing for a download added before the restart. The chart sets it to a directory of aria2's state volume |
| `TELEGRAM_BOT_TOKEN` | No | — | Must be set with `TELEGRAM_CHAT_ID` or startup fails — a token with no chat id would otherwise fail on the first send, hours after the deploy that introduced it |
| `TELEGRAM_CHAT_ID` | No | — | Both absent means no notifications, treated as normal |

It also needs **aria2** reachable at `ARIA2_RPC_URL`. The published image
contains both, run as two containers sharing a network namespace, so the RPC
never leaves loopback and needs no credential of its own.

Telegram fires only on a download finishing or failing. Starting one is not
announced — that reports something the caller just did themselves.

## Auth

An OIDC client of the estate's own Hydra instance (`src/auth/`), which is
already public with a GitHub allowlist in front of it — who may sign in is
decided there, so there is no second allowlist here. PKCE is used even though
this client also holds a secret; it costs one hash and removes the class of
attack where a leaked authorization code alone is enough.

`auth::extract::require_session` wraps the entire protected router as one
layer (`web::router` in `src/web.rs`) rather than being applied per route. aria2's RPC has no auth of its own, so
any route that reached it without going through this layer would be full
control of the download queue and write access to the media tree — wrapping
the whole router means a route added later is protected by construction
rather than by remembering to decorate it.

## Routes

Everything below `/` requires a session; `/healthz`, the `/assets/*`
files, and `/auth/*` are the only routes outside that layer. All of them are
declared in one place, `web::router`; [ARCHITECTURE.md](ARCHITECTURE.md)
describes how the page and its actions are put together.

| Route | Method | What |
|---|---|---|
| `/` | GET | The page: the add sheet and the download list, and an open page's live updates. See [docs/design.md](docs/design.md) |
| `/add` | GET | The add sheet's regions as a fresh sheet has them, asked for when it opens |
| `/add` | POST | `magnet` (repeated) + `dir` form fields: validates the batch and starts each magnet resolving; the poll, the filter and applying the selection run detached (`add::start`), and their outcome shows up on the page |
| `/downloads/{gid}/pause` | POST | |
| `/downloads/{gid}/resume` | POST | |
| `/downloads/{gid}/remove` | POST | Marks the row `clearing`, waits for aria2 to let go, and deletes what an unfinished download wrote (`library::remove`). See [docs/design.md](docs/design.md) |
| `/browse` | GET | `path` query param: the destination picker at a folder inside a configured root, or at the roots |
| `/mkdir` | POST | `parent` + `name` form fields: makes a folder and answers with the picker inside it |
| `/healthz` | GET | Kubelet probe, no auth |
| `/auth/login`, `/auth/callback`, `/auth/logout` | GET | The OIDC round trip |

Every path a caller supplies — the destination on add, the path to browse or
create — is resolved through `Config::resolve`/`resolve_existing`
(`src/config.rs`), which refuses anything not lexically inside a configured
root and, for anything that must already exist, re-checks the canonicalised
result against the canonicalised roots so a symlink cannot point the request
outside them.

## Local development

```bash
mise run dev        # mariastew + aria2 against a debug build (needs aria2c)
mise run dev:mock   # against the mock aria2 — every download state at once
mise run seed       # populate the local tv/movies roots with realistic names
```

Both serve http://127.0.0.1:8080, already signed in, through
[`sdo dev`](https://github.com/radiosilence/sando), which compiles the
stylesheet and the program again when a file changes and shows the result in
the open pages. `docker compose up --build` runs the two containers as they are
deployed instead.

The stylesheet and icons are generated and committed, so
`cargo build` needs no node toolchain. Rebuilding them after changing a
template is [docs/frontend.md](docs/frontend.md).

## CI and releasing

One workflow, `.github/workflows/ci-cd.yml`, checks a change and then ships it
in the same run, so what ships is what was checked. Its `Checks` job is the
only status a ruleset on `main` should require; it passes when every other CI
job either passed or was skipped.

Jobs skip when a change does not touch their domain. `changes` diffs a pull
request against its base and a push against the last commit on main whose run
passed, and sets one output per domain: `rust` (the crate, its templates and
committed assets, `mise.toml`), `web` (the TypeScript, the stylesheet source
and the committed assets built from them, which `kit-check` holds to the kōan web kit), `package` (`deploy/pulumi/`) and
`docker` (the release binaries and the image). Markdown never counts; anything under
`.github/` counts for every domain; a manual run or a release runs everything.
To add a domain, add an output and a `touches` allowlist to `changes`, gate the
new job on it with `if:`, and add the job to the `needs` of `Checks`.

Every pull request adds a changelog fragment under `changelog.d/unreleased/`
(see [changelog.d/README.md](changelog.d/README.md)); `CHANGELOG.md` is
generated from them and never edited by hand, so open pull requests do not
conflict on it.

To release, run `mise run release patch|minor|major` (or an exact version), or the
Release workflow from the Actions tab. Either opens a `release-vX.Y.Z` pull
request that bumps `Cargo.toml`, `deploy/pulumi/package.json` and
`APP_VERSION` together and turns the fragments into the release; the `Version`
job refuses a change where the three disagree. Merging it releases. Once `Checks` passes on main, CD tags the image the run already built with the
version and `latest`, publishes the chart, and creates the GitHub release, in
that order, so a release means every artefact exists. Every other push that
rebuilds the image moves its `main` tag. A failed release is retried by running
the workflow manually on main, which releases whatever version is not yet out.

The crate compiles on the runner rather than inside the `Dockerfile`, and the
runtime base is `alpine` rather than `scratch`; both have reasons worth reading
before changing them, in [docs/design.md](docs/design.md).
