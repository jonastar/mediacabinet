# Changelog

Changes to the Android app (phone and TV) that matter to the people using it. Newest first. The
server and web UI have their own in `CHANGELOG.md`, and how versions and
releases work is in `docs/releasing.md`.

Keep entries brief: one line each, saying what changed for the user, not how.

## 2027.2.0 (unreleased)

## 2027.1.0 (2027-01-02)

- Needs version 2027.1.0 or later of the server, so update that too.
- Checks when it opens whether the app and the server still fit together, and says which one to update.
- Subtitles that are out of time can be moved earlier or later in the subtitles list, and it's remembered for that file.
- Signing in asks for your username, instead of your name.
- The audio and subtitles you pick are remembered for the library, or only for the show or movie if you tick that in the list.
- The quality you pick is remembered on this device, as the most to send for the next videos.
- Titles without any files yet are grey in the library.
- Each library's row on the home screen starts with what was added last.
- Pausing and playing show right away in what's playing now on the server.
- Fixed: DTS and TrueHD reach a TV or receiver that supports them, instead of always being converted to stereo.
- Surround sound that has to be converted stays 5.1 where the player takes Dolby Digital or Dolby Digital+, instead of becoming stereo.
- The audio menu has an audio quality: the original, 5.1 or stereo, for a slow connection.
- Fixed: seeking while the quality changes goes where you asked, and leaving before a video starts no longer leaves its stream open on the server.
- Fixed: signing in works when the server's address redirects to HTTPS, and a video still loading when you leave the app waits until you're back.
- Fixed: after Change server, the old sign-in is never sent to the new server.
- Fixed: leaving a video always saves where you were.
- Fixed: Try again after a video that couldn't start no longer loses your place.
- Keep watching has movies and videos you've started, along with shows.
- Coming back to the app updates what's showing, with what you've watched on other devices.
- An episode a tool is getting says "In progress" instead of "Downloading", unless the tool sends its own words.
- A movie a tool is getting says so on its page, with the progress, instead of "Not in library".
- What a tool failed to get says "Failed", without the long reason.
- Fixed: where you were stopped being saved after the device slept or the server restarted while you watched.
- Fixed: subtitles picked while the video is changing to another quality are kept.

## 2026.4.0 (2026-12-25)

- The Android TV app is on GitHub as an APK with each release, next to the phone app's.

## 2026.3.0 (2026-12-25)

- Never published; its changes are in 2026.4.0.

## 2026.2.0 (2026-12-25)

- Fixed: Settings closed the app when scrolled to Dolby Digital on devices that can pass it through.
- The audio chip says Stereo when surround sound is converted to stereo.
- When the server sends a stream the player can't read, the error screen offers to convert it instead.
- An app for Android TV: sign in with a code, browse with the remote, and watch with the same player as on Samsung and LG TVs.
- New player controls: play and the 10 second and chapter skips in the middle, chips for chapters, the next episode, quality, audio and subtitles that open their list, the next episode offered near the end, and new loading and error screens.
- Settings, in the Home menu in place of Forget playback problems: every format with what this phone plays, to turn off one that plays badly so the server converts it, try again one that didn't play, or convert surround sound to stereo.
- Movies and episodes have their own pages, with Play or Resume, Mark watched, and the cast.
- Search for shows, movies and episodes.
- Tapping a library's name on Home shows everything in it, and folder libraries can be browsed by folder.
- The series page has a button for the next episode, and a tick on each episode to mark it watched.
- Going back returns to the same place in a list.
- Home has a row for each library, named after it, instead of one for shows and one for movies.
- A download that failed shows as failed on the episode, in the warning colour.

## 2026.1.1 (2026-12-13)

- The app no longer crashes on opening when it isn't signed in yet.

## 2026.1.0 (2026-12-13)

- The first release.
- Preview frames while dragging the timeline.
- Leaving the app while a video plays keeps it playing in a small window, and headset and Bluetooth buttons play and pause it.
- Chapters in the player: marks on the timeline, the chapter playing next to the time, and previous and next chapter buttons.
- Each release is on GitHub as an APK, for installing without Google Play.
