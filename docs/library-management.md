# Library management

How Media Cabinet writes to library folders: what a root allows, how existing files get organised, and how new files come in. It replaces the per-root write policy (`managed`, `adaptive`, `read_only`) and the import-target flag as people see them.

## Principles

- **Nothing changes on disk by itself.** A scan only reads. Files are renamed, moved or added only when someone runs Organise or an import, or drops a file into a library's inbox. Download clients, other media servers and \*arr tools all depend on paths, and a wrong match that renames a whole series quietly is worse than a messy folder.
- **Every change can be previewed.** Organise and the import tool show the before and after, and you can untick what you don't want before applying it. The API keeps `dry_run`.
- **Never overwrite** (unchanged from today). If a destination exists, that file is skipped and the plan says why.

## Roots: writable or read-only

A root has one setting, **Read-only**, off by default.

- **Writable** (the default) means Cabinet may write to the root when asked: Organise, imports, moving a series, fixing a folder's IDs. Being writable does nothing on its own, so it's a safe default.
- **Read-only** means Cabinet never writes there at all. Organise skips the root's files, imports go to another root, and sidecars Cabinet makes go to the cache folder. This is for a NAS share, a folder another tool owns, or a download client's seeding folder.

Read-only has no override. To fix a folder's IDs on a read-only root, turn read-only off first. That replaces today's "Rename anyway…" and its `force` flag.

Folder libraries keep their rule: their roots are always read-only (see `folder-libraries.md`).

## Layouts: the library's, or a folder's own

A library stores a layout template. It has two parts: the **top** (up to and including the series or movie folder) and the **file** part below it. Each folder takes each part from the library, or overrides it.

- **Inherit**: the root stores each part (`layout_top`, `layout_file`) only when it has its own; NULL means it uses the library's. A read-only root always stores both. The layout that applies is computed (`layout::inherit`), so a change to the library reaches its folders at once. No file is renamed until Organise is run.
- **Override** starts from the library's current value, and **Reset** goes back to it.
- **Read-only folders never inherit.** Their files can't follow a changed layout, and matching reads it. Making a folder read-only keeps the layout it had; made writable again, it follows the library wherever the two still agree.
- **Provider IDs** go in as tags: `[tmdbid-{tmdb}]`, `[tvdbid-{tvdb}]`, `[imdbid-{imdb}]`, also without the `id` and in braces (`{tmdb-{tmdb}}`). Only forms matching reads back are accepted. A title without that ID gets its folder without the tag, rather than none. Adding a folder suggests the tags more than half of its series or movie folders have.
- **Adding a folder:** the first writable one sets the library's layout. Later ones follow it in each part that's the same and override the rest.

## Where new items go

Each movie or TV library has a **"New items go to"** setting: a dropdown of its writable roots. It replaces "Make import target" on a root, and since it only lists writable roots, the old "a read-only root can't be the import target" rule can't come up.

An imported file goes to:

1. its series' stored folder (`series_location`), if that root is writable;
2. for a movie, the root of one of its present files, if that root is writable;
3. otherwise the library's new-items root. A series then gets a second location there, as it does today.

## Organise

A manual tool that brings files in line with the root's folder layout. It replaces the `managed` policy: any writable root can be organised, and nothing is organised until you run it.

- **Scope:** run it on a library, a root, or a single series or movie. The series and movie forms are the existing Organise action on the Manage panel.
- **Preview:** a before → after list, grouped by series or movie, with a checkbox on each change. Files already in place aren't listed. Skipped files say why: read-only root, destination taken, or the layout can't name the file (for example, an episode number is missing).
- **Series folders** are renamed too, as a whole, so everything in them comes along (`.nfo` files, artwork, unmatched videos). It's a change of its own with its own checkbox, applied after the files in it. A folder stays when its new name is taken, when another series has files in it, or when the layout has no provider ID and the folder's name does: the ID says which series it is. Nothing else renames a stored folder by the layout: imports and metadata changes never do.
- **Apply:** the page sends the ticked moves in batches of 100 (`POST /api/organize/apply`) and shows how far it is. It isn't a task: tasks recompute their work when they run and carry no choices, and Organise only renames within a root, which is quick. Each move is checked against its file as it is now (still at `from`, on a writable root, `to` inside the root and free), so a stale preview fails file by file rather than moving the wrong thing. File rows are updated in place, so links and watch history follow the files.
- **Also lives here:** moving a series to another root and fixing a folder's provider IDs, so the tool offers every disk change for a title in one place.

## Import

Two ways in, both matching the file, placing it as described above and linking it.

### The import tool (by hand)

Pick a folder the server can read, or a single video, outside every library folder, with the folder picker. Choosing it checks the folder straight away: there is no separate preview, the sheet below is the preview. (Sketches: the "Import and picker sketches" design canvas, "B1 simpler" for shows and "a folder of movies".)

**The sheet.** One row per file, grouped under the series or movie it belongs to. Nothing is collapsed; every file has its row.

- **Group line:** the title and year; whether it's new (added from the metadata provider when the import runs) or already in the library; how many files; the folder it goes to (`/mnt/big/TV/Starfall Brigade (2019)/`, "new folder" when it doesn't exist yet); a checkbox that selects every file of the group; **Change show…** (or movie).
- **Columns:** a checkbox, the file (its path below the chosen folder), **Type**, the episode (for a series), the episode's title, the size, and **Check**, which says what needs a look and is empty when nothing does. A movie folder has Quality in place of episode and title.
- **Type:** a dropdown. Episode or Movie; Part 1, Part 2… for a movie split over files (`CD1`, `CD2`), named `Film (2020) - part1.mkv` by the layout unless the name says its part already; an extra (Sample, Trailer, Featurette…, by its name or a folder such as `Featurettes/` or `Sample/`), which stays in its title's group, unticked and **left out**, since the library doesn't keep extras yet; changing its type puts it back. **Subtitle** rows sit right after the video they belong to (paired as a scan pairs them, `Subs/` folders included), with a language dropdown and **Forced**, read from the name; they're imported with their video, named after it (`Show - S01E02.en.forced.srt`). Subtitles that no video's name or folder claims are listed at the end and not imported.
- **Groups that aren't a title:** **Not recognised** (pick a series or movie for its files).
- **Filters:** All, Needs a look, Ready.
- **Selecting rows:** a bar above the sheet acts on the selected rows: **Move to show…** (or movie) and **Leave out**.
- **Import:** imports the ready rows that are checked (**Import 26 ready files**). Rows that need a look stay in the sheet, so everything good can go in first. The transfer (copy, hard link, move) and naming are one line above the sheet ("Hard link into TV Shows · change").

**What a file is.** Files are grouped by the title their path says (the file's name, or its folder's), so a season pack makes one group and one search. Each group is matched against the library first; one that isn't there is searched for at the metadata provider, and a confident result becomes the group's title, marked new. Its episodes and their titles come from the provider without adding anything: the series or movie is added to the library when the import runs, as a scan would. A group that isn't confident goes under Not recognised with the provider's closest results.

**Changing a title.** **Change show…** on a group, or **Move to show…** on selected rows, opens a search of the library and the provider together, and says how episodes are found: from file names (S01E01) or in file order from a given episode (not built yet: file names only). Shift-click selects a range of rows. The rows' episodes are worked out again for the new title, except rows whose episode was set by hand. Changing one row's episode only changes that row.

**Needs a look:** two files for the same episode (keep one, or both as versions); a file for an episode or movie that already has one (replace it: "Replaces your 720p file", or keep both); an episode the name doesn't say; a title the provider isn't sure of; a file that doesn't look finished; a file that can't be read.

**Copy, hardlink or move.** The default is **copy**, so the original is never touched (an import's source is always outside the library's folders). Hardlink is offered when the files are on the same filesystem as a writable folder of the library ("no extra space; the download client keeps seeding"); elsewhere it falls back to a copy. Move is always available. **Naming:** **Rename to the layout** (default) or **Keep original filenames**, as today's `adaptive` behaviour.

`POST /imports` keeps its current default of `hardlink` for API clients. The copy default above is chosen by the web UI, which always sends the mode.

Later, the inbox's files that need a person get the same sheet, in the review queue.

### Picking folders and files

One picker, a dialog, used wherever a folder or file on the server is chosen: adding a library folder, choosing an inbox, the import tool. A field shows what was picked; **Browse…** opens the dialog at it. At the top of the dialog is the full path, which can be typed in, and an Up button. On the left are places to start from: in a container, the folders mounted into it (with a note that the paths are the container's, not the computer's); otherwise the disks, home and `/`; then every library folder and inbox. Disks and volumes show their free space. On the right are the folder's subfolders (and videos, with their size, where a file can be picked), with library folders and inboxes marked and a warning inside one. The footer says what will be chosen, with the full path, and **Choose this folder** (or video), which fills the field and goes on: checking the folder, saving the inbox, listing the videos. (`GET /api/folders?path=&videos=`, `GET /api/folders/places`.)

### The inbox (dropped files)

A movie or TV library can have an **inbox folder**. Cabinet owns it: anything that lands there is imported into the library by the layout. The usual setup is pointing a download client's "move completed downloads to" folder at the inbox.

- The inbox must not be inside one of the library's roots, so scans never see it as library content.
- **Transfer:** a setting on the library, with the import tool's three choices and wording. **Hard link** (default) leaves the original in the inbox, so a client that seeds from it keeps working, and copies when the inbox is on another filesystem than the destination. **Copy** always copies. **Move** takes the file out of the inbox. The inbox panel says what the setting does, and lists the last imports with what was actually done to each (linked, copied or moved) and where it went.
- **Processed files:** every video the inbox has dealt with is a row in `inbox_file`: path, device, inode, size, mtime, and whether it was imported, ignored or needs a person. A file left behind (hard link or copy) is never imported twice, also when it's renamed or moved within the inbox (the same device and inode, size and mtime), and its row goes once the client deletes it.
- **What it imports alone:** a video it recognises as surely as a scan must to link a file without asking (the matcher's accept threshold), for episodes or a movie that have no file yet. It looks in the library first; a title that isn't there is searched for at the metadata provider, by the file's or its folder's name, and a confident result is added to the library first, as a scan would. A library setting, **Add new series** (or movies), on by default, turns that off: then only what's already in the library is imported alone.
- **The rest goes to the review queue**, as an inbox entry, with the reason: not recognised (with the provider's closest results, if any), unsure, no episode in the name, already has a file (an upgrade is a decision for a person: replace it or keep both), or failed the probe. Deciding imports it at once, with the library's transfer setting; **Ignore** marks it processed without importing it. The inbox panel shows how many wait there, linked to the queue.
- **Watching:** every minute, the server looks for finished videos it hasn't seen yet, and only then starts an `inbox` task, so a quiet inbox leaves no task history. "Look again now" runs one by hand, which also looks again at what waits in the review queue, in case the library has changed since. Filesystem notifications aren't used yet; they're unreliable on network shares anyway.

### Is it finished downloading?

There's no single convention for marking an unfinished file, and some clients (Deluge, and qBittorrent by default) give the file its final name and full size from the start. So the inbox, and the import tool when it lists a folder, use three checks:

1. **Skip known markers.** Suffixes `.part`, `.partial`, `.!qB`, `.!ut`, `.!bt`, `.crdownload`, `.tmp`; hidden files, which also covers rsync's `.name.XXXXXX`; anything with an `.aria2` file next to it; and folders named `_UNPACK_*` or `_FAILED_*` (SABnzbd, NZBGet).
2. **Settle time.** A file is taken only once its modification time is a while ago (2 minutes by default, `CABINET_IMPORT_SETTLE_SECONDS`). Pre-sized files still change their mtime as data is written, so this catches most of them; a stalled download can still get through.
3. **Probe before filing.** The inbox runs ffprobe first: a file shorter than half the matched items' runtime, or one ffprobe can't read, goes to the review queue rather than being filed. This catches a partial file that slipped past the first two checks. Without ffprobe on the server this check is skipped.

The setup instructions recommend letting the client hand files over when they're complete, since then everything in the inbox is finished. Asking download clients' APIs directly, as Sonarr and Radarr do, can come later.

## Changing over

Since nothing is published yet, the old fields were dropped rather than kept beside the new ones (migration `0041_roots.sql`, `media-states.md`):

- **Read-only** is `library_root.read_only`. The old `managed` and `adaptive` policies both became writable.
- **The managed/adaptive difference** moves from the root to the import request (Naming). An API import that doesn't say how to name files renames them to the layout.
- **Organise** stops checking for `managed`: it runs on any writable root.
- **"New items go to"** is `library.new_items_root_id`, a writable root of the library. Making the last writable root read-only clears it; with another writable root, choose that first.
- **New:** migration `0024_inbox.sql` adds the library's `inbox_path` and `inbox_file`, the videos an inbox has dealt with (path, device, inode, size, mtime, imported or needing attention, and why). `0046_inbox_review.sql` adds the library's `inbox_transfer` and `inbox_adds`, the `ignored` state, what an import did (`transfer`, `destination`), and what a waiting file is thought to be (`issue`, `item_id`, `items`, and `inbox_candidate` for the provider's results).
- **Fixing a folder's IDs** no longer takes `force`: the field is still accepted and ignored, and read-only roots are refused.

## Not decided yet

- Whether a library can have more than one inbox, for example one per download client.
- Whether the inbox should also take subtitles and other sidecars dropped on their own, or only those that come with a video.
