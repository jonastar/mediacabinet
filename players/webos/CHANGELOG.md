# Changelog

Changes to the LG TV app that matter to the people using it. Newest first. The
server and web UI have their own in `CHANGELOG.md`, and how versions and
releases work is in `docs/releasing.md`.

Keep entries brief: one line each, saying what changed for the user, not how.

## 2027.2.0 (unreleased)

## 2027.1.0 (2027-01-02)

- Needs version 2027.1.0 or later of the server, so update that too.
- Checks when it opens whether the app and the server still fit together, and says which one to update.
- Subtitles that are out of time can be moved earlier or later in the subtitles list, and it's remembered for that file.
- The audio and subtitles you pick are remembered for the library, or only for the show or movie if you tick that in the list.
- The quality you pick is remembered on this device, as the most to send for the next videos.
- Titles without any files yet are grey in the library.
- Each library's row on the home screen starts with what was added last.
- Pausing and playing show right away in what's playing now on the server.
- Surround sound that has to be converted stays 5.1 where the player takes Dolby Digital or Dolby Digital+, instead of becoming stereo.
- The audio menu has an audio quality: the original, 5.1 or stereo, for a slow connection.
- Fixed: seeking while the quality changes goes where you asked.
- Fixed: a film that runs for hours no longer stops when its access runs out.
- Change server signs this TV out, so it leaves Account → Devices.
- Fixed: leaving a video always saves where you were.
- Fixed: Try again after a video that couldn't start no longer loses your place.
- The audio chip says Stereo when surround sound is converted to stereo.
- An episode a tool is getting says "In progress" instead of "Downloading", unless the tool sends its own words.
- New player controls: play and the 10 second and chapter skips in the middle, chips for chapters, the next episode, quality, audio and subtitles that open their list above them, seeking that previews where it'll land before playing from there, and new loading, up next and error screens.
- Settings, in the sidebar, in place of About: Playback lists every format with what this TV plays, to turn off one that plays badly so the server converts it, try again one that didn't play, or convert surround sound to stereo; About this TV is the other section.
- Home has a row for each library, named after it, instead of one for shows and one for movies.
- A sidebar for search, Home and each library: press Left to open it.
- Search for shows, movies and episodes.
- Libraries open as a grid of posters, and folder libraries can be browsed by folder.
- Movies have their own page, with Play or Resume, Mark watched, and who made and stars in them.
- A show's page lists every episode, including ones not in the library yet, with a tick beside each to mark it watched.
- Rows slide smoothly as you move along them, and the pointer's arrows at their ends are bigger and easier to hit.
- Show and movie pages, and folders, say where they are at the top, such as the library a show is in: choose it to go there.
- About this TV has a Close button.
- Keep watching has movies and videos you've started, along with shows.
- Coming back to the app updates what's showing, with what you've watched on other devices.
- A movie a tool is getting says so on its page, with the progress, instead of "Not in library".
- What a tool failed to get says "Failed", without the long reason.
- Fixed: where you were stopped being saved after the TV slept or the server restarted while you watched.
- Fixed: subtitles picked while the video is changing to another quality are kept.
- Fixed: the next episode no longer starts after you go back from the end of one.

## 2026.1.0 (2026-12-13)

- The first release.
- Preview frames while skipping with left and right.
- Chapters in the player: marks on the timeline, the chapter playing next to the time, and previous and next chapter buttons.
- Each release is on GitHub as an `.ipk`, for installing on a TV in Developer Mode.
