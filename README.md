<p align="center">
  <img src="assets/adbhelper-logo-v2.png" alt="ADBHelper logo" width="120" />
</p>

<h1 align="center">ADBHelper</h1>

<p align="center">
  AFK Journey automation for Windows. Built with Rust.
</p>

<p align="center">
  <a href="https://github.com/KaelanTesseract/ADBHelper/releases/latest">Download</a>
  &nbsp;·&nbsp;
  <a href="#get-started">Get started</a>
  &nbsp;·&nbsp;
  <a href="#actions">Actions</a>
  &nbsp;·&nbsp;
  <a href="https://github.com/KaelanTesseract/ADBHelper/releases">Release notes</a>
</p>

ADBHelper runs AFK Journey actions on an Android device or emulator through ADB. Use individual actions or combine them into a daily routine, with progress counters and graphs in one dashboard.

- **Daily routines:** choose your actions and arrange them with drag and drop, plus up to 10 custom routines with reward, hero and shop steps.
- **Automatic navigation:** open supported game modes from the current game menu.
- **Team selection:** use your current team or suggested formations for supported PvE actions.
- **Progress tracking:** view attempts, clears, wins, collections, and daily Sweeps separately.
- **Hero Box:** see all your heroes with ascension and EX weapon level and share them as a picture.
- **Comp Builder:** plan arena and Dream Realm teams on the board and share them as a picture.
- **Remote control (optional):** start, stop and watch actions and change their settings from your phone, end-to-end encrypted. See [Remote control](#remote-control).
- **Native Windows app:** installer with all recognition templates and pictures, no console window. Interface available in English and German.

## Get started

### Requirements

- Windows x64 with local Windows OCR support.
- An Android device or emulator with ADB debugging enabled and authorized.
- AFK Journey in **portrait 9:16**. Use the game's **English UI** for the supported recognition templates.
- ADB available on your computer. MuMu Player is found automatically, in any version and install folder.

### First run

1. Download and run **[ADBHelper-Setup-x64.exe](https://github.com/KaelanTesseract/ADBHelper/releases/latest/download/ADBHelper-Setup-x64.exe)**. It installs ADBHelper for your Windows user under `%LOCALAPPDATA%\Programs\ADBHelper` without administrator rights and adds a Start menu entry. ADBHelper is only offered as this installer. The file `ADBHelper-Windows-x64.exe` in each release is used by the built-in updater; please do not download it by hand. Still using an older standalone copy? Switch with **Settings → Install ADBHelper → Install now**; settings and the Daily routine stay, and the installed app offers to delete the old file.
2. Start your emulator or connect your Android device, then open AFK Journey.
3. Launch ADBHelper. In **Settings**, find and select your authorized device. Accept the Android USB debugging prompt if shown.
4. Open an action's **gear button** to configure it, then click **Start**.
5. Use **Stop** to end the current action or the entire Daily routine.

No Rust installation is needed. Uninstall through **Windows Settings → Apps**; your settings and Daily routine in `%APPDATA%\ADBHelper` stay for a later reinstall.

## Actions

### Dashboard actions

| Action | What it does |
| --- | --- |
| **Daily** | Runs your chosen actions in a saved order. Open its gear to build the routine. |
| **AFK Stages** | Pushes normal stages, Season stages, or both. When both are selected, Season runs first. With the normal stages finished, it enters Season stages through the single **Phantimal Challenge** button. If the next suggested team cannot be opened, it reopens the stage and continues (at most twice per stage). |
| **Season Legend Trial** | Pushes the selected Lightbearer, Wilder, Graveborn, and Mauler towers. Closed towers are skipped. |
| **Union Campaign** | Pushes available guild campaign floors. Requires guild membership and an unlocked campaign. |
| **Dura's Trials** | Starts a free battle when the selected stage shows Battle. Optionally uses daily Sweeps when the selected stage shows Sweep. |
| **Dream Realm** | Challenges the boss with your in-game formation and uses Skip when available. The default is up to two battles per run, adjustable in the action settings. Extra Gold attempts are opt-in. As a Daily step, it collects yesterday's ranking reward and can stop early once today's ranking is recorded. |
| **Arena** | Plays daily Arena battles with your in-game team. Can claim up to two additional attempts when their zero-diamond price is confirmed. |
| **Supreme Arena** | Plays daily challenges with your three in-game formations and your selected left, middle, or right opponent. |
| **Forge Equipment** | Opens every class in the Resonating Hall equipment view, recycles old equipment when **Recycle** is shown, and forges every item that shows **Forge** to the class's maximum forging level. When gold or crystals run out, it continues with the next class. |
| **Homestead Requests** | Enters the Homestead, collects the mine and delivers the request with the most Wish Points first. Missing materials are crafted in x10 batches in the workshop, and ingredients that only need converting are converted. Requests without a recipe, or with a material that still has to be grown, are reported and skipped. Choose **Daily reward only** (stops once every daily reward of the Requests bar is claimed and the bar shows its check mark) or **Use all Stamina** on its card. The reward chest on the Requests bar is claimed automatically. |

AFK Stages, Legend Trial, Union Campaign, and Dura's Trials use their own PvE team settings. Dream Realm, Arena, and Supreme Arena use formations already configured in the game.

### Reward steps for Daily

Add these steps through the **Daily** gear popup:

| Step | What it does |
| --- | --- |
| **AFK rewards** | Collects the AFK chest twice for daily progress. |
| **Free hourglasses** | Claims up to three available free Instant AFK hourglasses. Stops when the game shows a diamond price. |
| **Diamond hourglasses** | Purchases remaining Instant AFK rewards within your configured daily purchase count and diamond budget. Optional. |
| **AFK stage rewards** | Collects available stage-progress rewards. A step with no rewards available completes normally. |
| **Season Phase Ranking rewards** | Collects available District, Server, and Guild first-clear rewards across the available phases. Each scope has its own counter. |
| **Friend rewards** | Uses Send & Receive to exchange available gifts with friends. |
| **Mail rewards** | Uses Read All to collect available mail attachments. |
| **Battle Pass rewards** | Uses Quick Claim in Noble Path to collect unlocked pass rewards. |
| **Daily Quest rewards** | Claims completed Daily Quests and unlocked activity milestones. |
| **Guild Quest rewards** | Uses Quick Claim to collect completed Guild Quest rewards. |
| **Homestead Requests** | Same as the dashboard action; the goal set on its card applies. |

### Hero and shopping steps for Daily

| Step | What it does |
| --- | --- |
| **Collect Affinity** | Visits the roster and taps the center of the screen twice per hero. The activity counter shows heroes visited. |
| **Level Up All Heroes** | Uses Level Up All in the Resonating Hall, up to 30 confirmed levels per run. |
| **Equip New Equipment** | Opens available equipment chests and uses Quick Equip for the six equipment classes when available. |
| **Emporium purchases** | Buys the discounted Invite Letter, affinity items, and hero-bound Temporal Essences within separate currency budgets. Set the Invite Letter budget to at least the price in diamonds. Daily shows the price and budget when the offer is skipped for exceeding the limit. A completed Emporium purchase quest skips the step. A budget of zero disables that purchase category. Full-price affinity items are optional. |
| **Noble Tavern · Single Pull** | Uses one existing Invite Letter for All-Hero Recruitment when available. |
| **Essence Swap** | Exchanges eligible hero-bound Temporal Essences bought by Emporium earlier in the same Daily run. |

## Daily routines

Open the **Daily** gear and browse **Rewards**, **Battles**, **Heroes**, or **Shop** for available actions. Drag actions into the routine, or use the **Up**, **Down**, and **Remove** controls to arrange existing steps. The routine is saved automatically and runs from top to bottom using each action's settings.

The default routine contains **AFK rewards → Free hourglasses**. Additional combat and reward steps are optional; new actions are not added to an existing routine automatically.

**Diamond hourglasses require an explicit opt-in.** Add the step and configure its daily purchase count and diamond budget. The defaults are **one purchase and 50 diamonds**. Earlier purchases today count toward both limits. A budget of zero disables spending. Place free hourglasses first. Daily moves on when the game shows that no attempts remain or the next purchase would exceed either limit. When the game asks to confirm a diamond payment, ADBHelper confirms only the price it planned to pay; any other amount is cancelled and nothing is bought. An unconfirmed purchase ends that step without buying.

For Dura's Trials, the selected stage's button determines the action. ADBHelper sets up to **six available daily Sweeps** per batch, verifies the quantity and daily-token cost in the dialog, and checks the counter decrease before counting them. Sweeps use daily attempts only.

### Custom routines

The **My routines** card builds your own routines next to Daily. Click **New routine**, give it a name and add steps from **Rewards**, **Heroes** and **Shop**; battles stay in the Daily. Each routine has its own diamond-hourglass and Emporium budgets. You can keep up to 10 routines; the gear beside a routine edits it, and **Delete routine** removes it after confirmation. Start them from the PC or, with remote control on, from your phone.

## Scanners

Both scanners are marked **Beta** on the dashboard because they are not yet fully tested. Start either scanner from the dashboard with AFK Journey set to English. ADBHelper saves JSON exports in a new run folder under `%APPDATA%\ADBHelper\scans`. Use **Copy export path** on the action card after the scan.

- **AFKJ Tracker Scan** reads hero ascension and exclusive weapon levels from the roster. Import the completed `afkj_tracker_backup.json` in [AFKJ Tracker](https://afkj-tracker.vercel.app/). Review any file marked `partial` before importing.
- **Guild Manager Scan** exports the selected Dream Realm days, Supreme Arena, the active Season AFK phase, and guild activeness. The optional `guild_states` API URL from [AFKJ Guild Manager](https://afkj-guildmanager.vercel.app/) lets ADBHelper read the roster from Supabase for matching names and IDs. URL and key are saved in the Windows Credential Manager, and the key is only sent as a request header. **Forget saved access** removes them. Import the local JSON files in Guild Manager.

## Hero Box

The **Hero Box** tab next to **Dashboard** shows every hero with portrait, ascension and EX weapon level, filtered by faction and class if you like. **Scan ascension and EX weapon** walks through your heroes in the Resonating Hall; set the hall's faction filter to **All** first. **Create picture** copies a picture of the shown heroes to the clipboard for Discord and saves it as `hero-box.png` in `%APPDATA%\ADBHelper`. Hero portraits and symbols come with ADBHelper (installer or update). If they are missing, **Load pictures** fetches the picture package of your installed version from GitHub.

Heroes are recognized by the title above their name. A hero that cannot be named for certain is listed under **Not recognized**; pick who it is or add it as a new hero, and later scans remember it. **Settings → Hero database** also reads current stats and skills of every owned hero into `heroes.json`.

## Comp Builder

The **Comp Builder** tab lets you plan team compositions. Its hero list comes from the hero database, so scan it once under **Settings → Hero database**. Add teams with **+** (up to 30), give each a name and a comment, and pick a Dream Realm boss for it. Pick an arena preset for the board, place heroes and artifacts, and use the tile tools to mark your tiles, enemy tiles and blocked tiles. **Customize Player** sets ascension and EX weapon per hero. A duplicate check warns when a hero is used in more than one team. Right-click a hero to see its skills with their in-game icons, or the boss in the team header to see the boss skills. The **Ascensions** view lists the heroes of a team with their ascension and EX level. **Create picture** copies a picture of the team to the clipboard or saves it as a PNG, for one team or for all teams. **Save team** keeps a team in the **Saved teams** list on the left, where you can search it, load it as a new team or delete it.

Pictures of artifacts and units come with ADBHelper. Phantimals and a few summons show their names until pictures are available.

## Fishing

Start **Fishing** anywhere in the game world, also in your Homestead. ADBHelper opens the world map, goes through every unlocked tab in the map strip (locked maps are skipped), zooms out and looks for fishing spots view by view. It walks to each spot that still has attempts, casts, taps the bite when the pointer reaches the middle of the timing bar, and holds the line during the pull. It stops by itself when no spot has attempts left. If you start at a spot or with the fishing screen open, that spot is fished first. A spot where nothing bites for a long time is left after a while; if a spot cannot be reached, the rest of that map is skipped for this run. Fishing is still a preview and asks for confirmation before it starts.

## Settings

| Where | Options |
| --- | --- |
| **Action gear** | PvE teams and attempts, manual-team skipping, Legend Trial towers, Dura Sweep preference, and PvP options, depending on the action. |
| **Daily gear** | Included actions, execution order, and diamond-hourglass limits. |
| **My routines gear** | Name, steps, order and purchase budgets of a custom routine. |
| **Settings page** | Device connection, ADB path, interface language, log files, hero database, app updates, and remote control. |

English is the default interface language. Select **Settings → Language → Deutsch** for German. Action settings, the language choice and the Daily routine are saved between launches. Action controls are read-only while a run is active.

### Add a language

All interface texts live in [`locales/en.ftl`](locales/en.ftl) and [`locales/de.ftl`](locales/de.ftl) ([Fluent](https://projectfluent.org/) format). To add a language, copy `en.ftl`, translate the text after each `=`, set `language-name`, and save it as `%APPDATA%\ADBHelper\languages\<code>.ftl`, for example `fr.ftl` or `pt_BR.ftl`. After a restart it appears under **Settings → Language**. Texts that are missing in the file are shown in English.

## Remote control

Optional and **off by default**: while it is off, ADBHelper opens no connection for it. Remote control is available on Windows only, because its key is kept in the Windows Credential Manager.

- **Pair:** switch on **Settings → Remote control**, then scan the QR code with your phone or open the copied link on it. Bookmark the page or add it to your home screen to open it again later.
- **On the phone:** see the device, the running action, Daily progress and the same Activity panel as on the PC (current or last game mode and the counters per mode); start Daily, AFK Stages, Season Legend Trial, Union Campaign, Dura's Trials, Arena, Supreme Arena or Dream Realm; stop the run; view the last Daily result.
- **Settings from the phone:** change the settings of the start-able actions, the Daily routine and your custom routines, and start custom routines. Changes are applied on the PC only while no run is active and are checked against the same limits as on the PC.
- **PC only:** Hero Scan, Guild Manager Scan, Fishing, Forge Equipment, Homestead Requests, general settings, device connection and updates.
- **Privacy:** messages pass through a small relay on dennis-guse.de and are end-to-end encrypted; the key is created on your PC and never sent to the server, and the relay stops serving every message after 5 minutes and permanently deletes it on the next request to the relay. The relay also counts how many devices use it: a separate, daily salted key is used only for a few minutes and deleted at the latest on the next request to the relay; the hourly numbers are kept 14 days, then also deleted on the next request. The relay and the phone page set no cookies (only the admin login page sets a session cookie). Details (German): [relay/PRIVACY.de.md](relay/PRIVACY.de.md).
- **Keep the link private:** the bookmark URL contains the key to your PC. Do not sync it to shared browsers or other people's devices (bookmark sync in Chrome or iCloud copies it), and do not share screenshots of the QR code. If a phone is lost or the link was shared, choose **Generate new code**; all paired phones are disconnected.

## Progress and recovery

- **Activity** shows the current game mode and separate counters for each mode visited during the run.
- **Statistics** include elapsed time, success rate, average attempts, progress over time, and a shared mode-comparison chart.
- Confirmed wins, clears, collections, and Sweeps are tracked separately. Unclear battles do not count as wins or losses.
- When ADB disconnects or the game exits, ADBHelper attempts to reconnect or restart and return to the current mode. Confirmed counters and attempt budgets survive recovery within the running app.
- If a battle result is missing after **100 seconds**, the action reopens its mode when attempts remain. Recovery is bounded, with at most **three game restarts per action**.

**Stop** ends the whole routine. A step that fails no longer stops the Daily: the error is logged, the game returns to the main screen, the next step runs, and the summary at the end lists the failed steps. The Daily still stops when the device stays unreachable after the reconnect attempts or the game cannot be restarted. Counters remain visible after completion and reset on the next run.

## Updates

ADBHelper checks for updates at startup and every **six hours**, including while minimized. **Settings → App updates** can check right away. A **green update icon beside Settings** opens the new release's patch notes. Choose **Download and install** to download, verify, replace, and restart the app. An installed copy also shows the new version under **Windows Settings → Apps**. Each update also brings the matching signed picture package (`ADBHelper-Assets.tar`) with hero portraits, symbols and Comp Builder pictures; ADBHelper does not load pictures from other websites. Older standalone copies keep updating the same way until they switch to the installer. Every release is signed with the maintainer's [minisign](https://jedisct1.github.io/minisign/) key, and the app installs an update only when its signature matches the public key in [`minisign.pub`](minisign.pub) and the offered version. To check a manual download: `minisign -Vm ADBHelper-Setup-x64.exe -p minisign.pub`.

ADBHelper reads new versions from the GitHub release page, not the rate-limited GitHub API. If GitHub limits requests for a while, it says so; try again later. Versions before 0.7.4 may show "Update check failed: http status: 403"; install **ADBHelper-Setup-x64.exe** over them once. Updates need write access to the EXE's folder. No GitHub login is required.

See **[published releases](https://github.com/KaelanTesseract/ADBHelper/releases)** for the changes included in each download.

## Connection help

If no device appears, check that the emulator is running, ADB debugging is enabled, and the device has accepted the authorization prompt. For other emulator installations, enter the full path to **adb.exe** under **Settings → ADB path** and apply it.

<details>
<summary>ADB detection and custom ports</summary>

ADBHelper supports `ADB_PATH` and `ADBUTILS_ADB_PATH`, searches `PATH`, and finds MuMu Player through its Windows install entry and the Netease folders on every drive.

For MuMu Player, ADBHelper tries the ports 7555, 16384, 16416, 16448, 16480 and 5555 on `127.0.0.1`. Set `MUMU_ADB_PORT` to try your own port first.

Other portrait 9:16 resolutions are normalized internally to the game's 1080 × 1920 coordinate space. Screenshots are used for recognition and are not displayed in the dashboard. Windows OCR runs locally.

</details>

## Build from source

Use Windows with Rust's MSVC toolchain, the Visual Studio C++ Build Tools, and the Windows SDK. `rust-toolchain.toml` pins the Rust version; rustup installs it on the first build. From the repository root:

```powershell
# Run the desktop app
cargo run --locked

# Run automated tests
cargo test --release --locked
```

The release script also checks formatting, Clippy, and dependency licenses and advisories. Install [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) once with `cargo install cargo-deny --version 0.20.2 --locked`; the rules are in `deny.toml`.

Build the Windows EXE and its SHA-256 file with:

```powershell
./scripts/Build-Release.ps1
```

Output: **dist/ADBHelper-Windows-x64.exe** and **dist/ADBHelper-Windows-x64.exe.sha256**. Emulator and captured-image diagnostics are opt-in and excluded from the normal test run.

For publication steps, see **[RELEASING.md](RELEASING.md)**.

## Support

Report issues through the **[issue tracker](https://github.com/KaelanTesseract/ADBHelper/issues)**. Include the ADBHelper version, affected action, emulator or device, error message, and a screenshot of the game at the point of failure.

## Credits and license

Workflow inspiration and original recognition templates come from **[ADBAutoPlayer](https://github.com/AdbAutoPlayer/AdbAutoPlayer)**. ADBHelper adapts its AFK Journey workflows into a native Rust application.

Distributed under the **[MIT License](LICENSE)**. The original template copyright notice is preserved in the license file. Template sources, interface fonts, root certificates, and other third-party notices are listed in **[THIRD_PARTY.md](THIRD_PARTY.md)**.
