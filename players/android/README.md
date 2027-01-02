# Android and Android TV

Kotlin, Compose (Compose for TV on TV) and Media3. See [`docs/clients.md`](../../docs/clients.md). This may be ready for 1.0, but 1.0 doesn't wait for it.

**Status:** the phone app connects, signs in (password, browser, guest), has Home, library, series, movie, episode and search screens, and plays with custom controls. It builds and its core is tested, and `LiveServerTest` has played plans from a real library (direct, and transcoded to HLS) with the token, but the app hasn't run on a device yet.

The TV app connects, pairs with a code (or as a guest), and has the sidebar, Home, library grids (folder libraries by folder), search, series and movie pages, Settings, and the player with remote seeking, chips and their lists, up next, and the loading and failure screens. It builds and passes lint, but hasn't run on a device yet either, so focus behaviour in particular is untested. Not yet: a QR code for pairing.

## Layout

One Gradle build:

- `core`: the API client, account and HTTP client, capabilities, the fallback rules, the playback session, and wording. Used by both apps.
  - `api/Models.kt` is generated from `web/src/api/openapi.json` by `scripts/generate-api-clients.mjs`, which `pnpm api:types` in `web/` runs. Don't edit it. Calls are written by hand in `api/Api.kt`, like `players/web/src/api.ts`.
  - `Tokens.kt` is generated from `design/tokens.json` (`pnpm tokens`).
  - `playback/`, `Labels.kt`, `TrackLabels.kt` and `Wording.kt` are ports of `web/src/core/` and `web/src/lib/wording.ts`, which stay the reference. Keep them in step; the unit tests repeat the web's cases.
- `phone`: phone and tablet screens.
- `tv`: Android TV screens with D-pad focus, following [`players/web/`](../web/). Compose without the `tv-material` library: `ui/Focus.kt` draws the focus effect and remembers where focus was on each screen, so Back lands on what was chosen. Same app ID, version and signing as the phone app; its Play version code ends in 1.

## Building

Needs JDK 17 or later and the Android SDK (`sdk.dir` in `local.properties`, which isn't committed). No Android Studio needed.

```sh
./gradlew :phone:assembleDebug      # phone/build/outputs/apk/debug/phone-debug.apk
./gradlew :tv:assembleDebug         # tv/build/outputs/apk/debug/tv-debug.apk
./gradlew :core:testDebugUnitTest   # the core's unit tests
./gradlew :phone:lintDebug :tv:lintDebug
```

### Release signing

A release build (`./gradlew :phone:assembleRelease :phone:bundleRelease`, and the same for `:tv`) is signed when `CABINET_KEYSTORE` points at a keystore, with `CABINET_KEYSTORE_PASSWORD`, `CABINET_KEY_ALIAS` and, if it differs from the keystore's, `CABINET_KEY_PASSWORD`. Without them it's unsigned. Make the keystore once, and keep it and its password safe: every update has to be signed with the same key.

```sh
keytool -genkeypair -v -keystore release.jks -alias media-cabinet -keyalg RSA -keysize 4096 -validity 10000
base64 -w0 release.jks   # for the ANDROID_KEYSTORE_BASE64 secret
```

`.github/workflows/release-android.yml` takes them from the repository secrets `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` and `ANDROID_KEY_PASSWORD`.

Google Play re-signs apps with its own key unless it's given yours. When setting up Play App Signing, give it this key, so the APKs on GitHub and the app from Play are signed the same way and update each other.

`LiveServerTest` decodes a real server's responses with the generated models, when pointed at one:

```sh
CABINET_TEST_SERVER=http://127.0.0.1:8420 CABINET_TEST_NAME=… CABINET_TEST_PASSWORD=… \
  ./gradlew :core:testDebugUnitTest --tests '*LiveServerTest'
```

## Running on a device

Over Wi-Fi, from the machine that builds:

1. On the phone, turn on Developer options, then **Wireless debugging**. Choose **Pair device with pairing code**, and run `adb pair <ip>:<port> <code>` with what it shows.
2. `adb connect <ip>:<port>`, with the address on the Wireless debugging screen (not the pairing one).
3. `./gradlew :phone:installDebug`, then open Media Cabinet.

An Android TV device works the same way, or with **Network debugging** and `adb connect <ip>:5555` on older ones such as the NVIDIA Shield:

1. Settings → Device Preferences → About, and select **Build** seven times. Then in Device Preferences → Developer options, turn on **Network debugging**.
2. `adb connect <ip>:5555`, and allow it on the TV.
3. `./gradlew :tv:installDebug`. Media Cabinet Dev shows in the TV's app row.

`scrcpy` shows the device's screen on a computer. The emulator needs KVM, so it doesn't run on a machine without it.

## Things to know

- **Streams:** Media3 fetches through the same OkHttp client as the API, so the bearer token goes with every request to the signed-in server, and only to it. Images use it too (Coil).
- **HLS sessions look live to Media3,** since the playlist grows as ffmpeg works. The session plays them from the start at normal speed, and uses the plan's `offset_seconds` for the timeline.
- **Failures:** a stream Media3 can't decode often plays on without its picture or sound, so the session treats an unsupported video or audio track as a failure and falls back, as well as errors and the no-picture watchdog.
- **Plain HTTP and own certificates:** both are allowed in the network security config, for servers on a home network or behind a private certificate authority.
- **System controls:** a Media3 media session (`SystemPlayer` in `core`, made in `PlayerScreen`) gives headsets, Bluetooth, the Assistant and the picture-in-picture window play, pause and seeking, which go through the playback session. Picture in picture starts when leaving the app while a video plays. There's no notification or lock-screen controls, which would need a `MediaSessionService` (`docs/clients.md`).
- **Subtitles:** drawn by the app from the server's WebVTT, like the TV app. Cues are timed as the file, so the session matches them against the file's time, moved by the viewer's offset (`docs/playback-preferences.md`).
- **Player layout:** design D (`docs/design-language.md`), by width: from 840 dp, as on tablets and Android TV's 960 dp, everything is in one row along the bottom; below it the transport moves to the middle of the picture, and below 720 dp the audio and subtitle chips show only their icons.
- **Playback settings** are per device, kept with the remembered failures by `Caps`, and applied to what every play request asks for.
- **Sizes:** Android TV lays out at 960×540 dp, so TV values in `docs/design-language.md` are halved here.
- **TV screens:** follow the layouts and focus behaviour of [`players/web/`](../web/), and use what Compose for TV does well on top.
- **One app ID:** phone and TV both use `tv.mediacabinet`. Google Play takes a separate build for its Android TV track.
- **Manrope** is bundled in `core` (`res/font/manrope.ttf`, the variable font), under the SIL Open Font License in `core/fonts-OFL.txt`.
- **Google Play:** new personal accounts need a closed test with 12 testers for 14 days before production, and TV apps are reviewed separately. Start finding testers early.
