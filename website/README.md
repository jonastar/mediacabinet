# Website

mediacabinet.tv: the pages in `public/`, plain HTML and CSS with no build step, and a small Rust server that serves them and takes feedback (`docs/feedback.md`). It's its own Cargo workspace, so run `cargo` from this folder.

- `index.html`: home page, with a "Try the demo" link to https://demo.mediacabinet.tv/?guest
- `feedback.html`, `feedback.js`: the feedback form. It works at `/feedback`, and the TV apps can link to it with details after a `#`.
- `privacy.html`, `terms.html`: one policy each, covering every app (server, web, Android, TV), the demo and the site. Store listings can link `https://mediacabinet.tv/privacy`.
- Icons and the lockup are copies from `docs/brand/`; copy them again if the brand changes.
- Keep the privacy policy in step with the code: if a server or app starts contacting a new service, add it there.

A new page works without `.html` once it's added to `PAGES` in `src/main.rs`.

## Running it

```sh
cargo run     # http://127.0.0.1:8080
cargo test
```

| Variable | Default | |
| --- | --- | --- |
| `FEEDBACK_REPO` | none | The private repository feedback is filed in, as `owner/name`. |
| `FEEDBACK_GITHUB_TOKEN` | none | A fine-grained token for only that repository, with only Issues: read and write. Without these two, feedback is kept in the database but nobody sees it. |
| `FEEDBACK_DB` | `feedback.db` | The feedback database; `/data/feedback.db` in the image. |
| `WEBSITE_IP_HEADER` | none | The header your proxy puts the visitor's address in, such as `X-Forwarded-For` (the last address in it counts). Set it behind a proxy, or everyone shares one limit. Leave it out otherwise, since visitors could make one up. |
| `WEBSITE_BIND` | `127.0.0.1:8080` | `0.0.0.0:8080` in the image. |
| `WEBSITE_DIR` | `public` | Where the pages are. |

The repository has to be private: nothing is sent to a public one. Fine-grained tokens expire. When this one does, the log says `GitHub answered 401`, and feedback waits in the database until there's a new one.

To delete someone's feedback, here and on GitHub:

```sh
media-cabinet-website forget <issue number>
```

GitHub only lets the repository's owner (or an organization's admins) delete issues. If it refuses, the thread is deleted here and the command says to delete the issue by hand.

## Docker

```sh
docker build -t mediacabinet-website website
docker run -d -p 8080:8080 -v mediacabinet-feedback:/data --env-file website.env mediacabinet-website
```

Keep `website.env`, with the variables above, out of the repository. The volume has the feedback, with email addresses, so back it up somewhere private. A folder used instead of a volume has to be writable by `nobody` (65534).
