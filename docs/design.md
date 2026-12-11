# Why it behaves like this

aria2 holds all the state; this service holds none. Most of what follows is a
consequence of that, and of the fact that the thing being reported on is a
torrent — which can stall, seed forever, or resolve into a name nobody asked
for.

## When there is nothing to show

`#downloads` is three things, not one, and which of them it is says something
different. Rows, when there are rows. "nothing downloading", with the one thing
to do about it, when the queue is genuinely empty — an empty container and a
list that failed to render looked identical, and the difference is the whole
question someone is asking when they open the page and see nothing. And a
warning in place of the list when aria2 could not be reached, since inviting a
paste is advice that cannot work while the service that would accept it is
down.

The warning lives inside the container rather than beside the header because it
is a claim about the list, and the container is what gets replaced when that
claim stops being true — see the first-tick note under **Polling**.

## What a row says it is doing

A row is the kit's `Card`, as séanced's downloads are. In the open it answers
"how is it going" — name, state, the destination and the transfer — and offers
its buttons; what aria2 is doing is in disclosures beneath. The transfer is koan-kit-web's `Transfer`: the bar, the bytes done
of the total, and the current rate and time left, which are there because a bar
raises "will this be done tonight" and cannot settle it; behind a tap they were
one tap too many. The rate and the time left are absent rather than zeroed when
nothing is moving, which is also why there is no countdown on a seeding row.

Each reading carries a rate and the instant it last changed, and the page moves
the bytes and the countdown from that rate between readings, so a row advances
smoothly however the stream's patches arrive. The instant changes only when
aria2's bytes or rate do (`aria2::stamp`). Stamped at every read, an unchanged
reading would restart from the same bytes each poll and draw a sawtooth, a
download that stalled with its last rate still reported would never stop, and
a row that had not changed would be streamed again on every pass.

A reading moves for two of the gaps between readings, the poll's sleep plus the
round trip that brought it, so a row runs on until the next is due and freezes
if it does not come. The rate is nought, and the row stands still, whenever the
bytes are not being downloaded: during a hash check, whose bytes are hashed
rather than fetched; and on a finished or paused row. A magnet with no size yet
has no bytes to count towards, so its transfer is a waiting meter with aria2's
rate beside it while there is one, the difference between a magnet that is
resolving and one that is stuck. aria2's rate is the whole torrent's, and a selective torrent
also fetches the pieces its skipped files share with the chosen ones, so the
rate the bar moves at is scaled to the chosen share of the torrent.

Expanding it answers "what is aria2 actually doing", which needs rather more
than a percentage:

- **The state is granular where the waiting happens.** Between pasting a
  magnet and the first byte is the whole of the time anyone spends wondering,
  so that stretch is *finding peers* (the magnet has not resolved), *queued*
  (parked behind `maxConcurrentDownloads`, which "no seeders" would make look
  like a fault), or *checking files* (aria2 is hashing data that was already
  on disk, which reads as zero speed with peers connected and would otherwise
  be indistinguishable from stalled).

  *finding peers* is deliberately **not** split further on the connection count:
  DHT hands out peers that have never heard of the infohash, so on a dead magnet
  the count oscillates between zero and a handful every few seconds while
  nothing arrives, and a split would flap both the badge and the activity log.
  Nothing in one `tellStatus` separates a magnet nobody has from one that is
  merely slow. How long it has been does, and that is what the log's timestamps
  answer.

  It also holds through the metadata pass. That pass reaches aria2's
  `Complete` the moment the *torrent file* arrives, so every reading taken off
  its byte counters would describe the wrong download: a green row saying
  "downloaded" with a full bar and "0s left", a Telegram announcement, and a
  `library::sweep` of a directory nothing has been written to. A metadata pass
  measures nothing (`Download::display_totals`), so it renders as the unknown
  it is: indeterminate bar, no size, no ETA, still *finding peers*.
- **Readings, not just a bar:** bytes done against total, up and down rates,
  bytes given back and the share ratio, peers against seeders, and the piece
  count and size — which is the explanation for both lumpy progress and for a
  deselected file landing anyway.
- **The file list, deselected files included.** What `filter::is_garbage`
  refused reached the disk and the pod's log and nowhere else, so "why did it
  not download that one" had no answer on the page.
- **`errorCode` in words.** aria2 fills `errorMessage` in for some failures
  and leaves it empty for plenty of others; a row that failed with nothing
  written on it was the ordinary shape of "it broke and nothing says why". The
  code is always there, so the ones reachable from a magnet are named
  (`error_code_meaning` in `src/aria2.rs`).

### The Logs panel

Per torrent, in the row: the account of what happened to it, kept in
memory by `src/activity.rs`. It exists because the interesting part of adding
a magnet happens *here* and aria2 has never heard of it — `add::start`
runs detached from the request that started it, and its resolve, its file
selection and its failures went only to the pod's log. A magnet that never
resolved left a row reading "starting" indefinitely with the explanation
sitting in `kubectl logs`.

It is live for free: the panel is part of the row markup the SSE stream
already patches (`patch_elements`), so an open panel refreshes in place with
no second connection per torrent and nothing to leak when it is closed.

A log follows the torrent rather than the gid. A magnet resolves under one gid
and `follow-torrent` spawns the real download under another; the first
disappears from every list this UI reads at the moment the second appears, so
`Activity::link` points the second at the first's log and both names reach one
record from then on.

This is the only state on this side of aria2, and it is deliberately bounded
and lost on restart: it explains how a download got where it is, while *where
it is* still comes from aria2. A restarted pod re-reads reality exactly as
before and loses only the narrative — a download already in the queue when the
pod started simply has no panel, rather than an empty one implying its history
went missing.

## Why files land straight in the library

Downloads are written directly into the media tree the picker offers, not a
staging directory that something else sweeps later. That is safe because the
scene-garbage filter (`src/filter.rs`) runs as early as it can: adding a
magnet resolves under its own gid first, `follow-torrent` spawns the real
download from the resolved metadata, `filter::is_garbage` picks the indices
worth keeping from *that* download's own file list — not the resolving gid's,
which always has exactly one entry, itself — and `aria2.changeOption` applies
the selection to it.

The resolving gid's own result is discarded once the real download exists.
aria2 keeps every stopped result until told otherwise, and these would
otherwise accumulate one per add in the list the poller reads.

`--pause-metadata` is what makes that safe. aria2 creates the followed download
already stopped, with its full file list readable, so the selection is in place
before a single content byte arrives — measured against a real swarm, nothing
reaches the disk in that window but the saved `.torrent`. `finish_add_inner`
only has to release it at the end.

Two earlier shapes were worse, and both are worth remembering. `bt-metadata-only`
stops `follow-torrent` from ever spawning the real download at all, so
`finish_add_inner` polls for a `followedBy` that never arrives — see the commit
that removed it for the production incident. Pausing the download from here
instead lost a race with itself: aria2 refuses to unpause a group until it has
finished stopping, the download fetched every file in the torrent meanwhile,
and a process that died in that window left one aria2 serialised as paused with
nothing that would ever start it.

The option lives on the aria2 process, so the add does not assume it: the
child's own status decides whether there is a pause to release, and an aria2
started without it still works, leaving whatever it fetched before the
selection landed to the sweep below.

aria2 also downloads whole pieces regardless of selection, so a small
deselected file sharing a piece boundary with a selected one can land anyway
even once selection is correct. `library::sweep` runs from the same
completion watch that sends the Telegram message and deletes whichever of the
download's own files `filter::is_garbage` flags, selected or not, along with
the directories that leaves empty below `dir`.

It judges aria2's file list rather than the disk, and within it only paths
aria2 holds bytes for that were not there before the download started (see
the next section). A download aria2 already knew about when the service
started never had a selection applied, so every file reads as selected, but
its garbage is still in that list. What is not in it is not the torrent's: a
release added into a folder that already holds artwork or metadata of its own
leaves those files alone, and so does a listed path aria2 never wrote, which
may hold a media server's artwork by now. The sweep also runs once over
everything already finished at startup, since a download that completed while
the pod was down never had one; it is idempotent.

## What deletion is allowed to touch

Two things delete from the library: the sweep above, and cancelling an
unfinished download. Both go through `library::remove_contained`, which unlinks
only a regular file inside a root, reached through no symlink below the root
(`Config::resolve_unlinked`). A linked directory inside a root still lands
somewhere else in the library, and a delete named for one release would act on
another's folder.

aria2 runs with `--check-integrity`, so a file already at a path a torrent
lists is hash-checked when the download starts and counted as complete,
exactly like one it fetched. Re-adding a season pack into the folder that
holds some of its episodes is the ordinary case, and nothing aria2 reports
afterwards tells those episodes apart from the new ones. The difference is
only visible before the download starts, so `add::finish` records which
listed paths already exist while aria2 holds the download paused
(`--pause-metadata`), before it has opened anything (`state::Preexisting`).
Neither cancel nor the sweep touches a recorded path: both ask
`library::written` which files a download wrote.

The record is kept in `STATE_DIR`, which the chart puts on aria2's state
volume, because the moment it matters most is just after a restart: the
notifier sweeps every finished download it finds as it starts. A download with
no record (one added before the record was kept, or a process run without
`STATE_DIR`) gets the cautious answer. Cancel deletes only selected files aria2
has not completed, since a complete one may be a pre-existing file it verified,
and the sweep deletes nothing, since its candidates are complete files. That
leaves junk behind in exchange for never deleting a file nobody can prove the
torrent wrote.

`clean-dls` in the dotfiles — the script `filter.rs` is ported from — ends by
handing the tree to `prune`, which deletes any directory under a size
threshold. That stays a decision for someone watching it happen; only
directories this sweep itself emptied go.

## The destination picker waits, and says so

Every drill-down is an uncached `readdir` against the media volume — a
mechanical disk in a USB enclosure — where a root with a hundred-plus direct
children is the ordinary case. Seconds is its normal speed. That is not worked
around: the obvious in-memory cache keyed by path is wrong the moment the
picker's own Create folder writes a directory it does not know about, and it
would be buying back a second of a wait nobody is blocked on, at the price of a
picker that can show a folder which is not there.

So the wait is shown instead. What that has to get right is the second in the
middle, because the picker is a bottom sheet and the list is the only thing in
it: dimming the current list to half opacity said "working" honestly enough,
but everything it dimmed belonged to the folder just left, which is the one
thing on screen actively answering the wrong question — and reading it for a
moment is what makes someone tap again. Skeleton rows assert nothing. They are
overlaid on the real list rather than swapped in for it, so the list keeps its
box (`invisible`, not `hidden`) and the sheet does not resize under the thumb
that just tapped and back again a second later.

Create folder carries its own `data-indicator` even though the picker it lives
in already has one: Datastar's indicator plugin only counts requests raised by
its own element, so the signal the delegated browse handler sets says nothing
about that button, and pressing it showed nothing at all while it created a
directory and re-listed the parent.

## One image, run twice

The service and `aria2c` ship in the same container image (see `Dockerfile`);
the pod runs it as two containers sharing a network namespace. That puts
aria2's JSON-RPC on `127.0.0.1:6800`, reachable only from inside the pod — so
aria2 carries no credential of its own, and this service is the only gate in
front of it.

Peers reach aria2 on a fixed port (`listenPort`, 51413), published on the
node and forwarded from the house router by the `mariastew-portmap` pod. The
port is fixed because nothing can forward one that changes on restart, and
the mapper is a separate host-network pod because UPnP discovery is an SSDP
multicast the pod network does not carry — being on the LAN means leaving the
NetworkPolicy, and the pod that writes to the media library is not the one to
take out of its confinement for that.

**TCP only, and the UDP half must stay unpublished.** aria2 sends its tracker
announces and DHT queries from the same port it listens on. Give that port a
UDP `hostPort` and the replies arrive addressed to it, so Cilium matches them
against the hostPort service on the way into the pod and rewrites their source
port; aria2 keys a reply to the endpoint it asked, sees a stranger, and drops
it. Every announce then times out
(`UDPT received CONNECT reply from <tracker>:<random> invalid transaction_id`)
and every DHT lookup goes unanswered — a client with no way to find a peer, so
magnets sit on "starting" forever while the swarm is healthy. Outbound DHT and
uTP are unaffected, which is how any client behind a NAT operates anyway.

DHT needs one more thing to be real: a bootstrap node (`--dht-entry-point`)
and a routing-table file it can actually write. `--dht-file-path` defaults
under `$HOME/.cache`, and HOME is unset here, so aria2 resolved it to
`//.cache` and could neither load nor save — leaving every peer lookup to run
against an empty table. It now points into `statePath` below rather than at
`/tmp`, so the table is not thrown away with the container on every deploy.

Being reachable is not only about seeding. A peer nobody can dial connects
only to those who accept its own connections, and clients rank unconnectable
peers last when choking, so it depresses download speed too — the usual
explanation for a well-seeded torrent crawling. Before this existed a finished
torrent sat at `seeder: true` with zero peers and zero bytes uploaded, which
is seeding in name only.

Set `upnp: false` where the router has UPnP disabled or a forward is
configured by hand. The mapper is then not created and aria2 goes back to
being outbound-only, which makes a row reading "can't connect" (peers exist,
none connected) ordinary rather than a fault — see `Health` in `src/aria2.rs`.

**The mapper splits root from the parser.** `upnpc` parses whatever answers
on the LAN, which is where miniupnpc's CVEs have been. apk needs root to
initialise a package database, so a root init container installs miniupnpc
into an `emptyDir` and the long-running container runs `upnpc` as nobody
(65534) with that volume mounted read-only and only its `usr/lib` on
`LD_LIBRARY_PATH`. Neither container keeps a capability, and both have a
read-only root filesystem: apk writes nothing outside the volume. `upnpc`'s
output mixes the house's WAN address with text any LAN device chooses, newlines
included, so the log never carries it: a failure is the UPnP error number, a
fixed message or the exit status, and a success names the internal address
only when it parses as IPv4 and a port. `upnpc -a @` picks the LAN address
facing the router itself. A failure retries in five minutes, or half a lease
when the router gives the same answer again.

Both containers run `VERSIONS.alpine`, one digest-pinned image, because the
libraries in the volume are loaded by that image's musl. miniupnpc comes from
alpine's repository rather than an image built here, so this pin is the
mapper's whole supply chain. It is bumped by hand and must stay on a
supported alpine branch, 3.24 or later; an end-of-life branch stops receiving
miniupnpc fixes.

Bandwidth is intentionally unthrottled in both directions
(`maxOverallDownloadLimit` / `maxOverallUploadLimit` default to `0`). The
media volume is a mechanical disk in a USB enclosure and saturates well before
a network link does, so the knob that actually matters is
`maxConcurrentDownloads` — concurrent torrents are concurrent write streams
landing in different regions of one spindle, which is a seek storm rather
than a throughput problem. Lower it first if downloads crawl while the
network looks idle.

Egress is deliberately **not** routed through the estate's VPN exit nodes
(see the `NetworkPolicy` in `deploy/pulumi/src/mariastew.ts`): the
traffic is ordinary home-network downloading, and datacentre IP ranges are
widely tracker-blocked, so routing it through an exit would make it slower
and less welcome on the swarm for no benefit.

## The queue outlives the pod

There is no database on this side, so aria2 holding all the state means aria2
losing all the state is the whole service losing it. Every version bump
recreates the pod — `strategy: Recreate`, one node, hostPath mounts — and aria2
came back knowing nothing: the bytes survived and `--continue=true` would have
resumed them, but only if someone remembered which magnet it was and pasted it
back. Seeding torrents just stopped. Nothing said anything had been dropped;
the row was simply gone, which is cheap to notice at 1% and expensive at 90%.

`--save-session` and `--input-file` now name the same file, so what a deploy
tears down is where the next one starts. Three things make that actually work:

- **`--save-session-interval`.** A pod is killed, not asked, so a session
  written only on a clean exit is a session that is often not written. The
  interval bounds the loss to itself. aria2 hashes the session before writing
  and skips an unchanged one, and it writes `aria2.session__temp` and renames
  it into place, so there is no torn file to come back to.
- **`--force-save=true`.** aria2 calls a download whose data is complete
  *finished* even while it is still seeding, and the serialiser skips finished
  downloads unless forced. Without this the case with nothing left to resume and
  everything left to lose — a 7.84GB torrent seeding to the swarm — was the one
  case the session did not cover. It also keeps the `.aria2` control file for
  those, which is what makes a restored seed a resume rather than a
  rediscovery.
- **An init container that touches the file.** `--input-file` on a path that
  does not exist is fatal, not empty: aria2 exits with
  `errorCode=1 Failed to open the file` and the pod crash-loops. An empty file
  is fine and so is a malformed one — unknown lines are warnings — so
  "missing" is the only case there is to handle.

A magnet added through `addUri` is saved as the magnet, and the options changed
on the resolved download go with it — aria2 serialises whatever is set on the
group — so a restored torrent keeps the `dir` it was heading for and the
`select-file` the filter narrowed it to, rather than starting over and pulling
down the scene garbage that was deselected.

### Restoring the magnet is not restoring the torrent

What the session holds is the magnet, so restoring one alone hands the
infohash back to the swarm and waits — for metadata already held, to resume
bytes already on the disk. A well-seeded torrent answers in seconds and a
sparse one never does, which is a resume whose reliability is a property of
other people, and the row says "finding peers" over a finished download.

`--bt-save-metadata` writes the resolved torrent out, and
`--bt-load-saved-metadata` reads it back before asking anyone, so a restart is
a disk read rather than a negotiation — restoring with the network unplugged
loads the metadata and finishes verification in two seconds. aria2 names the
file `<infohash>.torrent` and puts it beside the data, with no option to put it
elsewhere, so ~60KB per torrent sits in the library next to what it describes.
It is not in the torrent's file list, so `library::sweep` never
considers it, and it survives to be read.

Anything added before this existed has no saved torrent and falls back to the
swarm.

### An add is two steps, and a restart can land between them

`add::start` runs detached from the request that started it: aria2
resolves the metadata, and this waits for the download that comes out of it,
narrows it to the files worth keeping, and starts it. A pod replaced inside
that gap loses the second step alone — aria2's session restores the first.

What came back was worse than nothing. The narrowing happens under a pause,
aria2 serialises `pause=true` alongside the magnet, and a restored paused
magnet does not even ask for metadata. The download sat there permanently,
with the selection never applied and nothing left that would ever apply it.

**An unfinished add is a paused download with no `select-file`.** aria2 holds
that mark, `finish_add_inner` writes it exactly once at the end of the
sequence, and nothing else writes it at all — so `getOption` answers "is
anybody finishing this" without inferring anything from names or byte counts,
and a download somebody deliberately paused is left alone because it already
carries one.

`resume` reconciles on that rule, off the snapshots the poller already
publishes, and it costs one `getOption` per *paused* download per tick — a
running queue asks aria2 nothing extra. An `Adding` claim keeps it from
adopting the add running beside it, which is the same state for the second or
two it lasts.

Two earlier rules for this were wrong, and both failed silently:

- **A `[METADATA]` row at startup.** `--bt-load-saved-metadata` reads the
  torrent off the disk before aria2 answers a single RPC, so a restored magnet
  comes back named after its file and never matches. The two fixes cancelled
  each other out and the stranding stayed exactly as it was.
- **Only at startup.** A magnet that resolves a minute after boot produces its
  paused download a minute after boot, and a one-shot has long since run.

The same restore is why `add::follow` exists. An adopted add is usually
*already* the download it would have been followed to — the metadata pass is
over, `followedBy` will never appear — so waiting for one is ten minutes of
polling and a timeout with the download running unnarrowed throughout. aria2
tells the two apart: an unresolved magnet has no `bittorrent.info.name` and one
file called `[METADATA]<dn>`, a real download has the torrent's own name and
its real file list.

Nothing the interface cleared comes back. `library::remove` follows `remove` with
`removeDownloadResult` and keeps asking until aria2 answers that it holds no
such gid, and a result aria2 no longer holds is not one it can save — which
is the property `--force-save` would otherwise put at risk.

`--check-integrity=true` still applies on the way back in, so a restored
torrent is re-hashed before it resumes or seeds. That is a read of everything
already on disk for each restored row, on a mechanical disk, on every deploy —
the price of never trusting bytes nobody verified, and the reason to press
**Clear** on rows that are finished with rather than leaving them in the list.

### Saying so while it happens

That read is the longest wait a deploy has, and a row reading only
`completedLength` would report it as `downloaded` with a full still bar.
aria2 counts every piece in the control
file as complete *before* it starts hashing them, so `completedLength` is
already final for the whole check and only `verifiedLength` moves — sampled on
a real restore, 57MB to 762MB in 1.4s on an SSD, and minutes on the disks this
runs on.

So `Health::Verifying` is decided ahead of completion rather than after it, and
the bar is drawn from `verifiedLength` while a check is running. The row reads
`checking files` with `230 MB of 754 MB` beside a bar that moves. Capped at the
total, because aria2 hashes whole pieces and a selective torrent can verify
past the size of the files it chose.

### Where it lives

`statePath` (default `/var/lib/mariastew`) is a directory of its own on the
node's internal disk, holding the session and the DHT table. Deliberately not
one of `roots`: those are the media library, a share people browse and a tree
Infuse scans, and aria2's bookkeeping is neither media nor something to hand a
media scanner. The internal disk rather than the media drive because this is
the machine's state — an unmounted enclosure already leaves the pod `Pending`
on the roots, and state on the drive would go missing exactly when the drive
did.

It is mounted `Directory`, so it has to exist. kubelet creates a missing
hostPath as root, `fsGroup` does not apply to hostPath volumes, and the pod runs
as 1000, so a directory created on demand is one aria2 cannot write —
`scripts/make-seed-drive` makes it and chowns it, alongside the other local
volumes on that node. A node missing it leaves the pod `Pending` with a reason,
which is the failure worth having.

## Polling

aria2 has no notification for byte-level progress, so a moving bar means
asking. Everything about how often it can be asked follows from asking exactly
once (`src/poll.rs`): one task samples aria2 and renders what it finds, and
every open page and the Telegram watcher read its snapshots through a
`tokio::sync::watch`. Adding a viewer adds a hash comparison, not an RPC, so
the rate is a property of the process rather than of how many phones happen to
have the page open.

That is what makes it tunable at all: with one set of RPC calls and one
render *per open stream*, a second tab would double the cost and once a second
would be the honest ceiling. `POLL_MS` is 100 by default;
turn it up rather than guessing, because the ceiling is whichever of aria2's
CPU or the browser's morph gives first and which one that is depends on how
many downloads are in the list. aria2 serialises the file list of every
download it knows about on every call, and that is the part no amount of
diffing removes.

What reaches a page is diffed. Every row is hashed as it is rendered, and a
stream sends only the rows whose hash moved since the copy *it* last sent — not
since the previous snapshot, because a client too slow to collect every tick
skips some and a row that changed in one it missed still has to arrive
(`web::stream::downloads`). A seeding torrent is bytes on the wire exactly once.
The one change a row patch cannot express is a download appearing, disappearing
or changing place, since Datastar morphs by element id; that case sends the
whole `#downloads` list instead, which draws each row from the same
`downloads/download.html` a row patch is.

A stream does not begin by sending what the page already has. The page's body
says which rows it drew, and a fingerprint of each, in the `seen` signal; a
stream's first pass sends only the rows that changed since. Every pass that
sends a row or the list sets `seen` in the same answer, so it matches what the
page shows however the stream stops: Datastar drops a stream without a word
when the page is hidden or the network fails, and a `seen` handed over only at
a clean end would leave the next stream trusting rows the page no longer
has. A page
that drew the unreachable warning has no rows to keep, so the first answer
after it sends the list, which is what retires the warning.

With nobody watching it drops to `IDLE_POLL_MS`. That
interval is the notifier's alone — it is looking for a download that finished
or failed, and nothing about that is in a hurry — and the first page to open
wakes the poller immediately rather than sitting out the rest of the sleep.

## How a stream comes back

A stream can stop without anyone being told, and there are two ways. Datastar
reads a finished 200 body as the request being over, so it neither retries nor
keeps watching — an ordinary deploy ends every open stream that way, since the
pod is replaced rather than drained. And a socket can stop carrying bytes with
no error at all, which is what a suspended phone hands back; Datastar still
believes that request is live, and has nothing to notice. Its own account of
whether the stream is up is therefore the one thing the page must not ask.

What is left is silence, and silence had to be made to mean something first:
the stream sends the rows whose hash moved, so a queue with nothing running is
silent because there is nothing to say. The stream is askama_datastar's
`stream`, which sends a `datastar-heartbeat` event after 15 seconds without a
patch. The heartbeat runs on the connection's own timer rather than off the
poller's ticks, so a poller wedged on an aria2 that stopped answering does not
take every page's heartbeat down with it and reconnect all of them, to a server
whose problem another connection does not solve.

The page watches the quiet with askama_datastar's `reopen`, written onto an
element of its own in `layout.html` (`reopen_on`, which also opens it afresh
when the address changes). Every five seconds while the page is shown
it opens the stream again if the stream ended or has said nothing for 40
seconds, two heartbeats' worth, and it reopens one that ended while the page
was hidden as soon as the page is shown. A stream refused with 401, a session
the deploy ended, is not asked again until the page is next shown: no reconnect
gets past that, and asking forever would be a request every five seconds for
as long as the tab is open.

The server ends each stream after five minutes (`PACE` in
`src/web/stream.rs`, through askama_datastar's `paced`), and the page opens the
next. A socket that died without either end noticing would otherwise hold its
viewer, and with it the poller's busy rate, for as long as TCP takes to give
up. The lifetime is longer than séanced's minute because the bars stand still
for the few seconds before `reopen` sees the old stream has ended.

## Seeding, and why cancel has two meanings

aria2 is run with `--seed-ratio=0.0`, which means seed with no ratio limit —
**not** `--seed-time=0`, which would mean don't seed at all. A finished
torrent therefore never leaves aria2's active list on its own; it just stops
receiving and starts only uploading. That is why the UI tracks "finished" as
a property of a still-active row (`Download::is_finished` in `src/aria2.rs`)
rather than a separate list, and why the remove button means two different
things depending on that property (`library::remove`): on an unfinished
download it deletes what the torrent wrote along with the aria2 entry — a
half-downloaded episode sitting in the library is the mess this avoids, and
what it may not delete is the previous section's subject — and
on a finished one it only stops seeding, leaving the files in place: that is
stopping an upload, not undoing a download, and deleting the episode would be
astonishing. The finished button says **clear** rather than "stop seeding":
what it means to whoever presses it is that they are finished with the row,
and it keeps every file, which is the opposite of what the destructive button
in the same slot on an unfinished row does.

Removal is asynchronous on both sides. aria2 has two calls for it and each
refuses the other's downloads: `remove` stops one that is still running,
`removeDownloadResult` discards one that has already stopped — and a download
does not move between those the instant it is asked, so the second call is
refused for a moment after the first succeeds. An errored row and a torrent
aria2 has stopped seeding are both already-stopped, so starting with `remove`
and giving up when it failed would never reach the call that works.
`library::remove` runs both in the order that applies and
keeps asking until aria2 answers `tellStatus` for the gid with "not found",
rather than trusting either call's return.

That takes long enough to need saying so. The gid goes into `state::Clearing`
before the request answers, which renders the row as "clearing" with its
controls replaced by a spinner, on every open page rather than the one that
was clicked. It has to be server-side: the list is redrawn from aria2 once a
second, so a state held in the browser would be morphed away before it was
read. The activity log is dropped only once aria2 has confirmed the removal;
if it never does, the mark lifts, the controls come back and the row says so,
because the download really is still there.

## How it is built

Two decisions worth stating plainly, because they diverge from what an
initial plan for this service assumed:

- **The crate compiles on the CI runner, not inside the `Dockerfile`.** A
  `cargo build` in a Dockerfile is one atomic layer, so any movement in
  `Cargo.lock` recompiles every dependency — 168s of them against the 15s
  this crate's own code costs. The stub-`main` layer reorders that; it does
  not subdivide it, and neither does `cargo-chef`. Cargo's own cache has the
  right granularity but cannot survive between runs inside `docker build`,
  since the `type=gha` backend does not export cache mounts. So the compile
  job holds it with `Swatinem/rust-cache` and hands the binary over as an
  artefact, which the container job unpacks into `dist/<arch>/`, the build
  context. The binaries compile on one native runner per architecture; only
  the image's `apk add` layer runs under QEMU for arm64, and the registry
  layer cache keeps it, since it depends on nothing of mariastew's. The cost
  is that `Dockerfile` does not build on its own — it wants the binaries
  beside it — which is why local iteration goes through `Dockerfile.dev`
  instead.
- **The runtime base is `alpine`, not `scratch`.** It has to carry `aria2c`
  regardless, and needs a CA bundle even for the Rust binary alone: reqwest's
  `rustls` feature pulls in `rustls-platform-verifier`, which reads the
  system trust store and does not fall back to compiled-in webpki roots. One
  `apk add ca-certificates` covers both binaries, since they share the OS
  trust store — see the comment on that line in the `Dockerfile` for the
  exact failure this avoids.
