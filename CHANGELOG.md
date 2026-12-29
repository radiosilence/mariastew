# Changelog

## 0.12.9

### Changed

- **Clearing a finished download asks first.** It left the list on one press, and could not be brought back. The files stay, as before.

### Internal

- **The askamastar and kit crates upgrade themselves.** Each day a workflow runs `sdo upgrade`, compiles the stylesheet again, and merges the pull request once `Checks` has passed.
- **Cargo dependencies updated.** `tokio`.
- **Cargo dependencies updated.** `askamastar`.

## 0.12.8

### Internal

- **askamastar 0.11.0, koan-kit-web 0.33.0.** From 0.10.0, 0.32.1.

## 0.12.7

### Internal

- **askamastar 0.10.0, koan-kit-web 0.32.1.** From 0.9.0, 0.31.0.

## 0.12.6

### Changed

- **A list that changes order moves on the page.** Its rows are no longer sent again, so each keeps its focus, what is typed in it and what is open.

### Internal

- **A lint of Rust 1.101 is followed**, which failed the checks of a release.
- **mise asks GitHub for the releases of our own tools.** Its index of versions can be hours behind, which had CI run an `sdo` from before the one it needs.

## 0.12.5

### Internal

- **The README begins with the logo.** It is the application's own icon, so the repository can be told by it on GitHub.
- **`mise run dev` shows each change in the open page, without Docker.** It and `dev:mock` run mariastew under `sdo dev` with aria2, or its mock, beside it. A debug build signs itself in again after a restart.
- **Templates are formatted with askama-analyzer 0.9.0, and CI requires it.** The check was advisory until they were.
- **The web UI's code is laid out by address.** What answers at an address is in the file of `src/web/routes/` named for it, by the names of askamastar's file convention, and `sdo` writes the router from the files. askamastar is 0.7.0.

## 0.12.4

### Internal

- **askamastar 0.5.0 and koan-kit-web 0.31.0.** Nothing looks different. The kit's stylesheet had Safari work out the style of the whole page again at every change, which only a page of thousands of elements shows, and mariastew has none.

## 0.12.3

### Fixed

- **Only a real wait is shown.** Every pressed link had the ensō over it at once, also where its page came straight away, which drew a quick page twice and made it look slower. The one in the top bar has it now where the page takes longer than a quarter of a second. Takes askamastar 0.3.5 and koan-kit-web 0.30.0.

## 0.12.2

### Fixed

- **A press that nothing answers says so, and is sent once.** Where the connection failed as a download was added, or as one was paused, resumed or cancelled, the page said nothing: the add stopped turning with the sheet as it was, and a button was sent again and again. The first failure is said at once now, in the sheet if that is where it was pressed. Takes askamastar 0.3.3 and koan-kit-web 0.29.1.

## 0.12.1

### Fixed

- **A pressed link shows that its page is on its way.** It fades under the finger, and the ensō turns over it until the page has come. On a slow connection nothing showed that a press had been taken. Takes askamastar 0.3.2 and koan-kit-web 0.29.0.

### Internal

- **askamastar 0.3.1.** It keeps what somebody is typing in a form as another person's change of the same thing arrives. Nothing on this page is edited by two people at once, so nothing looks different.

## 0.12.0

### Changed

- **A download that moves is all an open page works on.** Each download is loaded, drawn and sent by itself, where the page used to draw every one at each reading from aria2. What is sent for a change is about a sixteenth of what it was.
- **Why an action failed is said where it was asked.** When aria2 will not cancel a download, the question stays open and says so, and the add sheet says beneath its title why it refused a link or a folder.

### Fixed

- **What is typed in the add sheet stays with it.** Text typed in one form could be posted for another after the page was drawn again.

## 0.11.0

### Changed

- **The page is served by askamastar.** An open page is still sent only what changed, now without a stream, fingerprints and signals of its own. Addresses are typed, so a button cannot name a route that does not exist. A sheet left open keeps what was typed in it when the page reconnects.

### Fixed

- **Buttons in a sheet are one size.** The cancel button is level with the one beside it (koan-kit-web 0.24.2).

### Internal

- **Dependencies are updated.** Every crate moves to its newest compatible release that is at least three days old. `cargo audit` now runs on every push to `main`, and a release waits for it.
- **askamastar comes from crates.io.** 0.1.1 has fixes made since the commit it was pinned to, such as reading only pages of the site in place.

## 0.10.11

### Changed

- **The look of koan-kit-web 0.22.0.** Fields have a ground in place of an outline, the top bar blurs what scrolls beneath it, and a transfer says its time left roughly, as `12 min`. A download's files are the kit's labelled pairs, where a skipped file's name is muted rather than faded, so it stays legible.
- **Icons answer a press.** A control's icon moves as its verb means once it is let go, and stands still with reduced motion. A sheet's and a question's buttons are now in its head, in reach above long content (koan-kit-web 0.24).

### Internal

- **Pull requests run the checks and build nothing.** The release binaries and the container image are built on `main` alone, where they were already built again after every merge, so a pull request no longer holds the arm64 runners.

## 0.10.10

### Internal

- Use card component from kit

## 0.10.9

### Changed

- **A top bar holds the name, the version and the add button,** and stays in view as the list scrolls. The version was in the footer.

### Internal

- **Shared release tasks.** `changelog`, `release` and a new `unreleased` (what is waiting to be released; exit 1 when nothing is) come from radiosilence/repo-tools at a pinned commit, in place of copies that had drifted.
- **Shared tasks from repo-tools' main.** `changelog`, `unreleased`, `release`, `fmt`, `audit` and `setup:hooks` come from radiosilence/repo-tools as a whole directory, so new shared tasks arrive without a change here; a task of the same name here still wins.

## 0.10.8

### Internal

- **Cargo dependencies updated.** `cargo update` moves 9 crate(s) to their newest releases: `block-buffer`, `getrandom`, `hyper`, `memchr`, `r-efi`, `serde_json`, `signal-hook-registry`, `simd_cesu8`, `sync_wrapper`.

## 0.10.7

### Security

- **TLS prefers post-quantum key exchange.** rustls moves to 0.23.48, which always offers the hybrid X25519MLKEM768 group first, so a TLS session with a server that supports it cannot be decrypted later by a quantum computer.

### Internal

- **Cargo dependencies updated.** `cargo update` moves 43 crate(s) to their newest releases: `anyhow`, `async-compression`, `brotli`, `brotli-decompressor`, `bumpalo`, `bytes`, `cc`, `compression-codecs`, `const-oid`, `crc32fast`, `datastar`, `errno`, `find-msvc-tools`, `flate2`, `form_urlencoded`, `hashbrown`, `http`, `hyper`, `ipnet`, `itoa`, `mime`, `mio`, `pin-project-lite`, `rand`, `rand_pcg`, `regex-automata`, `regex-syntax`, `rustc-hash`, `rustls`, `rustls-pki-types`, `rustls-webpki`, `sha2`, `smallvec`, `syn`, `url`, `walkdir`, `webpki-root-certs`, `winnow`, `zeroize`, `zlib-rs`, `zstd`, `zstd-safe`, `zstd-sys`.

## 0.10.6

### Changed

- **mimalloc is the global allocator.** It is faster than musl's allocator under concurrent load and returns freed memory to the system.

## 0.10.5

### Fixed

- **The top bar lines up with the navigation beneath it.** koan-kit-web 0.11.4 pads it 16px at every width.

### Internal

- **séanced's name.** The documentation names séanced, slsk-mcp's new name, and links its repository at radiosilence/seanced.

## 0.10.4

### Changed

- **Controls in a row share one height.** koan-kit-web 0.11.2 gives fields, selects and buttons one height at each size, so a download's actions and the destination picker's field and buttons line up rather than each taking its height from its own type and padding.

## 0.10.3

### Fixed

- **A magnet without a size no longer reads "0 B".** koan-kit-web 0.11.1 draws a transfer with an unknown total as a waiting bar and its rate, with no bytes, so a resolving magnet shows that it is fetching without its metadata passing for progress. The transfers' script is now installed once per page rather than carried by every row, so each streamed row is smaller.

## 0.10.2

### Changed

- **A download moves smoothly between readings.** The bar, the bytes done, the rate and the time left are now koan-kit-web 0.11's `Transfer`, which advances them from aria2's rate between the poller's readings and stops at the total, at a rate of nought, and when the next reading does not arrive. A reading's instant changes only when aria2's bytes or rate do, so a stalled download stops rather than running on, and an unchanged row is not streamed again. Sizes are written in the kit's words throughout, in steps of 1024 to one decimal place (`12.3 MB`); activity log entries written before this change keep their `GiB` wording. The expanded row no longer repeats the bytes and time left the transfer shows.

## 0.10.1

### Changed

- **koan-kit-web 0.10.0.** The add sheet, opened while the server cannot be reached, now gives up after a second attempt and closes with the unreachable flash, where it stayed busy for the three minutes Datastar's retries take. Textareas resize vertically only.

## 0.10.0

### Changed

- **koan-kit-web 0.9.1.** The page loads no script of its own any more: the magnet rows are the kit's `RepeatField`, a log line's time is its `Time`, and its sheets keep above an on-screen keyboard by themselves, so `web/`, the bundle and its build are gone. A paste of several lines now fills a row for each, magnet or not, where the old script kept only `magnet:` links; `/add` names any row that is not one. The add sheet reads its body from the server each time it opens and is closed by the server once a batch goes in whole. The kit's `Navigation` owns the history, so Back and Forward load the page in place. A request answered with an error status, which Datastar would otherwise drop silently, is said over the page, a lost connection is said once Datastar stops retrying, and an ended session goes to sign-in. The destination listing is covered while the next folder is read, and a download's piece count and size and its info hash are labelled rows of its readings.

## 0.9.0

### Changed

- **The web layer is a routed application in the shape of slsk-mcp.** One route table (`web::router`), one module and template directory per part of the page, the stream in its own module, and the add workflow (`add`) and library deletion (`library`) outside the web layer, so the poller, the reconciler and the notifier import nothing from it. Every control, notice and empty state is a koan-kit-web component, compiled from the crate's own stylesheet, so the GitHub Packages token is no longer needed to build. Datastar expressions are constants, per-row values travel in escaped `data-*` attributes, and no markup is built from strings or marked trusted. A stream sends only the rows that changed since the page or the previous stream drew them, and the add sheet's refusals and leftover magnets are drawn by the server. Cancelling an unfinished download now asks first, since it deletes what was written. Telegram messages are askama templates.

### Fixed

- **The garbage sweep no longer deletes files that were in the library before a download.** The record of which files were already there was held in memory, so after a restart the sweep treated a missing record as "nothing was there" and could delete a garbage-named file, such as artwork, that predated the download. The record is now kept in `STATE_DIR`, which the chart places on aria2's state volume, and a download with no record is not swept at all. The sweep moved from the notifier into `library`, beside cancel, and both decide which files a download wrote with one rule.
- **The record of files already in the library fails closed further.** A listed path that cannot be looked at for any reason other than its absence is recorded as already there, so a permission error or an unreachable mount can no longer make a file look like the download's to delete. The record is flushed to the disk before it replaces the last one, so a power cut cannot leave an empty record in its place, and a record that cannot be read sweeps nothing.

### Internal

- **askama-analyzer formats the templates.** `mise run fmt` runs its formatter, and CI runs `askama-analyzer fmt --check` as an advisory step until a later change formats the templates and makes it blocking. mise installs the latest release with its release-age wait off for this tool alone, since it is maintained alongside these projects and CI should run the release the editor runs.

## 0.8.0

### Changed

- **The web kit is `@radiosilence/koan-kit-web`.** The same kit as `@radiosilence/theme`, renamed and now published from the koan repository; `primary` buttons are filled with the accent.
- **askama_datastar 0.3.** The live stream reopens through the crate's `reopen` rather than a watchdog of the page's own, hears the crate's 15-second heartbeat in place of a five-second one, and ends after ten minutes so a stream whose socket died unnoticed stops holding the poller at its busy rate. Every asset is served under a fingerprinted address and cached for good, replacing the hashed bundle name and the revalidated ETags, and the security headers come from the crate's `SecurityHeaders`, which sends `Referrer-Policy: same-origin` in place of `no-referrer`. A test now checks every answer escapes download, file, log and folder names exactly once.

## 0.7.0

### Changed

- **Filled primary from the kit.** The primary action's fill comes from the kit.

## 0.6.1

### Fixed

- Fill the primary buttons

## 0.6.0

### Changed

- **Lighter panels.** Panels are the kit's lighter ground rather than hairline boxes.

## 0.5.0

### Changed

- **The kōan web kit.** The web UI is drawn by the shared kit in `@radiosilence/theme` 0.2.4 rather than by rules of its own, so its controls, statuses and notices match the other radiosilence pages. A finished download is marked with a status, errors and warnings are notices, and the app's words are lowercase.

## 0.4.0

### Changed

- **The shared kōan look.** The web UI moves from its own daisyUI palette to `@radiosilence/theme`: Geist Mono, square corners, hairlines, lowercase labels and a light palette that follows the system setting. The stew's amber stays as the accent, and download bars keep distinct tones for moving, stalled, failing and waiting.

## 0.3.5

### Changed

- **askama_datastar 0.1.2.** Fragment answers sent as `Html` vary on `Datastar-Request`, so a browser's cache keeps them apart from the page at the same address.

## 0.3.4

### Changed

- **Datastar 1.0.5, served on its own.** Datastar is the copy the shared askama_datastar crate vendors, loaded beside the page's script rather than bundled into it, so it is cached for good at its own address and moves to new releases with the crate. It moves from 1.0.4 to 1.0.5, and a carriage return in a download's name no longer cuts its row's patch short.

## 0.3.3

### Security

- **The UPnP port mapper runs as nobody.** miniupnpc is installed by a root init container into a shared volume, so the process that parses UPnP responses from the LAN holds no root and no capabilities.
- **The UPnP port mapper runs on a supported alpine with a narrower footprint.** It moves from alpine 3.21, which reached end of life on 2026-11-01, to a digest-pinned alpine 3.24 shared by both containers. The install skips package scripts, the init container states its root user explicitly, and the mapper runs on a read-only root filesystem with miniupnpc's libraries loaded for `upnpc` alone.
- **The UPnP port mapper logs no text a LAN device chose, and retries sooner.** `upnpc`'s output mixes the WAN address with text any LAN device controls, newlines included, so the log no longer carries it: a failure is reported as the UPnP error number, a fixed message (no gateway, UPnP off) or `upnpc`'s exit status, and a success names the internal address only when it is a plain IPv4 address and port. `upnpc` now picks the LAN address facing the router itself. A failure retries in five minutes, backing off to half a lease when the router gives the same answer again. The mapper's package-install init container runs with a read-only root filesystem.

## 0.3.2

### Changed

- **Compressed responses.** Pages, assets and one-shot responses are compressed with brotli, zstd or gzip, whichever the browser prefers; they were sent uncompressed. The live download stream stays uncompressed, since an encoder would hold its events back.

## 0.3.1

### Security

- **Telegram bot token no longer logged.** A failed notification logged the request URL, which carries the token.
- **Login flows are bounded.** Each request to the public login route stored state that was only removed when that login completed; the store is now capped and swept.

### Changed

- **Cheaper polling.** aria2 is sampled in one round trip without the fields nothing reads, and paused downloads are no longer re-checked every tick.
- **Datastar 1.0.4, bundled.** The page loads one script instead of two, and picks up Datastar's fixes for request-cancellation races.
- **Requests no longer carry the page's local state.** Datastar signals are prefixed so they stay in the browser, which keeps the stream's reconnect URL from growing with every row shown.

### Fixed

- **Deploys shut down promptly.** SIGTERM is handled, and open pages reconnect to the new pod within a second instead of holding the old one until it is killed.
- **Notifications cannot hang.** Outbound HTTP has a timeout, so one Telegram request that never answers no longer stops every later notification.
- **Recently finished downloads no longer vanish.** The stopped list was read from its oldest end, so once enough results had built up, new ones were not shown, announced or swept.
- **Cancelling never deletes what was in the library first.** Files already at a torrent's paths before it started are recorded and kept; only what the torrent wrote goes, with its control file and the folders it leaves empty.
- **The garbage sweep stays inside the torrent.** A release added into an existing folder no longer has that folder's own artwork and metadata deleted when it finishes.
- **Open pages say when aria2 stops answering.** The list used to freeze where it was until a reload; it is now replaced by the warning and restored when aria2 is back.
- **The piece count reads once.** It said "pieces" twice.
- **Deploys cannot pair new markup with an old stylesheet.** Assets carry cache headers: the hashed script is cached for good, everything else is revalidated.
- **A failed add no longer downloads the whole torrent.** Recovery narrows a download before releasing it, and a torrent with nothing worth keeping is removed.
- **aria2's stopped list no longer grows with every add.** The resolved magnet's own result is discarded once the real download exists.

### Internal

- **CI checks the frontend.** A web job lints, formats and typechecks the TypeScript and fails when the committed stylesheet or script no longer match their sources; frontend dev dependencies are on their latest releases.
- **Fewer dependencies.** Unused crates are dropped and tokio compiles only the features the service uses.
- **Builds use the latest stable Rust.** mise installs `rust` at `latest`; release builds use `stable` and `Dockerfile.dev` uses `rust:alpine`, rather than 1.97.

## 0.3.0

### Security

- Updated dependencies to fix RustSec advisories in quinn-proto (RUSTSEC-2026-0338 to 0342), rustls (RUSTSEC-2026-0285/0346/0348/0349), rustls-webpki (RUSTSEC-2026-0382) and webpki-root-certs (RUSTSEC-2026-0383).
- Update tokio and other packages for security

### Changed

- **One CI/CD pipeline, gated by a single `Checks` status.** Jobs run only for the domains a change touches, so a docs or chart change no longer compiles two release binaries. The image is built once per commit and promoted by retagging: `main` follows main, and a release adds the version tags and `latest`, which no longer moves on every push. The release jobs now run only after every check has passed, and a failed release is retried by running the workflow manually.

### Internal

- **Releases are cut with `just release`.** It opens a `release-vX.Y.Z` pull request that bumps every version CI compares and turns the changelog fragments in `changelog.d/` into the release; CHANGELOG.md is now generated from those fragments.

## 0.2.1

### Added

- **Security headers, which this served none of.** No CSP, no `nosniff`, no
  `frame-ancestors`, no referrer policy — every response went out bare. The
  policy is the one mcp-gateway already uses, so the two agree rather than each
  having their own idea of what is allowed.

  `unsafe-eval` is in it and is not optional: Datastar compiles each `data-*`
  expression with `Function()`, so without it no attribute on any page does
  anything. It buys an attacker nothing on its own — `script-src 'self'` still
  refuses script from anywhere else — but it does mean escaping is the only
  thing between a string that reaches the DOM and code that runs, which is what
  `escaping_is_only_opted_out_of_where_expected` now watches: Askama escapes by
  default, and the single opt-out is a sub-template's rendered markup rather
  than a value.

  Nothing needed relaxing to fit: no inline handlers, no inline styles, no
  `data:` URIs, and every script and image already came from this origin.

## 0.2.0

### Added

- **Its own repository, and a Pulumi component published from it as
  `@radiosilence/mariastew-pulumi`.** mariastew lived in the deployment that
  ran it, which meant a change to the app and a change to how it is deployed
  were the same commit in the same tree — convenient right up until anyone else
  wanted to run it, and invisible as a coupling until then.

  The chart carries no hostname, no credentials and no media roots; those
  belong to the deployment that instantiates it and are passed in. It states no
  scheduling policy either — `limits` is a ceiling the caller chooses and
  `requests` is theirs to decide, because how much of a ceiling to reserve
  depends on what else shares the node.

  The package version is the crate version, and CI refuses a release where they
  disagree. The chart publishes only after the image it pins is in the registry,
  and the release is cut after both.

### Changed

- Release tags lose their `mariastew-` prefix: one repository releasing one
  thing needs no way to say which.

## 0.1.29

### Fixed

- A stream that dies while the page is open comes back on its own. #386 covered the case with a trigger — the page went away and returned — and an ordinary deploy has none: the pod is replaced rather than drained, every open stream ends, and Datastar reads a finished 200 body as the request being over, so a laptop tab left in front of you showed a frozen list until it was reloaded ([#390](https://github.com/radiosilence/jaritanet/issues/390))

### Added

- The stream sends a `datastar-heartbeat` frame every five seconds when it has nothing else to say, and the page reconnects when three of them fail to arrive (`ms.streamLost`). Silence had to be given a meaning first: the stream sends the rows whose hash moved, so a queue with nothing running is silent because there is nothing to report, and a client cannot tell that apart from a socket that stopped carrying bytes without erroring. Datastar's own view of whether the request is live is the one thing this cannot consult — in that case it is wrong, and there is nothing else to ask ([#390](https://github.com/radiosilence/jaritanet/issues/390))

- A 401 stops the watchdog rather than starting a loop. A session lives only in the pod's memory, so the deploy that ends the stream is usually the deploy that signs the page out, and `require_session` answers a Datastar request with a status where a navigation would get the login redirect. No reconnect gets past that, and the asking is itself one of the frames that resets the clock — so the page would have issued a doomed request every sixteen seconds for as long as the tab stayed open. It resumes if a later reconnect is actually served ([#390](https://github.com/radiosilence/jaritanet/issues/390))

### Changed

- The heartbeat replaces axum's keep-alive. Both stop a proxy timing out an idle connection; only one of them reaches the page, and two mechanisms firing at different rates is one more thing to hold in mind than there needs to be ([#390](https://github.com/radiosilence/jaritanet/issues/390))

## 0.1.28

### Fixed

- Returning to the page reconnects the download stream, so a phone coming back from the app switcher shows live data rather than whatever it last painted. Datastar reopens its own connection on `visibilitychange`, but only while it still considers the request live — a 200 body that simply ends is the request being over, and it removes that listener on the way out, so a stream iOS killed under a suspended page never came back and the page had to be reloaded ([#386](https://github.com/radiosilence/jaritanet/issues/386))
- `Dockerfile.dev` copies `build.rs`, so `docker compose` builds again. It has not since the browser script gained a build script to name its hashed filename (0.1.22), which left local development to a compile error about `APP_JS_FILENAME` ([#386](https://github.com/radiosilence/jaritanet/issues/386))

## 0.1.27

### Added

- An app icon, and the set around it: a favicon (SVG, plus a 16/32/48 `.ico` for anything that will not take one), an apple-touch icon, and a web manifest carrying 192 and 512 at each of `any` and `maskable`, so the tab is no longer the browser's blank page glyph and the home screen no longer a screenshot. Two of each size rather than one declared `any maskable`, because only what is definitely going to be masked can afford to be full-bleed — everywhere else that is a bare square, and everywhere else is where a person actually looks at it. It is a horseshoe magnet holding the stew between its poles — aria2 said out loud is "Maria Stew", and what it does is fetch things off strangers with magnet links. Rendered from one SVG by `mise run mariastew:app-icons` and committed, so no build learns about librsvg ([#373](https://github.com/radiosilence/jaritanet/issues/373))
- A `mariastew` daisyUI theme, which is the icon read out loud: amber is the stew, steel is the magnet, red is its poles, so `btn-primary`, a download bar and a failed download are the three colours in the drawing. daisyUI's own themes are switched off, so the stylesheet carries only the palette it renders ([#373](https://github.com/radiosilence/jaritanet/issues/373))
- The icon's silhouette as a very faint fixed watermark behind the page. The rows on top of it are opaque, so what it is really for is everything that is not a full list — the empty state, the sign-in page, the space under the last row ([#373](https://github.com/radiosilence/jaritanet/issues/373))

### Changed

- A download's state is plain text while it is still moving, rather than each one getting an outlined pill of its own. That spent the loudest shape in the row on "downloading", which the progress bar directly underneath was already saying better; the filled green badge a finished download gets now has the glance to itself, which is what it was introduced for ([#373](https://github.com/radiosilence/jaritanet/issues/373))
- Flat surfaces and smaller radii throughout — daisyUI 5's gradient overlay and surface texture are off, and nothing is a pill. The header carries a border instead of a drop shadow, which on a dark surface was drawing a separation the eye could not see ([#373](https://github.com/radiosilence/jaritanet/issues/373))

## 0.1.26

### Fixed

- A magnet no longer announces itself as downloaded before it starts downloading. The metadata pass reaches aria2's `Complete` when the *torrent file* arrives, and every reading taken off its byte counters was answering about the wrong download: the row turned green and said "downloaded" beside the torrent's name, filled its bar, showed "0s left", and the completion watch sent Telegram a finished message and swept a directory nothing had been written to. A metadata pass now measures nothing (`Download::display_totals`), so the bar is indeterminate, the size and ETA are absent, and the state stays *finding peers* until the real download exists ([#372](https://github.com/radiosilence/jaritanet/issues/372))
- No ETA before the size is known. A resolving magnet moves bytes at a real rate with no total to spend them against, which divided out to "0s left" on a torrent that had not started ([#372](https://github.com/radiosilence/jaritanet/issues/372))

## 0.1.25

### Removed

- The "Added" toast, which never went away. `data-on-signal-patch` is one of Datastar's value-returning attributes, so it wraps the last `;`-separated chunk of the expression in `return (…)` — `{ $addStatus = ''; $addMessage = '' }` compiles to `return ($addMessage = '' })`, a syntax error, so the handler that cleared the signal never existed. It is not replaced: the metadata row is on screen from the moment an add is accepted (0.1.24), so the banner promising one "shortly" was covering the row that already proved it ([#350](https://github.com/radiosilence/jaritanet/issues/350))

### Fixed

- Closing the add dialog clears `$addStatus` whatever it held. A success was deliberately left set for the toast to keep reading, which made the toast the only thing that ever cleared it — and the dialog closes itself on a success, so an `ok` outliving one attempt shuts the next dialog as soon as any signal moves ([#350](https://github.com/radiosilence/jaritanet/issues/350))

## 0.1.24

### Fixed

- An add interrupted by a restart is picked up again. 0.1.23 claimed this and did not do it: `--bt-load-saved-metadata` resolves a restored magnet off the disk before aria2 answers a single RPC, so it comes back named after its file rather than `[METADATA]…` and the rule that looked for one matched nothing. The two fixes cancelled each other out ([#362](https://github.com/radiosilence/jaritanet/issues/362))
- An unfinished add is now recognised by what aria2 holds — paused, with no `select-file` — and reconciled continuously rather than once at startup, so a magnet that resolves long after boot is picked up too. A download somebody paused on purpose already carries a selection, and is left alone ([#362](https://github.com/radiosilence/jaritanet/issues/362))
- An adopted add is narrowed in place when its metadata pass is already over, rather than waiting ten minutes for a `followedBy` that will never appear while the download runs unfiltered ([#362](https://github.com/radiosilence/jaritanet/issues/362))

### Changed

- aria2 creates the followed download stopped (`--pause-metadata`), so the filter's selection lands before any content is fetched. The add no longer pauses it — that raced with aria2's own stop, fetched the whole torrent meanwhile, and stranded the download outright if the process died in the window ([#362](https://github.com/radiosilence/jaritanet/issues/362))

## 0.1.23

### Fixed

- A restored download resumes from the torrent on disk rather than asking the swarm for metadata it already has, so a deploy no longer leaves rows on "finding peers" over data that is already complete ([#359](https://github.com/radiosilence/jaritanet/issues/359))
- An add interrupted by a restart is picked up and finished on startup. It came back paused — that is how aria2 serialises one — with nothing left to start it or to narrow it to the files worth keeping ([#359](https://github.com/radiosilence/jaritanet/issues/359))
- An add no longer loses the race with its own pause. aria2 refuses to unpause a group until it has finished stopping, and a single attempt left the download stopped for good ([#359](https://github.com/radiosilence/jaritanet/issues/359))
- A restored torrent being re-hashed says "checking files" rather than "downloaded". aria2 counts every piece as complete before it starts checking them, so the state that answered first was the wrong one for the longest wait a deploy has ([#359](https://github.com/radiosilence/jaritanet/issues/359))
- The bar and the bytes beside it follow the hash check while one runs, rather than sitting at whatever the download reached ([#359](https://github.com/radiosilence/jaritanet/issues/359))

## 0.1.22

### Added

- `web/app.ts` is now typechecked and bundled with rolldown into a content-hashed `assets/app-<hash>.js`, so a deploy's new script can no longer be served from a browser cache still holding the old one ([#340](https://github.com/radiosilence/jaritanet/issues/340))
- `mise run mariastew:icons` adds a macro to `templates/icons.html` for any `icons::<name>` a template calls that isn't defined yet, sourced from the `lucide-static` package ([#357](https://github.com/radiosilence/jaritanet/issues/357))

## 0.1.21

### Changed

- Ask for the clipboard from a Paste button beside the field, not on every open. Safari's Paste bubble cannot be suppressed, only anchored to the touch that asks for it ([#353](https://github.com/radiosilence/jaritanet/issues/353), [#356](https://github.com/radiosilence/jaritanet/pull/356))

### Fixed

- Make the add sheet usable on iOS: full width, above the keyboard, sized to its content, and no scroll on a page that fits ([#353](https://github.com/radiosilence/jaritanet/issues/353), [#356](https://github.com/radiosilence/jaritanet/pull/356))
- Opening the sheet no longer opens the keyboard with it ([#353](https://github.com/radiosilence/jaritanet/issues/353), [#356](https://github.com/radiosilence/jaritanet/pull/356))
- Stop the "Added" banner flashing up on every page load ([#353](https://github.com/radiosilence/jaritanet/issues/353), [#356](https://github.com/radiosilence/jaritanet/pull/356))
- Create a folder without pasting a magnet first — the button was validating the add form it happens to sit inside ([#353](https://github.com/radiosilence/jaritanet/issues/353), [#356](https://github.com/radiosilence/jaritanet/pull/356))

## 0.1.20

### Changed

- "Done" is "Clear" and "Delete download" is "Cancel & delete" — both now say what they do to the list, and a completed download reads "downloaded" rather than "ready" ([#354](https://github.com/radiosilence/jaritanet/issues/354))
- Every control that changes something on the server spins and disables itself for its own request, rather than waiting for the next snapshot to show the press landed ([#354](https://github.com/radiosilence/jaritanet/issues/354))
- Clearing holds the response open until aria2 has actually let go, and stops the download with `forceRemove` rather than waiting for the swarm to be told. A removal that does not take answers with a status instead of a silent 204 ([#354](https://github.com/radiosilence/jaritanet/issues/354))
- Use magnet icon for add button
- Every mutation is now bounded: 10s on any aria2 call, 10s on `mkdir`, and one second of retries on a removal ([#354](https://github.com/radiosilence/jaritanet/issues/354))

## 0.1.19

### Added

- Show the running version under the list ([#341](https://github.com/radiosilence/jaritanet/issues/341), [#344](https://github.com/radiosilence/jaritanet/pull/344))

## 0.1.18

### Added

- Say something when there is nothing in the list ([#328](https://github.com/radiosilence/jaritanet/issues/328), [#333](https://github.com/radiosilence/jaritanet/pull/333))

### Fixed

- Skeleton for the picker's wait, not the last folder dimmed ([#294](https://github.com/radiosilence/jaritanet/issues/294), [#331](https://github.com/radiosilence/jaritanet/pull/331))

## 0.1.17

### Performance

- Compile mariastew and auth on the runner, not in docker build ([#289](https://github.com/radiosilence/jaritanet/issues/289), [#327](https://github.com/radiosilence/jaritanet/pull/327))

## 0.1.16

### Added

- Read the clipboard when the add sheet opens ([#300](https://github.com/radiosilence/jaritanet/issues/300), [#324](https://github.com/radiosilence/jaritanet/pull/324))

## 0.1.15

### Fixed

- A session for aria2, so a deploy stops erasing the queue ([#288](https://github.com/radiosilence/jaritanet/issues/288), [#329](https://github.com/radiosilence/jaritanet/pull/329))
- One poll for the whole process, and send rows not the list ([#317](https://github.com/radiosilence/jaritanet/issues/317), [#323](https://github.com/radiosilence/jaritanet/pull/323))

## 0.1.14

### Added

- Draw the icons with Lucide, not unicode ([#296](https://github.com/radiosilence/jaritanet/issues/296), [#302](https://github.com/radiosilence/jaritanet/pull/302))

## 0.1.13

### Fixed

- A Done button that actually clears the download ([#316](https://github.com/radiosilence/jaritanet/issues/316), [#321](https://github.com/radiosilence/jaritanet/pull/321))

## 0.1.12

### Fixed

- Clock times in the log, and stop the state flapping ([#298](https://github.com/radiosilence/jaritanet/issues/298), [#320](https://github.com/radiosilence/jaritanet/pull/320))

## 0.1.11

### Fixed

- Sweep the tree on completion, not aria2's file list ([#315](https://github.com/radiosilence/jaritanet/issues/315), [#319](https://github.com/radiosilence/jaritanet/pull/319))

## 0.1.10

### Added

- Rate and time left on the collapsed row ([#308](https://github.com/radiosilence/jaritanet/issues/308), [#318](https://github.com/radiosilence/jaritanet/pull/318))

## 0.1.9

### Added

- Say what aria2 is actually doing ([#298](https://github.com/radiosilence/jaritanet/issues/298), [#307](https://github.com/radiosilence/jaritanet/pull/307))

## 0.1.8

### Fixed

- Show the add, and let a destination be undone ([#292](https://github.com/radiosilence/jaritanet/issues/292))

## 0.1.7

### Fixed

- A picker that says it is working, and a reachable aria2 ([#287](https://github.com/radiosilence/jaritanet/issues/287))

## 0.1.6

### Added

- The add flow tells you what happened ([#286](https://github.com/radiosilence/jaritanet/issues/286))

## 0.1.5

### Fixed

- bt-metadata-only stops followedBy from ever appearing — drop it ([#284](https://github.com/radiosilence/jaritanet/issues/284))

## 0.1.4

### Fixed

- Recognise tracker-attribution spam in the filter
- A selective torrent is finished when its selected files are, not when total_length is ([#282](https://github.com/radiosilence/jaritanet/issues/282))
- Select the right files, and stop lying about being done ([#281](https://github.com/radiosilence/jaritanet/issues/281))

## 0.1.3

### Added

- Docker compose seeds its own fixtures on `up`

### Fixed

- Wrap long directory names instead of clipping them

## 0.1.2

### Added

- Seed dev fixtures shaped like the real library
- Docker compose for local dev

### Fixed

- Downloads actually download, and the UI works on a phone

## 0.1.1

### Fixed

- Use colon syntax for data-on so Datastar binds it

## 0.1.0

### Added

- Initial release: paste a magnet, and later just watch the thing ([#254](https://github.com/radiosilence/jaritanet/issues/254), [#268](https://github.com/radiosilence/jaritanet/pull/268))
