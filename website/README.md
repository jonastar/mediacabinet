# Website

The static site for mediacabinet.tv: plain HTML and CSS, no build step.

- `index.html`: home page, with a "Try the demo" link to https://demo.mediacabinet.tv/?guest
- `privacy.html`, `terms.html`: one policy each, covering every app (server, web, Android, TV), the demo and the site. Store listings can link `https://mediacabinet.tv/privacy`.
- Icons and the lockup are copies from `docs/brand/`; copy them again if the brand changes.
- Keep the privacy policy in step with the code: if a server or app starts contacting a new service, add it there.

## Docker

nginx on port 8080. `/privacy` and `/terms` work without `.html`.

```sh
docker build -t mediacabinet-website website
docker run -d -p 8080:8080 mediacabinet-website
```

New files have to be added to the `COPY` line in the `Dockerfile`.
