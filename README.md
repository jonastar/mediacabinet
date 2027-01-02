<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/brand/lockup/media-cabinet-lockup-on-dark.svg">
    <img alt="Media Cabinet" src="docs/brand/lockup/media-cabinet-lockup-on-light.svg" width="420">
  </picture>
</p>

Media Cabinet is a self-hosted media server. It streams your media to any device, and keeps track of your whole collection: what you have, what's missing and what's coming out.

It's an alternative to Plex, Emby and Jellyfin, with the goal of being the central database for your content. It can already organise your files and track releases, though both are still being worked on. Requesting new content is planned.

![The home page, with episodes to continue and recently added shows](docs/images/home.jpg)

> [!NOTE]
> Media Cabinet is in early development. The server and web UI cover everyday use, but the phone and TV apps have had little testing on real devices. The API and apps may still change in ways that need you to update both. Keep whatever you use today until you've tried it.

## Features

- Recognises movies and shows from messy file names, and asks when it isn't sure
- Never renames or moves your files unless you ask it to
- Shows missing episodes and what's airing soon
- Supports different episode orders, and several versions of the same movie
- Plays the original file when your device can, and converts it when it can't, with GPU support
- Remembers where you were, on every device
- Separate accounts, with optional sign-in through Authentik, Google, GitHub and others
- Works with Sonarr and Radarr, and has webhooks and an API

## Status

|                            | Status                                          | Get it                                                                                           |
| -------------------------- | ----------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| **Server**                 | In testing                                      | [Docker or a download](#install)                                                                 |
| **Web UI**                 | In testing                                      | Comes with the server                                                                            |
| **Android phone**          | Early (message me for closed testing invite)    | [APK](https://github.com/mediacabinet/mediacabinet/releases?q=android)                               |
| **Android TV**             | Early (message me for closed testing invite)    | [APK](https://github.com/mediacabinet/mediacabinet/releases?q=android)                               |
| **LG TV** (webOS)          | Early, not yet tried on a real TV               | [Package](https://github.com/mediacabinet/mediacabinet/releases?q=webos), for a TV in Developer Mode |
| **Samsung TV** (Tizen)     | Not released, not yet tried on a real TV        | [Build it yourself](players/tizen/README.md)                                                     |
| **iPhone, iPad, Apple TV** | Planned (need to buy an apple device for xcode) |                                                                                                  |

None of the apps are in an app store yet. On a TV without an app, open `http://your-server:8420/tv-mode/` in its browser.

**Not there yet:**

- Limiting which libraries a person can see: everyone with an account sees all of them
- Skipping intros
- Downloading subtitles
- Importing watch history from Plex or Jellyfin
- Casting
- Music and live TV

The [roadmap](docs/roadmap.md) has the rest.

## Install

### Docker

You need Docker with Compose. The image is for x86-64 and ARM64, and includes ffmpeg.

1. Save [`compose.yaml`](compose.yaml) in a new folder.
2. In it, change `/path/to/media` to where your videos are.
3. Start it:

   ```sh
   docker compose up -d
   ```

4. Open `http://localhost:8420`, or your server's address with port 8420, and create the admin account. A short setup then adds your libraries. Your videos are under `/media`.

`compose.yaml` also starts an updater, which installs new versions from Manage → General. It needs access to Docker. If you'd rather not give it that, the file says what to remove.

To use a GPU for converting video, see [hardware encoding in Docker](docs/configuration.md#hardware-encoding-in-docker).

### Linux, macOS and Windows

1. Download the archive for your system from the newest server release on the [releases page](https://github.com/mediacabinet/mediacabinet/releases?q=server), and unpack it. It includes ffmpeg.
2. On a Mac, run `xattr -dr com.apple.quarantine .` in the unpacked folder once, because the download isn't notarized by Apple.
3. Run `media-cabinet` from that folder. It keeps its database in a `data` folder where you start it.
4. Open `http://localhost:8420` and create the admin account.

### Phone and TV

On Android and Android TV, install the APK from the newest Android release: `phone` for phones and tablets, `tv` for TVs. Enter your server's address in the app, then sign in. TVs show a code to approve in the web UI.

For LG and Samsung, see their guides: [LG](players/webos/README.md), [Samsung](players/tizen/README.md).

### Away from home

Use a VPN such as Tailscale or WireGuard, or your own reverse proxy with HTTPS. See [remote access](docs/configuration.md#remote-access).

## Help

Something wrong, or missing? [Open an issue](https://github.com/mediacabinet/mediacabinet/issues).

- [Configuration](docs/configuration.md): every setting, GPUs, backups and remote access
- [Sign-in with other accounts](docs/sign-in.md)
- [Updates](docs/updates.md)
- [What's new](CHANGELOG.md) in the server and web UI

## Development

Rust on the server, React on the web, Kotlin on Android. [docs/development.md](docs/development.md) has how to build and run it, and the designs are in [`docs/`](docs/).

## Licence

[MIT](LICENSE). The bundled ffmpeg is [jellyfin-ffmpeg](https://github.com/jellyfin/jellyfin-ffmpeg), under the GPL. The licences of everything else inside are in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).

Movie and show details come from TMDB. This product uses the TMDB API but is not endorsed or certified by TMDB.
