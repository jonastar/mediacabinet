# Store listings

What each app store asks for, and where it comes from here. The text is in [`listing.md`](listing.md). The pictures are made by a script, so they're never out of date and nobody takes screenshots by hand:

```sh
scripts/store-assets.mjs              # builds the TV app and server first
scripts/store-assets.mjs --no-build   # uses what was last built
```

It writes everything to `store-assets/` (gitignored), sorted by store:

| File | For |
| --- | --- |
| `screenshots/tv/1-home.jpg` … `4-episodes.jpg` | Every TV store: 1920×1080 JPEG, under 500 KB for Samsung |
| `play/feature-graphic-1024x500.jpg` | Google Play feature graphic |
| `play/icon-512.png` | Google Play icon |
| `play/tv-banner-1280x720.jpg` | Google Play TV banner, for the Android TV app |
| `samsung/icon-1920x1080.png`, `samsung/icon-512x423.png` | Samsung's two app icons |
| `lg/icon-400.png` | LG Content Store icon |

## How the screenshots are made

They're of the real TV app (`players/web`), hosted by a throwaway server on port 8523, with its data in `data-test/store/`. Its library is `seed-demo`'s made-up shows. `scripts/store-art.mjs` draws their posters, backdrops and episode pictures and gives them overviews and genres, so no one's real artwork ends up in a listing. Playwright, from `web/`, drives the app with the arrow keys as a remote would.

- **Changing a show's look or text:** `SHOWS` in `store-art.mjs`.
- **Changing what's shown:** `screenshots()` in `store-assets.mjs`. Stores ask for screenshots of the app as it is, so these stay unedited; the stores allow made-up content.
- **Not covered yet:** the player, since the demo's files don't exist; Apple, which isn't built.

## Phone screenshots, by hand

The phone app isn't web, so take these on a phone, from the same demo:

```sh
CABINET_STORE_HOST=0.0.0.0 scripts/store-assets.mjs --no-build --serve
```

It makes everything as usual, then keeps the demo server running and prints its addresses and a sign-in. In the app, enter an address and sign in with the name and password it prints. Its password is printed in the terminal, and the server only has made-up shows, but only do this on a network you trust. Ctrl-C stops it.

Play won't take a screenshot whose long side is more than twice its short side, and most phones' screens are longer than that (1080×2400 is 2.2 times). Crop them to 9:16, such as 1080×1920.

The other graphics come from [`docs/brand/`](../brand/): the lockup, the mark and `app-icon-1024.png`.

## What each store asks for

From the pages linked, as of December 2026. Stores change their forms, so check against the live form when submitting, and correct this page.

### Google Play

- Name up to 30 characters, short description up to 80, full description up to 4,000.
- Icon 512×512 PNG. Play's form asks for a 32-bit PNG; Chromium writes ours without an alpha channel, since it has no transparent pixels. Not yet tried against the form.
- Feature graphic 1024×500, JPEG or 24-bit PNG without alpha ([Play Console Help](https://support.google.com/googleplay/android-developer/answer/9866151)).
- Phone screenshots: at least two, JPEG or 24-bit PNG, sides from 320 to 3,840 pixels, the long side no more than twice the short one.
- Android TV: a 1280×720 TV banner and at least one 1920×1080 TV screenshot. Only from third-party guides so far.
- Also needed before publishing: a privacy policy URL, the content rating questionnaire and the data safety form.

### Samsung (Seller Office)

- Two icons: 1920×1080, for TVs from 2016 on, and 512×423, for older ones ([Entering Application Information](https://developer.samsung.com/smarttv/develop/distribute/seller-office/applications/entering-application-information.html)).
- Four screenshots, JPEG, 1280×720 or 1920×1080, under 500 KB each ([Application Publication Process](https://developer.samsung.com/tv-seller-office/application-publication-process.html)).
- An App Description File that walks testers through the app (`listing.md`, "For reviewers").
- The title in `players/tizen/config.xml` has to match the title registered ([Launch Checklist](https://developer.samsung.com/tv-seller-office/checklists-for-distribution/launch-checklist.html)).

### LG (Seller Lounge)

LG's own requirements aren't public; these are from third-party guides and an old Seller Lounge guide, so check them when registering.

- Icon at least 400×400, square ([webOS TV forum](https://forum.webostv.developer.lge.com/t/error-related-to-icon-size-at-app-submission/4443)).
- Screenshots 1920×1080 or 1280×720 ([Seller Lounge guide v11.5](https://archive.org/stream/lg-seller-lounge-user-guide-en-v-11.5/LG%20Seller%20Lounge%20User%20Guide_EN_v11.5_djvu.txt)); other guides say 960×540 or 1280×720, one main and up to five more ([Brightcove](https://beacon-help.support.brightcove.com/publishing-apps/lg/submitting-to-lg.html)).
- No description limit found.

### Apple

Not started; the apps aren't built.
