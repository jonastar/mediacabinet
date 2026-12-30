# Possible LLM uses

Places where a language model could do better than the code we have. Nothing here
is built or decided; add an idea when one comes up. The roadmap has them under
"After v1".

For each: what it would do, what we do today and where that falls short, what the
model would be sent, and how its answer is checked.

## Ground rules (proposed)

- **Optional.** Everything works without a model, and the code we have stays the
  default.
- **It suggests, a person or the code decides.** An answer is checked by the same
  code as any other input, and is never applied unseen.
- **Clear about what leaves the server.** Paths and titles say what someone has.
  A local model should be possible, and a hosted one is only used when an admin
  has set it up.

## Suggesting a folder layout

- **What:** given a sample of a folder's paths, suggest its layout template,
  file names included.
- **Today:** `layout/propose.rs` works it out from the folder structure. It falls
  short on:
  - levels that aren't years or single characters: all are called `{genre}`, also
    `Kids` or `Anime`
  - file names: it always suggests `{filename}`
  - where ID tags go: always last, after the year
  - mixed folders: they get the majority's style
- **Sent:** a sample of relative paths, spread over the series or movies, and the
  tokens a template can use.
- **Checked:** `Template::parse` refuses an invalid template. Running it over all
  the paths shows how many it fits; use it only if it groups at least as many as
  `propose` does. The person adding the folder sees it and can change it.

## Breaking ties in matching

- **What:** choose between close candidates when a title is ambiguous, or say that
  none fits.
- **Today:** candidates within 0.1 of each other go to review (see "Same-named
  series" in `matching-quirks.md`).
- **Sent:** the folder and file names, and the candidates' titles, years and
  overviews.
- **Checked:** it can only pick from the candidates. Whether a pick is linked or
  only put first in review is open.
