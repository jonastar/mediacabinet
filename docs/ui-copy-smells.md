# UI copy smells

An audit of UI text that adds nothing: helper text, subtitles, tooltips and badges that repeat the label, tell you how to use the control you're looking at, or pad a useful sentence. Two examples from the player's settings menu:

- **Playback info**, with "Codecs, bitrate, buffer, dropped frames (i)" underneath. The label already says that.
- **Keyboard shortcuts**, with "Press ? to open them while watching" underneath. The row already opens them.

The rule going forward: no helper text by default. Add one only when it says something the label can't, such as a consequence, a non-obvious behaviour, or where something lives.

Audited 2026-12-07: everything in `web/src`, `players/web/src`, `players/android` and the backend strings shown in Manage. Line numbers are from that date. Items marked *(borderline)* are judgement calls. Tick items off as they're fixed; the rest were fixed on 2026-12-08, leaning on removal.

## Patterns that repeat

- **Page subtitles that restate the page title.** Manage has the most: "Settings for the whole server.", "Connections to other tools.", "What people asked for.", "Converting files the player can't play as they are."
- **A hint next to a button that describes the button.** "See where each file goes before anything is written." beside *Preview*; "Untick anything you want to leave where it is."; "Stop ignoring one to match it again."
- **A description followed by a pill or badge that says the same thing.** "Never renamed" pill + "Never renamed." text; "Queued" badge + "Waiting for its turn"; "Read-only · never renamed".
- **"Not built yet" said twice.** The badge plus `title="Not built yet"` on the same control. Keep one.
- **Facts cards that repeat the meta line.** Movie, episode and series pages show aired, runtime, network and status both under the title and in the facts.
- **Badges on every row.** "Ready" on every playable episode and "Watched" next to the watched toggle. A badge should mark the exceptions.
- **Chatty links and openers.** "See how it's going", "Almost there", "Not what you're looking for?", "No plugins needed.", "to get started".

## Player and shared components

- [x] [SettingsMenu.tsx:57](../web/src/pages/player/SettingsMenu.tsx#L57): Playback info: "Codecs, bitrate, buffer, dropped frames (i)" → remove
- [x] [SettingsMenu.tsx:64](../web/src/pages/player/SettingsMenu.tsx#L64): Keyboard shortcuts: "Press ? to open them while watching" → remove
- [ ] [SettingsMenu.tsx:75](../web/src/pages/player/SettingsMenu.tsx#L75): "Report a playback problem" → "Report a problem", to match the detail pages; the dialog covers more than playback *(borderline)*
- [x] [SettingsMenu.tsx:40](../web/src/pages/player/SettingsMenu.tsx#L40): Skip intros: `title="Not built yet"` and a "Not built yet" badge → keep one
- [x] [RememberForShow.tsx:13](../web/src/pages/player/RememberForShow.tsx#L13): same double "Not built yet" → keep one
- [ ] [QualityMenu.tsx:113](../web/src/pages/player/QualityMenu.tsx#L113): "Converted by the server" under every non-original option → remove, or show a bitrate or size *(borderline)*
- [ ] [QualityMenu.tsx:130](../web/src/pages/player/QualityMenu.tsx#L130): "Your browser plays the file as it is" under "Direct play" → remove, or show the original's details *(borderline)*
- [x] [EpisodeDrawer.tsx:114](../web/src/pages/player/EpisodeDrawer.tsx#L114): "NOW" badge on a row that already says "Playing · N min left" and is highlighted → remove the badge
- [ ] [EpisodeDrawer.tsx:71](../web/src/pages/player/EpisodeDrawer.tsx#L71): series title under "Episodes", already in the player's top bar → remove *(borderline)*
- [x] [UserMenu.tsx:16](../web/src/components/UserMenu.tsx#L16): role line "Account" for regular users, above a menu item also called "Account" → show only "Admin"; no line otherwise
- [ ] [UserMenu.tsx:16](../web/src/components/UserMenu.tsx#L16): "Trying it out" for guests, under a name that already says Guest → remove *(borderline)*
- [ ] [UserMenu.tsx:135](../web/src/components/UserMenu.tsx#L135): TV mode title "Browse and watch with a remote or arrow keys" → remove, or "For remotes and arrow keys" *(borderline)*
- [ ] [TopBar.tsx:82](../web/src/components/TopBar.tsx#L82): placeholder "Search shows, movies and episodes" → "Search" *(borderline)*
- [x] [TopBar.tsx:42](../web/src/components/TopBar.tsx#L42): Cast title "Casting isn't ready yet" → "Not built yet", the project's wording
- [ ] [EditModeToggle.tsx:19](../web/src/components/EditModeToggle.tsx#L19): "System states, files and settings that apply for everyone" → "Edit files and settings for everyone" *(borderline)*

## Home, search, calendar, wanted, activity

- [ ] [HomePage.tsx:102](../web/src/pages/HomePage.tsx#L102): "No shows yet. Add a library to get started." → drop "to get started"; say where to add one *(borderline)*
- [ ] [SearchPage.tsx:56](../web/src/pages/SearchPage.tsx#L56): "Not what you're looking for?" / "Ask for a title that isn't on this server. An admin decides." → just the *Request a title* button, plus "An admin decides." if anything *(borderline)*
- [x] [CalendarPage.tsx:161](../web/src/pages/CalendarPage.tsx#L161): "Times are yours; dates without a time come from the provider." → remove, or "Times are in your time zone."
- [x] [WantedPage.tsx:82](../web/src/pages/WantedPage.tsx#L82): "{n} monitored items not in the library, or below their quality cutoff · {k} in progress." → "{n} items · {k} in progress"; the filters already give the reasons
- [ ] [WantedPage.tsx:113](../web/src/pages/WantedPage.tsx#L113): "Nothing wanted. Monitor a series or movie to have its missing episodes show up here." → "Nothing wanted."; the advice is wrong under the Upgrades filter *(borderline)*
- [x] [ActivityPage.tsx:111](../web/src/pages/ActivityPage.tsx#L111): "New in the library, and what people watched." / "Sign-ins, settings and tasks." → remove; it narrates the filters and is wrong under some of them

## Series, movie and episode pages

- [x] [SeriesPage.tsx:50](../web/src/pages/SeriesPage.tsx#L50): order notes "Aired order. Seasons as broadcast.", "DVD order. Seasons as released on disc.", "{name}: a custom ordering." → remove; the selector above names the order. Keep the playlist note ("Up next follows it.")
- [ ] [SeriesPage.tsx:52](../web/src/pages/SeriesPage.tsx#L52): "Absolute order. One continuous numbering." / "Story order. Episodes in the order events happen." → drop the repeated name *(borderline)*
- [x] [SeriesPage.tsx:296](../web/src/pages/SeriesPage.tsx#L296): facts Network, Status and Next episode, already in the meta line and the Next episode card; the network shows three times → drop the duplicates
- [x] [EpisodeTable.tsx:238](../web/src/pages/series/EpisodeTable.tsx#L238): "Refresh metadata" bulk button that is always disabled, with a title pointing to the real one → remove the button
- [x] [Episodes.tsx:441](../web/src/pages/series/Episodes.tsx#L441): "Watched" badge next to the watched toggle → no badge where the toggle shows
- [ ] [Episodes.tsx:441](../web/src/pages/series/Episodes.tsx#L441) / [wording.ts](../web/src/lib/wording.ts) / [Wording.kt:42](../players/android/core/src/main/kotlin/tv/mediacabinet/core/Wording.kt#L42): "Ready" badge on every playable episode → badge only the exceptions (Up next, File offline, Airs…) *(borderline)*
- [ ] [PlaylistEditor.tsx:497](../web/src/pages/series/PlaylistEditor.tsx#L497): "Separate tags with commas. New episodes join by themselves." → "New episodes join by themselves." *(borderline)*
- [ ] [MoviePage.tsx:273](../web/src/pages/MoviePage.tsx#L273): version picker in both the split-button menu and the Versions section → keep one *(borderline, may be by design)*
- [ ] [MoviePage.tsx:118](../web/src/pages/MoviePage.tsx#L118): folder video facts "File" and "Size", next to the File section that shows both → drop Size *(borderline)*
- [x] [EpisodePage.tsx:150](../web/src/pages/EpisodePage.tsx#L150): facts "Aired" and "Runtime", same as the meta line under the title → remove one of them
- [x] [EpisodePage.tsx:162](../web/src/pages/EpisodePage.tsx#L162): Manage facts "Status", same as the eyebrow badge → remove
- [ ] [EpisodePage.tsx:164](../web/src/pages/EpisodePage.tsx#L164): facts "Matched by" and "File", repeated in the tech line and the Inspector → remove one *(borderline)*
- [ ] [EpisodePage.tsx:278](../web/src/pages/EpisodePage.tsx#L278): "Linked" tile, same count as the "Links ({n})" heading → remove one *(borderline)*

## Sign-in, setup, pairing, account

- [x] [AuthPage.tsx:210](../web/src/pages/AuthPage.tsx#L210): "Look around without an account. What you watch is forgotten when you sign out." → keep only the second sentence
- [ ] [AuthPage.tsx:156](../web/src/pages/AuthPage.tsx#L156): "You'll be the admin. You can add accounts for everyone else afterwards." → "You'll be the admin." *(borderline)*
- [ ] [AuthPage.tsx:335](../web/src/pages/AuthPage.tsx#L335): "Almost there, {name}" → "Waiting for an admin" *(borderline)*
- [x] [OnboardPage.tsx:40](../web/src/pages/OnboardPage.tsx#L40): TV shows: "Series with seasons and episodes, matched to TMDB." → "Matched to TMDB."
- [x] [OnboardPage.tsx:331](../web/src/pages/OnboardPage.tsx#L331): "Both are optional. Leave them as they are if you're not sure; you can set them any time in Manage → General." → "You can change these later in Manage → General."; the fields already say Optional
- [x] [OnboardPage.tsx:491](../web/src/pages/OnboardPage.tsx#L491): "Your libraries are scanning in the background. Titles appear… so it may look sparse for the first few minutes." → "Titles appear on the home page as they're found."
- [x] [OnboardPage.tsx:493](../web/src/pages/OnboardPage.tsx#L493): "Your libraries are scanned and ready to browse." → remove; each scan line already says so
- [x] [OnboardPage.tsx:510](../web/src/pages/OnboardPage.tsx#L510): "Libraries and folders, users, transcoding, tasks and the server's own settings. Only admins see it…" → keep only where to find it
- [ ] [OnboardPage.tsx:514](../web/src/pages/OnboardPage.tsx#L514): decorative "Manage" chip beside the heading "…in Manage" → remove *(borderline)*
- [ ] [OnboardPage.tsx:317](../web/src/pages/OnboardPage.tsx#L317): "You add its folders next." → remove *(borderline)*
- [ ] [PairPage.tsx:75](../web/src/pages/PairPage.tsx#L75): "For a TV or an app showing a code." → remove *(borderline)*
- [ ] [PairPage.tsx:111](../web/src/pages/PairPage.tsx#L111): "You can sign it out in Account." → remove *(borderline)*
- [x] [AccountPage.tsx:139](../web/src/pages/AccountPage.tsx#L139): "{Admin|Viewer}. Your watch history and playlists are your own." → just the role
- [x] [AccountPage.tsx:205](../web/src/pages/AccountPage.tsx#L205): "Link an account you have elsewhere to sign in with it." → remove
- [x] [AccountPage.tsx:309](../web/src/pages/AccountPage.tsx#L309): "TVs and apps signed in to your account." → remove; keep "If one is showing a code, enter it here."
- [x] [AccountPage.tsx:341](../web/src/pages/AccountPage.tsx#L341): "Titles you've asked for and where they've got to will be listed here. Requests aren't built yet." → "Not built yet."
- [x] [AccountPage.tsx:53](../web/src/pages/AccountPage.tsx#L53): guest Sign out: "Ends this guest visit. Signing in again starts afresh." → remove
- [ ] [AccountPage.tsx:40](../web/src/pages/AccountPage.tsx#L40): guest subtitle listing everything that counts as yours → "You're a guest. What you watch is hidden from other guests and forgotten when you sign out." *(borderline)*
- [ ] [AccountPage.tsx:269](../web/src/pages/AccountPage.tsx#L269): "You sign in with another account. A password lets you sign in without it too." → "Set one to sign in without your linked account." *(borderline)*
- [ ] [AccountPage.tsx:348](../web/src/pages/AccountPage.tsx#L348): Privacy: four sentences about Incognito → "Incognito, in the menu under your name, hides what you watch from other users (not admins) from now on." *(borderline)*
- [ ] [AccountPage.tsx:225](../web/src/pages/AccountPage.tsx#L225): "Not linked" beside a Link button → remove *(borderline)*

## Libraries

- [x] [roots.ts:10](../web/src/pages/libraries/roots.ts#L10): Writable: "Turn on library organisation for this folder (recommended)." → "Organise may rename and move files here. Recommended."
- [x] [roots.ts:15](../web/src/pages/libraries/roots.ts#L15): Read-only: "Turn off library organisation for this folder. Media Cabinet never writes here." → "Media Cabinet never writes here."
- [ ] [AddFolder.tsx:296](../web/src/pages/libraries/AddFolder.tsx#L296): "Disables features that would write to this folder, as a safeguard. In most cases this can be left off." → "Media Cabinet never writes to it." *(borderline)*
- [x] [FolderLayout.tsx:91](../web/src/pages/libraries/FolderLayout.tsx#L91): label "Inside each {item} folder: how Organise and renaming imports name files" → "File names inside each {item} folder"
- [x] [FolderLayout.tsx:66](../web/src/pages/libraries/FolderLayout.tsx#L66): "…seasons and episodes are recognised…" also shows for movie libraries → TV only *(not filler; wrong for movies)*
- [ ] [GeneralTab.tsx:95](../web/src/pages/libraries/GeneralTab.tsx#L95): Delete title "Remove its folders first", same as the card text beside it → remove one *(borderline)*
- [ ] [GeneralTab.tsx:74](../web/src/pages/libraries/GeneralTab.tsx#L74): "Set when the library was made." → "Can't be changed." *(borderline)*
- [x] [ImportPage.tsx:444](../web/src/pages/libraries/ImportPage.tsx#L444): subtitle narrating the import workflow → remove
- [x] [ImportPage.tsx:392](../web/src/pages/libraries/ImportPage.tsx#L392): "See where each file goes before anything is written." beside *Preview* → remove
- [x] [ImportPage.tsx:391](../web/src/pages/libraries/ImportPage.tsx#L391): "Each file goes where it shows. Sidecars come along. Nothing is overwritten." → drop the first sentence
- [x] [ImportPage.tsx:64](../web/src/pages/libraries/ImportPage.tsx#L64): Copy: "The original stays where it is, untouched. Needs space for a second copy." → "Needs space for a second copy."
- [x] [ImportPage.tsx:74](../web/src/pages/libraries/ImportPage.tsx#L74): Move: "The original is moved into the library. A download client loses it." → "A download client loses it."
- [x] [ImportPage.tsx:82](../web/src/pages/libraries/ImportPage.tsx#L82): "Named and placed like the folder's layout says." → remove
- [ ] [ImportPage.tsx:210](../web/src/pages/libraries/ImportPage.tsx#L210): "Not recognised: choose what it is." beside *Choose…* → "Not recognised" *(borderline)*
- [x] [LibraryPage.tsx:74](../web/src/pages/libraries/LibraryPage.tsx#L74): Thumbnails: "…waiting while anyone is watching a converted stream…" → "Videos with no artwork show a frame from the video, made when they're scanned. Generate thumbnails retries ones that failed."
- [ ] [LibraryPage.tsx:161](../web/src/pages/libraries/LibraryPage.tsx#L161): Refresh metadata title "…Locked fields are kept." → "Fetches every title again now." *(borderline)*
- [ ] [LibraryPage.tsx:173](../web/src/pages/libraries/LibraryPage.tsx#L173): Generate thumbnails title, same as the card text → remove *(borderline)*
- [ ] [LibraryPage.tsx:219](../web/src/pages/libraries/LibraryPage.tsx#L219), [Overview.tsx:209](../web/src/pages/manage/Overview.tsx#L209), [NewItemsTab.tsx:181](../web/src/pages/libraries/NewItemsTab.tsx#L181): "See how it's going (in Tasks)" → "Open Tasks" *(borderline)*
- [x] [Naming.tsx:133](../web/src/pages/libraries/Naming.tsx#L133): "Never renamed" pill title "Read-only folders keep their names; sidecars go to the cache folder" → "Sidecars go to the cache folder"
- [x] [Naming.tsx:336](../web/src/pages/libraries/Naming.tsx#L336): "Choose per folder whether it follows the library layout. Nothing is renamed until you run Organise." → keep the second sentence
- [ ] [Naming.tsx:399](../web/src/pages/libraries/Naming.tsx#L399): "Saved. No file is renamed until you run Organise." → "Saved." *(borderline)*
- [ ] [Naming.tsx:302](../web/src/pages/libraries/Naming.tsx#L302): "Used by every folder in {name} unless that folder overrides it…" next to a "Used by X of N" pill → "Folders follow it unless they override it." *(borderline)*
- [ ] [Naming.tsx:350](../web/src/pages/libraries/Naming.tsx#L350): "Read-only" beside the "Never renamed" pill → drop one *(borderline)*
- [x] [RootRow.tsx:54](../web/src/pages/libraries/RootRow.tsx#L54): "Read-only · never renamed" → show the naming source only for writable folders
- [x] [RootSettings.tsx:113](../web/src/pages/libraries/RootSettings.tsx#L113): "Never renamed. This only says where each {series|movie} folder is." beside the "Never renamed" pill → "Only says where each {series|movie} folder is."
- [ ] [RootSettings.tsx:42](../web/src/pages/libraries/RootSettings.tsx#L42): "This folder has its own layout where it differs from {library}." beside the "Overridden" pill → remove *(borderline)*
- [ ] [RootSettings.tsx:210](../web/src/pages/libraries/RootSettings.tsx#L210): "…Nothing is organised automatically, only when you ask." → "Organise renames and moves files and adds sidecars, only when you run it." *(borderline)*
- [ ] [NewItemsTab.tsx:116](../web/src/pages/libraries/NewItemsTab.tsx#L116): inbox description: useful but long, ends "for you to look at" → trim *(borderline)*
- [ ] [NewLibrary.tsx:19](../web/src/pages/libraries/NewLibrary.tsx#L19): "A library holds one kind of media and can span several folders." → remove *(borderline)*
- [ ] [NewLibrary.tsx:67](../web/src/pages/libraries/NewLibrary.tsx#L67): plain folders note, three padded sentences → "For home videos and clips. Shown as they are on disk, each video named after its file. No metadata is fetched and nothing is changed." *(borderline)*
- [x] [OrganizePage.tsx:316](../web/src/pages/libraries/OrganizePage.tsx#L316): "…Untick anything you want to leave where it is…" → drop that sentence
- [x] [OrganizePage.tsx:228](../web/src/pages/libraries/OrganizePage.tsx#L228): "Each is marked below. Preview again to see what's left." beside *Preview again* → "Each is marked below."

## Review queue

- [ ] [ReviewPage.tsx:95](../web/src/pages/ReviewPage.tsx#L95): "Matches the matcher wasn't sure about. Nothing uncertain goes in until you decide." → "Uncertain matches wait here until you decide." *(borderline)*
- [ ] [ReviewPage.tsx:121](../web/src/pages/ReviewPage.tsx#L121): "Nothing to review. Every file is matched, ignored or waiting for a scan." → "Nothing to review." *(borderline)*
- [x] [Detail.tsx:315](../web/src/pages/review/Detail.tsx#L315): "The next one opens after you decide" → remove
- [x] [Detail.tsx:216](../web/src/pages/review/Detail.tsx#L216): "…Search for the {movie|series} below." above the search box → drop that sentence
- [ ] [Detail.tsx:214](../web/src/pages/review/Detail.tsx#L214): "…Choose the episode by hand, or ignore the file." → drop that sentence *(borderline)*
- [ ] [Detail.tsx:197](../web/src/pages/review/Detail.tsx#L197): "…Choose the {noun}, and its files are matched straight away…" → "…Its files are matched once you choose…" *(borderline)*
- [x] [GroupDetail.tsx:108](../web/src/pages/review/GroupDetail.tsx#L108): "{n} files of {title} need a decision. Tick the ones… Open a file for its details or another match." → "Accepted links are pinned and survive every rescan." (keep the "{left} have no candidate" sentence)
- [x] [Ignored.tsx:29](../web/src/pages/review/Ignored.tsx#L29): "…Stop ignoring one to match it again." → drop that sentence
- [ ] [ProviderLink.tsx:25](../web/src/pages/review/ProviderLink.tsx#L25): title "Open on TMDB" on a link reading "TMDB ↗" → remove *(borderline)*

## Manage

- [x] [GeneralPage.tsx:322](../web/src/pages/manage/GeneralPage.tsx#L322): subtitle "Settings for the whole server." → remove
- [x] [GeneralPage.tsx:77](../web/src/pages/manage/GeneralPage.tsx#L77): Server card "How this server introduces itself, and where the links it makes point." → remove
- [x] [GeneralPage.tsx:89](../web/src/pages/manage/GeneralPage.tsx#L89), [:107](../web/src/pages/manage/GeneralPage.tsx#L107): titles "Set by CABINET_…", already in the visible helper → remove the titles
- [ ] [GeneralPage.tsx:120](../web/src/pages/manage/GeneralPage.tsx#L120): Public address: "The address people reach this server at, such as https://media.example.com…" → drop the first sentence; keep what uses it and the blank behaviour *(borderline)*
- [ ] [GeneralPage.tsx:266](../web/src/pages/manage/GeneralPage.tsx#L266): Pages card "What everyone sees in the web app." → remove *(borderline)*
- [x] [GeneralPage.tsx:277](../web/src/pages/manage/GeneralPage.tsx#L277): "…Turn it off if nobody here follows shows as they air." → drop that sentence
- [x] [Updates.tsx:278](../web/src/pages/manage/Updates.tsx#L278): "New versions of Media Cabinet, and getting them." → remove
- [ ] [Updates.tsx:121](../web/src/pages/manage/Updates.tsx#L121): "Or let Media Cabinet update itself, by hand or on its own: add the updater, as the updates guide shows." → "Or add the updater to update from here (see the updates guide)." *(borderline)*
- [x] [TasksPage.tsx:317](../web/src/pages/manage/TasksPage.tsx#L317): "What runs on its own, and when it runs or checks next." → remove
- [ ] [TasksPage.tsx:186](../web/src/pages/manage/TasksPage.tsx#L186): "Runs that started together are one row. Open it to see each." → remove *(borderline)*
- [ ] [TasksPage.tsx:76](../web/src/pages/manage/TasksPage.tsx#L76): "Waiting for its turn" beside a "Queued" badge → remove *(borderline)*
- [x] [TranscodingPage.tsx:272](../web/src/pages/manage/TranscodingPage.tsx#L272): "Converting files the player can't play as they are." → remove
- [x] [TranscodingPage.tsx:99](../web/src/pages/manage/TranscodingPage.tsx#L99): "Picking one tests it before saving." above *Test and save* → remove that sentence
- [x] [TranscodingPage.tsx:40](../web/src/pages/manage/TranscodingPage.tsx#L40), [:56](../web/src/pages/manage/TranscodingPage.tsx#L56): titles repeating the visible "Set by…" / reason → remove the titles
- [x] [UsersPage.tsx:266](../web/src/pages/manage/UsersPage.tsx#L266): "Everyone gets their own watch history, resume points and playlists. Admins can also…" (the second sentence is repeated in the Add user dialog) → remove
- [ ] [UsersPage.tsx:281](../web/src/pages/manage/UsersPage.tsx#L281): "…you can make them an admin afterwards." → drop that clause *(borderline)*
- [x] [UsersPage.tsx:466](../web/src/pages/manage/UsersPage.tsx#L466): "Let people sign in with an account they already have." → keep only the `CABINET_OIDC_*` sentence
- [x] [IntegrationsPage.tsx:488](../web/src/pages/manage/IntegrationsPage.tsx#L488): "Connections to other tools." → remove
- [x] [IntegrationsPage.tsx:79](../web/src/pages/manage/IntegrationsPage.tsx#L79): "No plugins needed." → drop; start at "The lists tell them…"
- [x] [IntegrationsPage.tsx:109](../web/src/pages/manage/IntegrationsPage.tsx#L109): "…so you can copy and paste. Copy them now: it won't be shown again." → "The key is filled in below. Copy these now: it won't be shown again."
- [x] [IntegrationsPage.tsx:209](../web/src/pages/manage/IntegrationsPage.tsx#L209): "No keys yet. Each key gets a name, like "Sonarr", so you know what to revoke." → "No keys yet."
- [ ] [IntegrationsPage.tsx:84](../web/src/pages/manage/IntegrationsPage.tsx#L84): title "Goes by when a key named for Sonarr or Radarr was last used" → remove *(borderline)*
- [x] [ProviderTest.tsx:170](../web/src/pages/manage/ProviderTest.tsx#L170): "Check asks the provider about these settings…" → drop the first sentence
- [ ] [ProviderForm.tsx:749](../web/src/pages/manage/ProviderForm.tsx#L749): Groups claim "Where the provider lists someone's groups." → remove *(borderline)*
- [ ] [ProviderForm.tsx:482](../web/src/pages/manage/ProviderForm.tsx#L482), [:492](../web/src/pages/manage/ProviderForm.tsx#L492): "Where people are sent to sign in." / "Where Media Cabinet trades the code for a token." → remove *(borderline)*
- [x] [providerPresets.ts:393](../web/src/pages/manage/providerPresets.ts#L393): "Only for providers without OpenID Connect. It needs a few more details." → drop the second sentence
- [ ] [FlaggedPage.tsx:124](../web/src/pages/manage/FlaggedPage.tsx#L124): "Problems people reported while watching. Flags on the same title are grouped." → keep the second sentence *(borderline)*
- [ ] [FlaggedPage.tsx:26](../web/src/pages/manage/FlaggedPage.tsx#L26): "Same search as the review queue" → remove *(borderline)*
- [x] [RequestsPage.tsx:224](../web/src/pages/manage/RequestsPage.tsx#L224): "What people asked for." → drop; keep the sentence about approving
- [ ] [Overview.tsx:98](../web/src/pages/manage/Overview.tsx#L98), [:108](../web/src/pages/manage/Overview.tsx#L108): "Not found on the last scan" / "Monitored and not in the library" → remove *(borderline)*
- [x] [check.rs:254](../crates/core/src/sign_in/check.rs#L254): "The client ID and secret are right: the provider only objected to the made-up code it was sent to check them." → "The client ID and secret are right."
- [ ] [daemon.rs:196](../crates/updater/src/daemon.rs#L196), [:469](../crates/updater/src/daemon.rs#L469): "The container runs the tag {tag}, an exact version that never changes…" → "The container is pinned to {tag}…" *(borderline)*

## TV and Android players

- [x] [Diagnostics.tsx:52](../players/web/src/screens/Diagnostics.tsx#L52): "Press Back to return." → remove
- [ ] [Player.tsx:25](../players/web/src/screens/Player.tsx#L25), [:390](../players/web/src/screens/Player.tsx#L390): "Playing the file" label on every overlay → show only "Repackaging" and "Converting" *(borderline)*
- [ ] [TracksPanel.tsx:87](../players/web/src/screens/TracksPanel.tsx#L87): "Playing the file directly." → only for repackage and convert *(borderline)*
- [ ] [SignIn.kt:256](../players/android/phone/src/main/kotlin/tv/mediacabinet/phone/ui/SignIn.kt#L256): "For accounts that sign in with another service, or to avoid typing a password here." → drop "or to avoid…" *(borderline)*
- [ ] "Ready" badge in `Wording.kt`: see Series, movie and episode pages above

## Not checked

The Apple player (no UI strings yet), Tizen and webOS (they wrap `players/web`), and the generated `api/schema.d.ts` and Android `Models.kt` (these only got a grep).
