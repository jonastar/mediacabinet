# Schema refactor: watch position per file, one review queue

Two changes to how the schema is built, agreed Dec 20, 2026. Both break the API, so they go before the test release, like part A of `media-states.md`. Status: designed, not built.

1. **Watch position per file.** The resume position records which file it's in, so another edition or the other part of a movie doesn't start at the wrong place, and a two-part movie isn't marked played after part 1.
2. **One review queue.** What waits to be identified (a library file, a library folder, an inbox file) is one table, and what it might be is another. This replaces `match_candidate`, the waiting half of `inbox_file`, `inbox_candidate` and `link_rejection`.

Kept as it is, on purpose: an item belongs to one library (`item.library_id`, migration 0007). The same title in two libraries stays two items, because visibility will be decided per library. Both changes keep the composite same-library keys.

## 1. Watch position per file

### Today

- `user_item_state` holds one `position_seconds` per user and item, and `play_session` has no file.
- An item's files are its versions (`playback::versions`): 4K and 1080p copies, editions (`file_link.edition`), and the parts of a multi-part movie (`file_link.part`). The parts are listed as versions too, sorted by height and size.
- A play request with no `file_id` plays the first version, and starts at the saved position whatever file that is (`choose` in `api/playback.rs`).
- Progress reports go through the session (`PUT /sessions/{id}/progress`), which knows its file, but `watch::report_progress` gets only the item. Played means 90% of the reported duration. Without a duration it uses the longest present file of the item (`file_duration` in `watch.rs`).

So:

- Stop the extended cut at 2:30, and the theatrical cut starts at 2:30 next time, or past its end.
- Stop part 2 at 0:20, and next time the first version (which may be part 1) starts at 0:20.
- Finishing part 1 marks the whole movie played.
- Players draw progress bars as position ÷ runtime (`progress(runtime, position, played)` in the players' Browse screens), which is wrong once the position is inside part 2.

### The model

Same timeline: two files of one item share a timeline when their `file_link` has the same `edition` and `part`. A 4K and a 1080p copy of the same cut do; an extended and a theatrical cut don't; part 1 and part 2 don't.

- `user_item_state` keeps `played`, `play_count`, `last_played_at` and `position_seconds`, and gains `resume_file_id` (references `media_file`, `ON DELETE SET NULL`): the file the position is in. Null means not known (rows from before this change, or the file has gone). The position is then treated as it is today.
- `play_session` gains `file_id` (`ON DELETE SET NULL`), for history and stats.

### Behaviour

- **Saving progress.** The session passes its file to `report_progress`. The position and `resume_file_id` are saved together. Without a reported duration, the played check uses that file's duration, not the longest file's.
- **Played.** A file that isn't a part, or the last part, at 90% marks the item played and clears the resume position, as today. An earlier part at 90% moves the resume point to the start of the next part instead (the next `part` number with the same edition).
- **Which file plays.** A play request without `file_id` plays the resume file if it's still present. If it's gone, it plays the best version on the same timeline, and only then the first version.
- **Where it starts.** With no `start_seconds`, the saved position is used only when the file being played is on the resume file's timeline. Otherwise it starts at 0. `start_seconds` still wins.
- **Marking played or unplayed** (`/items/{id}/played`) clears `resume_file_id` along with the position.

### API

- `ItemWatch` gains `resume_file_id` and `progress`: 0 to 1 across the whole item. For a part, that's the earlier parts' durations plus the position, over the total of all parts on that edition. Otherwise it's position ÷ the resume file's duration.
- Players draw bars from `progress` instead of working it out from the runtime. That's a change in every app: web, `players/web` and Android (through `pnpm api:types`).
- Players can keep sending play requests without `file_id`. The server picks the resume file.

### Not decided yet

- Should the player offer "start from the beginning or resume in the other cut" when someone picks another edition with a saved position, or start at 0 without asking?
- Should playing past the end of a part go on to the next part on its own? That's a player feature, not a schema one. This design only makes the next part the resume point.

## 2. One review queue

### Today

Four tables handle "this needs identifying", each in its own way:

| Table | What waits | Candidates | How "no" is remembered |
|---|---|---|---|
| `match_candidate`, folder rows | a series or movie folder found by a scan | one row per provider result, up to 3 | rejected rows stay; the matcher won't propose a folder that has any row that isn't accepted (`matcher/mod.rs`) |
| `match_candidate`, file rows | a library file the matcher wasn't sure of | one row per item | rejected rows stay; `queue_file` skips items that already have a row |
| (none) | a present library file with no link and no candidate | none | derived in `review::queue` as "unmatched" |
| `inbox_file` + `inbox_candidate` | a file in an inbox the inbox wouldn't import | the guessed series or movie in `item_id`, its episodes as a JSON list in `items`, provider results in `inbox_candidate` | `state = 'ignored'` |
| `link_rejection` | nothing: a link someone removed | none | the row itself |

So the review queue (`ReviewQueue`) is four lists built four ways, and `accept`, `reject`, `import_inbox_file` and `ignore_inbox_file` are separate paths. A multi-episode file gets one candidate per episode, and accepting one rejects the file's others (`decide` in `review.rs`).

### The model

```
review_subject  id, library_id, kind (file | folder | inbox),
                file_id | (root_id, folder_path) | inbox_file_id,
                issue, reason, state (pending | decided), created_at, decided_at
review_candidate  id, subject_id, library_id, target (item | provider),
                  provider, provider_value, provider_title, provider_overview,
                  part, confidence, source, reason, state (pending | accepted | rejected), decided_at
review_candidate_item  candidate_id, item_id, library_id, position
```

- **`review_subject`** is something waiting to be identified, in one library. A CHECK allows exactly one shape per `kind`, as `match_candidate` does today. A subject is unique per file, per root and folder, and per inbox file. `issue` takes the inbox's codes (`unknown`, `unsure`, `episode`, `has_file`, `unreadable`, `short`, `failed`), so library and inbox subjects say why they wait the same way.
- **`review_candidate`** is one thing the subject might be. It's either items already in the library, listed in `review_candidate_item`, or a provider title not yet imported. A multi-episode file is one candidate with several items, so accepting it links them all.
- **Composite keys** stay. `(file_id, library_id)`, `(root_id, library_id)` and `(item_id, library_id)` reference their tables, so a candidate can only point into the subject's library.
- **`inbox_file`** stays as the inbox's memory of what it has dealt with, by path and identity, so nothing is imported twice. It loses `issue`, `reason`, `item_id` and `items`, which move to the subject and its candidates. `state` becomes `imported`, `waiting` or `ignored`.

### Behaviour

- **Proposing.** The matcher and the inbox create a subject (or reuse its pending one) and add candidates. The same subject and target are never proposed twice: an existing candidate is updated while pending, and left alone once decided.
- **Accepting** a candidate does what it does today. It links the file to its items, imports and stores a folder, or imports an inbox file. It rejects the subject's other candidates and marks the subject decided.
- **Rejecting** a candidate leaves the subject pending if it has others. **Dismissing** a subject (ignore a file or folder, ignore an inbox file) rejects every candidate it has.
- **Removing a link by hand** adds a rejected candidate for that item on the file's subject, creating the subject as decided if there isn't one. `is_rejected` becomes "a rejected candidate for this file and item", and `link_rejection` goes. Linking the file to that item by hand deletes the rejected candidate, as it deletes the `link_rejection` row today.
- **Unmatched library files** stay derived: present, not linked, no pending subject. Storing them would be derived state (see `CLAUDE.md`). Inbox files with nothing found are stored, as today, because they aren't `media_file` rows.
- Events stay as they are: `match.needs_review` when candidates are added, and `link.created` and `link.removed` when a decision changes links.

### API

- `GET /review` returns one list of subjects. Each has its kind, its kind's details (path pieces, hints, parsed name, the inbox's transfer mode) and its candidates. The web groups them as today.
- `POST /review/candidates/{id}/accept` and `/reject` work for every kind. `import_inbox_file` and `ignore_inbox_file` become accept and `POST /review/subjects/{id}/dismiss`. Linking by hand, unlinking, editions, ignoring folders and search stay.
- The web review pages change (`pages/review/`: `FileMatch`, `GroupDetail`, `InboxDetail`, `Detail`, `parts`). The import tool's sheet (`pages/libraries/ImportPage.tsx`, `imports.rs`) stores nothing and stays as it is. The players don't use review.

### Not decided yet

- Should decided subjects be cleared after a while? Rejected candidates are what stop the matcher asking again, so only subjects whose file or folder has gone could go.
- Unrelated to this design: B1 in `media-states.md` adds rejected *files* (a bad copy to replace). That's a mark on `media_file`, not a review decision, and the two shouldn't share a word in the UI.

## Plan

Each step is one commit with its own migration, converting existing databases. Each changes the server, web, `pnpm api:types` (Android models) and the players together, and follows the checklist in `media-states.md` (Plan → Every step): tests first, the migration run on a copy of a real database, every test suite, a look in the UI.

- [ ] **R1. Watch position per file.** Migration: `user_item_state.resume_file_id`, `play_session.file_id`. `watch.rs` (saving, played, duration), `sessions.rs` (pass the file with the report), `choose` in `api/playback.rs`, `ItemWatch.progress`. Progress bars in web, `players/web` and Android. Tests: an edition switch starts at 0, part 1 finished resumes at part 2, played only after the last part, a 4K/1080p switch keeps the position.
- [ ] **R2. Review subjects for library files and folders.** Migration: `review_subject`, `review_candidate`, `review_candidate_item`, filled from `match_candidate` (pending and decided rows, grouped by file or by root and folder) and from `link_rejection` (decided subjects with a rejected candidate). Then drop both. `matcher/mod.rs`, `matcher/review.rs`, `organize.rs`, `library.rs`, `catalog/mod.rs`, `api/review.rs`, the web review pages.
- [ ] **R3. Inbox files in the same queue.** Migration: subjects and candidates from `inbox_file` rows waiting for attention (their `item_id`, `items` and `inbox_candidate` rows), `inbox_file` rebuilt without the moved columns, `inbox_candidate` dropped. `inbox.rs`, `api/review.rs`, `InboxDetail`.

R1 is independent and can go first. R2 comes before R3, so the inbox moves into a queue that already works.
