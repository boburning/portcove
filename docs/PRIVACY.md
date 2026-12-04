# Privacy in Portcove

Portcove is a launcher that runs on your device. It has no analytics, does not
track what you play, does not create an ID for you or your computer, and never
uploads logs or crash reports on its own.

Portcove does go online to do its job: to get the game catalog and updates,
download games and mods, show artwork, and sign in to GitHub when you ask it
to. This page explains what those requests contain. The detailed contract for
contributors is in [Outbound requests](NETWORK-REQUESTS.md).

## What stays on your device

- **Your games and saves.** Portcove reads original game files to recognize and
  prepare them, and it keeps installs, saves and backups in your library. None
  of this is uploaded.
- **Logs and history.** Portcove keeps local logs and a history of what it did
  so you can troubleshoot and recover. They stay on your device unless you
  choose to share them.
- **Your library.** The list of games you own or installed is never sent
  anywhere.
- **Mod details.** For mods you install from a mod site, Portcove remembers the
  name, picture address, categories and short description the site showed, so
  your installed mods keep their names offline. This stays on your device.

## What Portcove downloads and when

| What                | When                                                                                                                                                                               | Where it goes                                                        | How to turn it off                                             |
| ------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- | -------------------------------------------------------------- |
| Portcove updates    | About a minute after Portcove opens, then every few hours                                                                                                                          | Portcove's update feed on GitHub Pages, then GitHub for the download | Settings: application updates                                  |
| Game catalog        | When Portcove opens and about once a day                                                                                                                                           | Portcove's catalog on GitHub Pages                                   | Settings: update the catalog automatically                     |
| Game update checks  | When Portcove opens and every few hours, for installed games                                                                                                                       | Where each game is published, such as GitHub or GitLab               | Settings: installed-game update checks                         |
| Games and mods      | When you install, update or prepare them, or for mod setups you marked to update automatically                                                                                     | The game's or mod's own download site                                | Only happens when you start it or choose automatic mod updates |
| Artwork             | When covers, catalog images or mod thumbnails appear on screen and aren't saved yet                                                                                                | The image host for that artwork, such as IGDB or the mod site        | Settings: **Download artwork from the internet**               |
| Mod listings        | When you open a mod browser or search                                                                                                                                              | The mod site, such as GameBanana, Thunderstore or JakMods            | Only happens when you open it                                  |
| SteamGridDB artwork | When you search for artwork with your own SteamGridDB key                                                                                                                          | SteamGridDB                                                          | Only happens when you search                                   |
| GitHub status       | When Portcove opens, when update or GitHub settings refresh, and when you open the report dialog: it checks your remaining GitHub request allowance, or which account is signed in | GitHub                                                               | Signing out keeps only the anonymous allowance check           |
| GitHub sign-in      | When you sign in                                                                                                                                                                   | GitHub                                                               | Only happens when you sign in                                  |

Every request shows the server your IP address and the time, like any internet
connection, and most say they come from Portcove and which version. Requests
don't include your files, paths, library, logs or any ID for you or your device.

Artwork is downloaded by Portcove itself and saved on your device, so image
sites never see your sign-ins or cookies. When artwork downloads are off,
Portcove shows only artwork it already saved.

Your GitHub sign-in is used only with GitHub's API, to check releases and, if you
choose, to submit a report. Your SteamGridDB key is used only with SteamGridDB.

## Reporting a problem or sending feedback

Nothing is sent until you choose how to send it.

- **Preparing and editing** a report happens on your device.
- **Copy text** copies it to your clipboard. Nothing is sent.
- **Open on GitHub** puts the text in the page address, so your browser sends it
  to GitHub when the page opens. You then submit the issue on GitHub yourself.
- **Submit**, when you're signed in, creates a **public** GitHub issue from your
  account right away.
- **Creating a support report** saves a ZIP file on your device. It is never
  uploaded. You decide whether to share it.

Before you see a report, Portcove replaces sensitive values it recognizes:
sign-in tokens and passwords, your library and home folders, user names in
folder paths, network server names, and your user name. Other paths, file names,
game names and anything you type can remain. Reports are public, so review the
text before you send it, and don't include original game files or saves.

## Windows and the WebView

Portcove's window uses Microsoft Edge WebView2 on Windows. Portcove turns off
WebView2's own crash-report upload to Microsoft. Windows and WebView2 still send
Microsoft the diagnostic data that Windows requires and that your Windows
diagnostic-data setting allows, and WebView2 updates itself through Microsoft
Edge Update. While Portcove's window is open, WebView2 also contacts other
Microsoft services on its own, for example to get its settings. Portcove can't
control those. On Linux and macOS, the operating system's own crash reporting
follows your system settings.

## Games, mods and other programs

Games, mods, installers and launchers that Portcove starts are separate
programs. They may go online, collect data or show their own terms. Portcove
doesn't control what they do.

## Questions

Open an issue at [github.com/boburning/portcove](https://github.com/boburning/portcove/issues),
or see [Security](../SECURITY.md) for reporting a vulnerability privately.
