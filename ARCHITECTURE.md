# Architecture

mariastew is one binary in front of aria2: a page for adding magnets and
watching them download, the tasks that carry an add through to a narrowed
download, and a notifier. aria2 holds all the state; nothing is persisted on
this side. This document describes how the service is put together, and the
web UI in detail, which is built the way radiosilence's other server-rendered
apps are ([séanced's ARCHITECTURE.md](https://github.com/radiosilence/seanced/blob/main/ARCHITECTURE.md)
is the model). Why the service behaves as it does (the polling rates, what a
row's status means, why cancel has two meanings) is in
[docs/design.md](docs/design.md).

## The service

`main.rs` builds one `AppState` (configuration, the aria2 client, sessions,
the poller, the activity log, the in-flight marks and the topics that tell open
pages of a change) and serves `web::router` on one listener.

- **Configuration** is read once at start (`Config::from_env`); a missing or
  malformed value fails startup.
- **Auth** is a session layer over the whole protected router
  (`auth::extract::require_session`), so a route added later is protected by
  construction. Sign-in is OIDC against the estate's issuer (`auth::oidc`).
- **The poller** (`poll`) is the only thing that asks aria2 what it holds: one
  task, at the page's rate while any page is open and the notifier's while
  none is, publishing snapshots on a `watch` channel. aria2 does not say what
  changed, so each snapshot is compared with the one before as it is published.
- **Topics** (`live`) are what a page can be told of: the list, one download,
  one session. Each is told of where it is written: the poller tells of what
  differs, the activity log of the downloads that show the log written to, the
  clearing mark of its download, and signing out of its session.
- **Adding** (`add`) starts a magnet in aria2 and finishes it detached: it
  follows the magnet to the download it becomes, narrows that to the files
  worth keeping (`filter`) and releases it. `resume` finishes an add a restart
  interrupted.
- **Deletion** (`library`) is the only thing that deletes from the media
  library: cancelling an unfinished download (`library::remove`) and sweeping
  the garbage a finished one wrote (`library::sweep`). Both ask
  `library::written` which files a download wrote, from the record of what was
  there first (`state::Preexisting`, kept in `STATE_DIR` across restarts), and
  every deletion goes through `library::remove_contained`.
- **The notifier** (`notify`) reads the poller's snapshots, records health
  changes in the activity log, has `library` sweep the garbage a finished
  download wrote, and sends Telegram messages, drawn from `templates/notify/`.

None of these import anything from `web`.

## The web UI

Server-rendered HTML, patched over server-sent events by
[Datastar](https://data-star.dev). Markup comes from askama templates and the
components of [koan-kit-web](https://github.com/radiosilence/koan/tree/main/koan-kit-web);
routes, pages and their live updates are [askamastar](https://github.com/radiosilence/askamastar)'s,
over the glue in [askama_datastar](https://github.com/radiosilence/askama-datastar).

```
src/web.rs                             what stands around the routes: the session, assets, headers
src/web/assets.rs                      the embedded files and their fingerprinted URLs
src/web/routes.rs                      the router, written by `sdo`
src/web/routes/__root.rs               the state the routes read, and what the document needs of a view
src/web/routes/index.rs                `/`, the Downloads page: the list
src/web/routes/index/-download.rs      one download, a part of the page
src/web/routes/index/-actions.rs       pause, resume and remove
src/web/routes/index/-add.rs           the add sheet and POST /add
src/web/routes/index/-destination.rs   the destination picker, GET /browse and POST /mkdir
src/web/escaping.rs, tests/            the escaping guard, and the page's tests
templates/__root/layout.html           the document
templates/index/page.html              the page, which extends it
templates/index/-<region>.html         the parts of it with a view of their own
templates/notify/                          Telegram messages, outside the web UI
```

What answers at an address is in the file named for it, by askamastar's
[file convention](https://docs.rs/askamastar/latest/askamastar/reference/index.html#files),
which is TanStack Router's. A file whose name begins with `-` is part of the
page whose folder it is in, and templates have the names of the files that draw
them.

### The routes

`sdo` writes `routes.rs` from the files: `mise run dev` at every change, and
`sdo routes` once, which lists every address with its file. CI fails if it is
not what the files say. A route is a struct under `#[get("…")]` or
`#[post("…")]` beside its handler, holding the path and what the request says,
and templates write addresses from it (`Pause::at(self.gid.as_str())`), so a
link or a button cannot name a route that does not exist.

- **The page**: `Downloads`, `GET /`, which is also where its live updates
  come from.
- **Actions**: everything the page posts to or reads in place: `/add`,
  `/browse`, `/mkdir`, and `/downloads/{gid}/pause|resume|remove`.

All of it sits behind the session layer, and askamastar refuses a POST that
another site's page sent. Sign-in, `/healthz` and the assets are outside the
session layer.

### The page

`Downloads` says how it is loaded (`Page::load`) and what it follows
(`Page::changes`), and askamastar does the rest: it draws the page whole for a
browser, and for an open one loads what changed, at most four times a second,
and sends the elements with an `id` that differ. Nothing is kept in signals.

The page follows `Topic::List`: which downloads there are and in what order, and
whether aria2 answers. Each download is a `Part` that follows its own
`Topic::Download(gid)`, so one that moves is read from the last snapshot, drawn
and sent, and neither the page nor another download is. Its bar and the bar of
each file have ids of their own, since those are what moves: a change to one is
sent without the panel and the list of files around it. When the list changes
the page is loaded, and every download is drawn from the snapshot it read.

Neither asks aria2 for anything. The page's `load` draws the poller's last
snapshot; when that is over a second overdue, as it is for the first page after
a quiet spell, it wakes the poller and waits a second for one. If none comes the
page is drawn from the last, since only the poller calls an outage. The first
since the service started is waited for as long as aria2 may take to answer,
there being no other to draw. An open page holds `Poll::watching`, which keeps
the poller at the page's rate and tells of nothing.

The session is checked where the page is: by the session layer at each
connection, about once a minute, and by the page's `load`. The page follows its
session, so signing out elsewhere, or the session's own end, has it loaded and
refused at once, which ends the updates of every part of it and sends the
browser to sign-in. A download's own `load` does not look the session up. It
runs up to four times a second for each download that moves, and could only find
what the page has been told of already.

A part must be the same markup when drawn twice from one state, or it would be
sent at every change to its download. The kit names each control's busy signal by
what the control is, so a row holds still; a row redrawn while its own request
runs keeps its spinner turning.

What only the browser knows sits in one element under `askamastar::keep`,
which a redraw leaves alone: the add sheet with what was read into it, the
question being asked, and the flash. The server's clock is an attribute of the
same element, since it differs at every drawing.

### Actions

An action changes something and draws none of the page:

- **Pause, resume, clear**: each redirects to the page, which is open and shows
  the change by itself, or answers an error status with why aria2 did not do it.
  The kit says that in the question the action was asked by, and otherwise as a
  flash; a 401 sends the page to sign-in. Clear waits for aria2 to let go
  (`library::remove`), so the button's own wait is the wait, and the question
  it asks first, on a finished download or not, closes when it is answered.
- **Add**: the sheet is a `kit::Sheet::loads`, which reads its body
  afresh each time it opens, so an abandoned attempt leaves nothing behind. A
  batch that went in whole redirects to the page, which closes the sheet; the
  new rows appear behind it. A refusal is an error status with why, which the
  sheet says beneath its head, and what was typed stays. A batch partly taken
  answers with `kit::Sheet::error` and with `#magnets` holding only the magnets
  that did not go in.
- **Browse, make a folder**: the picker is in the kept sheet, which no update of
  the page reaches, so each answers with `#destination` as it now stands, or
  with why not, which the sheet says. Browsing is a read, whose error status
  carries no words to the page, so it answers with `kit::Sheet::error`.

### Templates and markup

Every view is a struct with a file under `templates/`, declared by
`#[askamastar::view]`; there are no inline template sources. A view embeds
another by holding it, and askama writes it as markup and escapes every other
value. Nothing builds markup with `format!`,
nothing calls `Html::trusted`, and no template uses `|safe`. A wrapper is a kit
component with a slot (`{% filter kit::wrap(…) %}`).

Datastar expressions are constants. A value that differs per row goes in a
`data-*` attribute, escaped, and the expression reads `el.dataset`, as every
button's URL is the kit's `data-url`. The app writes no expressions of its own:
the magnet rows are the kit's `RepeatField`, a log line's time is its `Time`,
and every sheet keeps above an on-screen keyboard by itself. There is no
browser script beyond Datastar.
Signals are named by the program, never built from data. The app declares
none: the kit's start with `_`, which Datastar does not send.

### Patch targets

A part of the page is sent alone by its id, so ids are where the page changes,
declared once in the template. One that repeats, or differs between two
drawings of the same thing, has what is around it sent instead:

| Where | Ids |
|---|---|
| Layout | `main`, and `kept`, which a redraw leaves alone |
| Downloads | `downloads` |
| A download | `dl-<gid>`; its bar `moved-<gid>` and each file's `file-<gid>-<index>`, which are sent alone as they move; and `details-<gid>`, `files-<gid>` and `log-<gid>`, whose ids are what make the kit's `Disclosure` keep a panel open across a morph |
| The add sheet | `magnets`, `destination` |

Two more ids are named by something outside them rather than patched: the
sheet's `add`, which the header's button opens through `commandfor`, and the
forms `add-form` and `mkdir-form`, which the footer's add button and the
picker's folder controls belong to (`kit::Button::sends`, an input's `form=`).
The kit's own (`kit-confirm`, `flash`, and `add-error`, where the sheet says why
something failed) are the kit's.

### The kit

Every control, status, meter, notice, flash, empty state, disclosure, sheet
and question is a koan-kit-web component; templates add layout utilities
only. Buttons that send requests are busy for exactly as long as their own
request runs; a download's buttons share a `busy_key` of its gid, so pressing
one disables the other and its status turns while either runs, and the
picker's controls share one key, so a second press while a folder is read does
nothing, and the listing being left sits under the kit's `Cover` for that
key. The stylesheet is compiled from the crate's own source (`mise run kit`
links it), so one version in `Cargo.lock` names both the markup and the rules
that draw it. What the kit cannot yet express is tracked on
radiosilence/koan#2365.

### The guard

`web::escaping` builds the real router against a mock aria2, fills every field
a person, a torrent or aria2 controls with markup-shaped text (a torrent's
name and file paths, aria2's error message, the activity log, a root's name, a
folder on disk and one a person makes), and requests the page whole and in
place, its live updates, the sheet and the picker, and posts the add and make-folder
forms. `askama_datastar::escaping::Guard`, told the hostile text, the templates
directory and the element names the kit writes, finds markup of the templates'
own escaped (a fragment spliced in as text), the text escaped twice, or the
text left as markup. A new page, region or field a person controls belongs in
it.
