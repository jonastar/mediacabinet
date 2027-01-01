# Watched folder

An example plugin for Media Cabinet, and a starting point for your own. It looks in a folder and imports the videos that match a wanted episode or movie. The protocol is described in [docs/plugins.md](../../docs/plugins.md).

Needs Node 22 or later, and nothing else.

1. In Manage → Integrations, add a plugin and copy its token.
2. Start it, with your server's address:

   ```sh
   CABINET_URL=http://localhost:8420 CABINET_PLUGIN_TOKEN=mcplugin_… node plugin.mjs
   ```

3. Back in Manage, press Set up and enter the folder. The plugin must see it at the same path as the server does.

It also answers the Find button in Manage: with the matching files in its folder, and with made-up results for trying it out, including season packs. Those pretend to download for ten seconds and then fail. Turn them off in the plugin's settings.

Files are matched by name, strictly: `Series Name S01E02.mkv` for an episode, `Movie Title (2008).mkv` for a movie. It only imports what's in Wanted and has no file yet, and leaves a file alone until it has been still for 10 seconds.
