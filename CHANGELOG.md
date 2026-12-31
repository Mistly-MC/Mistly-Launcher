# Changelog
## 0.5.5
### Launcher
- Import a modpack: the window now lists the modpacks already installed on your computer with CurseForge, Modrinth, Prism Launcher, PolyMC, MultiMC, ATLauncher and GDLauncher. Tick the ones you want: they are copied to Mistly, and nothing changes in the other launcher. A file or a share code still works
- Hotwire, the mod by Irene (Moonshee) that adds, removes and updates mods while you play, can be turned on in the game settings, on Fabric 1.21.1 and later with Mistly Client. Off by default; Mistly downloads the official file from Modrinth (https://modrinth.com/mod/irenehotwire). Thanks to Irene for the permission
- New Components section in the Servers tab: add the launcher of one of our partners, then switch to it from the logo at the top left. The first one is Sparnacraft, our sponsor: its page is there, its client will come later
- Settings → Appearance: choose rounded or square corners for the whole launcher. Rounded by default
- Fixed: with the console open, the name of a tab was cut when you put your mouse on it
- Fixed: with a Microsoft account and a Mist ID, the launcher started as the offline account and lost the account's sign-in to the Mistly network. It had to prove the account to Mojang again each time it opened, until Mojang refused ("429 Too Many Requests") and the friends stayed offline
- Mistly network: after a "429" from Mojang, nothing more is asked before the time Mojang gives, even with Reconnect
- Fixed: on Windows, Minecraft 1.14.4 to 1.21.11 could close by itself as it started, without any crash report
- Fixed: with Mistly Client, Minecraft 1.14.4 to 1.16.5 started without the protection against Java4Shell, and on some processors (AVX-512) a warning came before the server list
- Friends: the message box empties as soon as you send, so you can write the next message at once. A message that could not be sent comes back in the box
- Friends: a message you have not sent yet is kept when you go to another friend or another page
- Fixed: in Friends, the conversation jumped to the bottom while you were reading older messages, for example when your friend started writing
- Fixed: in Friends, going quickly from one friend to another could show a conversation without its beginning, or an error meant for another friend
- Fixed: the read receipts setting now also applies to the conversations in game
- Fixed: in quick play on Fabric, a mod you added for one Minecraft version stopped the others from starting ("Incompatible mods found!"). Mods made for another version, and the ones that need them, are now left out of the game you start, and the console says which. Your files stay where they are: they come back with their version
### Mistly Client (in game)
- A new look for the whole client, black and quiet, on every version from 1.7.10 to 26.4, with a new loading screen, a new main menu and an HUD editor on Right Shift
- Your world, with friends (1.20 and later): open your single player world from the pause menu, and your Mistly friends join it with an address in your name, with no port to open
- Seven new PvP modules, and a Chat module to put the chat where you want
- Dark shades in the wardrobe, a new emote wheel, and an option that asks before you leave a server or a world
- Your Minecraft capes follow the account you play with, without restarting the game

## 0.5.4
### Launcher
- macOS: Mistly now has a macOS version (macOS 11 or newer, Apple silicon and Intel), with the same updates as on Windows and Linux. Minecraft versions before 1.19 run with Rosetta on Apple silicon
- No more default account: a new install starts without any account, and Play asks you to choose one (Microsoft or a username) instead of starting the game as "Mistly". The "Mistly" account that old versions added by themselves is removed once, and Discord no longer shows its head
- Horizon: "Choose a version" no longer has the All, Nightly and Stables buttons
- Linux: game libraries are kept in real folders, like the official launcher (they are downloaded again once)
- Profiles: every profile now shows how long you played it, next to when you last played (for example "Played yesterday · 3 h 12 min"). Time is counted from this version on
- Mistly Client: several versions of Mistly can now run at the same time (for example 1.20.1 and 26.4, or 1.8.9 and 1.12.2 with Forge): Mistly Client and the optimization mods of each version are kept in a folder of their own instead of the shared mods folder
- Mistly Client: when another Minecraft game is still open with the optimization mods of another version (for example after a launcher update), Play now says to close it instead of starting a game that stops on "Incompatible mods found!"
- Servers: Shattered SMP, our partner, joins the sponsors; in the All tab the sponsors now sit side by side, under their banner
- Servers: the servers whose address points elsewhere (DNS SRV record, like shatteredsmp.net) show their players instead of "No answer"
- Wardrobe: new animated Shattered SMP cape, for the players who joined shatteredsmp.net with Mistly Client; locked for the others
- macOS: Mistly now has an installer (Mistly Setup), which also repairs and uninstalls
- macOS and Linux: Forge (1.13 and newer) and NeoForge install: a step of their installer used a Windows setting and failed
- Security: Minecraft 1.7 to 1.12 writes your session token in its logs; Mistly now hides it in the console, in the log files it keeps and in the reports you send to the team
- Security: a modpack can no longer replace the files Mistly keeps in a profile
- Security: on macOS and Linux, the Mistly network and Mist ID files can only be read by your own account
- Big downloads no longer stop after 5 minutes on a slow connection: they only stop when the server sends nothing for a minute
- Missing sounds and textures: when Mojang corrects the list of a version that is already installed, Mistly downloads it again
- Installing a version no longer fails at random when two files of the game are the same
- Offline, Play no longer asks for a new Microsoft code when only the Internet connection is missing
- Mist ID: signing in no longer waits 5 seconds when the browser opens a connection in advance

### Mistly Client (in game)
- Clips no longer slow the game down on Intel and AMD graphics inside the processor (a player went from 120 to 30 frames a second); if recording still costs the game too much, clips stop and say why
- New animated Shattered SMP cape: it unlocks for good the first time you join shatteredsmp.net with Mistly Client, and the game tells you

## 0.5.3
### Launcher
- Settings → Appearance: the Discover button of the top bar can be hidden, like the other tabs
- Friends: the mutual friends show in the middle of a friend's header
- Wardrobe: new Mistly Team cape (« Mistly » in Japanese, in blue flames, animated in game), only for the Mistly team; locked for the others
- Wardrobe: the cosmetics given to your account are checked again once it is loaded and each time the Skin tab opens: the Mistly Team cape stayed locked for the team when the launcher started before the account
- Wardrobe: the Mistly Team cape is animated, on its tile and on the character, as in game
- The launcher no longer froze when you came back to it after a while, or while a game was starting ("Mistly Launcher is not responding"): it emptied all its memory to Windows in the background and then had to read everything back from the disk
- Faster game launches on a slow connection: the Java check no longer waits for Mojang when Java is already installed (3 seconds at most instead of up to 5 minutes), and reads its list once per launcher start
- The log notes how long the launch preparation took, and when the window stays frozen for more than 2 seconds
- CurseForge modpacks install their mods by themselves: the files whose author blocks other apps are taken from Modrinth when they are there, otherwise straight from the CurseForge CDN (checked with their SHA-1). Same for a single mod, world or resource pack. No more manual downloads, except if the CDN is down
- Choose a version: the version chips wrap onto a second line instead of running under the check mark, and the "Fabric · 7 versions" line is no longer cut
- The crash window stays short: 3 lines of the log at most (cut), then "… and N more"; the rest is in the console
- Big modpacks no longer freeze the launcher when you press Play ("Mistly Launcher is not responding" at 100 %): the mods are checked once and remembered, off the interface
- Wardrobe: the capes, wings, hats, tags and emotes buttons always move the character again, also while a game is running
- Gallery: "Use as launcher background" puts one of your in-game screenshots behind the launcher; Settings → Appearance can remove it
- Friends: "… is typing" shows under the chat while your friend writes (not with read receipts turned off)
- Smaller launcher: the interface code is built for size, the executable goes from 55 to 47 MB
- Home: no more moon (Mistly Client) or gear (Horizon) in the top right corner
- Settings → Account: "Full sign-out" is now a row under "Choose the account before each game", with its description; the note about where sign-in tokens are kept is gone
- Profiles: the list view icon is centered in its button
- A crash in a background task no longer closes the whole launcher: it is written to the log and the rest keeps working
- FPS could drop in the middle of a game (for example from 140 to 40) while the launcher was in the background: the game waited for the launcher to read its logs. The launcher now empties them right away, at high priority, whatever it is doing
- Debug menu (Ctrl+Shift+F12, dev builds only) to try the seasonal themes outside their dates (not saved) and replay the first-launch steps (language, terms, statistics, then the account choice)
- New seasonal themes: New Year and Easter. Every seasonal theme now lasts from 3 days before to 3 days after the day
- Christmas: snow falls on Home. Halloween: bats fly across the sky. New Year: fireworks rise with a trail and burst. The seasonal decoration also sits on the version selector next to Play
- Friends: add a friend with their Mist ID username (`@name`); a Minecraft username still works
- The account menu shows your Mist ID username at the top
- Profiles: switch between list and grid view (remembered)
- Gallery: the profile filters wrap onto a second line instead of being cut off, the buttons of the large view show their icons again, the large view covers the whole window, and less empty space under the top bar
- Settings → Tabs: the Gallery tab can be hidden again
- Linux: the color theme option says "Sync with system" instead of "Sync with Windows"
- Appearance: "Background images" switch to turn off the game screenshots behind Home and Settings (credit: made by EnderMythex)
- Settings: languages and update channels are laid out side by side, no more scrolling
- Console: no more stripes on the sides, and closing it removes finished games (they no longer come back with the next game)
- Horizon: the new Nightly builds show up again (Horizon now publishes one "nightly" release replaced every night)
- Appearance: new "Menu opacity" slider, to see the background through the menus (cards and panels of every page)
- The Settings background and the Java Home background now cover the whole window, top bar included
- Uses less memory: the wardrobe no longer keeps 36 pre-rendered views of your character (the live 3D view replaced them), and the launcher gives its unused memory back to the system after 20 seconds in the background (minimized, in the tray or behind another window)
- Choose a version: the selected version no longer has a light square around it
- The data folder is now `%LOCALAPPDATA%\Mistly` (`~/.local/share/Mistly` on Linux): the old `Misty` folder is renamed at startup, nothing is copied or lost, and a `Misty` link stays in its place for older versions. If a game is open, it is done at the next start
- Change account in game (Mistly Client): the offline accounts of the launcher are offered too
- New Gallery tab in place of Patch notes: every screenshot (F2) of Quick play and of all your profiles in one place, newest first, with a filter per profile. Click one to see it large (← and → to go through them), open it, show it in its folder or delete it
- Patch notes now open on mistly.cc/patch-notes instead of GitHub; the update recap after an update stays
- New Home backgrounds: a cherry tree for Java in light mode, a cave for Bedrock and a flower on the sea for Mistly Client (light and dark)
- Profiles: the "Mistly Client" and "Optimized" checkboxes moved next to "Select all", so they no longer overflow the tabs
- Fixed: the `Misty` → `Mistly` folder move could be skipped after an update (the old launcher still had files open): it now waits for the old launcher to close, retries, and merges a `Mistly` folder left over from an earlier try. The launcher log says what it did
- Fixed: the automatic development build (replaced at every change) showed up as the latest news on Home for every player; it now only shows on the Dev build channel
- Less network use during a game: new messages are checked once a minute instead of every 20 seconds (Mistly Client already shows them in game)
- Safer install: the native libraries of a game version can no longer write outside their folder, even from a damaged or tampered archive
- Fixed: switching back to a Microsoft account in game after playing offline could fail with "sign in to it again in the launcher" when its session needed renewing: the launcher now keeps using the session while it is still valid, and the game tells which problem happened
- Mist ID: your Mistly account, with Google or Discord (Settings → Account → Mist ID, or the Friends page). Sign-in happens in your browser: the launcher never sees your Google or Discord password
- Offline accounts get the Mistly network with a Mist ID: friends, messages and online status. The offline username is linked to your Mist ID (3 at most, never the username of a premium Minecraft account), so a ban follows the Mist ID instead of a username anyone can change
- Signing in to your Mist ID with a Microsoft account also links that premium account to it, checked with Mojang (the launcher never sends your Minecraft token to Mistly ID). Your skin and Mistly cosmetics then show on your profile at id.mistly.cc
- After you allow the launcher in your browser, it opens your Mist ID profile instead of a blank page
- Launcher sync with your Mist ID (turn it on at id.mistly.cc): your settings and profiles are kept in your Mist ID, so a new PC or a reinstall gets them back when you sign in. Language, theme and anonymous statistics can be changed from id.mistly.cc. Settings tied to this PC (memory, graphics) stay on it, and profiles come back without their mods or worlds
- A launcher already signed in to a Mist ID links its Microsoft account at startup, no need to sign in again
- First launch: you now sign in to your Mist ID first, then pick your Microsoft account or an offline username; both are linked to your Mist ID (the Microsoft account is checked with Mojang)
- The launcher shows its version on your Mist ID page (Connected services)
- "Open Mistly Launcher" on id.mistly.cc opens the launcher, or brings its window to the front (mistly:// link)
- "Sync now": Settings → Account → Mist ID, or Sync now on id.mistly.cc (the open launcher syncs at once, and the page shows when it is done)
- Offline accounts follow your Mist ID: a username added on id.mistly.cc or another PC shows up here, one removed there leaves, and one added here is linked to your Mist ID. A username already linked to another Mist ID, or the name of a premium account, can no longer be added
- When the game crashes, the launcher now says when the graphics card stopped responding (Vulkan "device lost"), and names the mod the crash goes through when there is one
- After a crash, the mods it names can be disabled or switched to another version right from the crash window, and Mistly Client can be turned off for that profile
- Minecraft 1.7.10, 1.8.9 and 1.12.2 with Mistly Client: the optimization pack now adds OptiFine (downloaded from optifine.net), plus EntityCulling, Phosphor and Ksyxis where they exist, for more FPS like Lunar
- Fixed: the optimization pack could pair Sodium and Iris versions that refuse each other ("Incompatible mods found!" on 26.1.2 and 26.2): a mod of the pack that needs an exact version of another now gets it
- Fixed: Mistly Client could stay on an old version with "Can't reach GitHub" when the site gave an outdated list of jars: the launcher now reads the list on GitHub instead
- Fixed: Mistly Client 26.1 and 26.1.1 would not start with the optimization pack ("Sodium 0.9.2+mc26.1.2 requires minecraft 26.1.2"): Iris 1.11 is listed for 26.1 on Modrinth but asks for a Sodium made for 26.1.2 only. The pack now only takes a mod whose required versions are made for your version of the game (Iris 1.10.9 and Sodium 0.8.9 on 26.1), and packs already downloaded are checked again
- Fixed: Mistly Client 1.20 and 1.20.5 would not start with the optimization pack ("Iris requires version 0.5.3 of mod Sodium"): the launcher now reads what each mod of the pack requires of the others and takes the matching version, or leaves a mod out rather than crash. Checked by starting every Mistly Client version from 1.18.2 to 26.4
- The crash window has more ways out: "Switch to Minecraft …" when Fabric says which version a mod needs, "Disable the optimization pack" and "Disable Mistly Client" (for the profile, or for quick play)
- Fixed: when the disk was full, the launcher stayed on the download screen and had to be restarted. It now says "Not enough disk space", removes the half-written file and goes back to Home; downloads of Mistly Client, the optimization pack and Java can also be cancelled
- Modpacks no longer get the Mistly optimization pack (they bring their own optimizations); a profile page switch turns it on or off for each profile
- Installing a modpack: a "Add Mistly Client" box in the summary (when the modpack's version and loader support it)
- Mistly Client updates have their own channel, like the launcher: Release, Beta or Dev build (Settings → About)
- Change account in game without restarting (Mistly Client, Minecraft 26.1 and later): the game asks the launcher for the Microsoft accounts you added. Only this PC can ask, with a secret given to the game the launcher started; only the Minecraft token (24 h) goes to the game, never your Microsoft sign-in
- Storage: "Other" and "Personal data" can now be opened in Manage, with what each folder is; your profiles are listed there and can be deleted
- The data folder is tidier: the game's own files (worlds, screenshots, options, mods and config of quick play…) move into a "game" folder at the first start, instead of sitting next to the launcher's files. The folder keeps its name "Misty" (%LOCALAPPDATA%\Misty): renaming it would break the installer and the automatic updates of every installed launcher
- New backgrounds: Settings show a dark corridor, and the Java home a red and blue Nether scene instead of the grass strip
- Fixed: a dark line across the moon of the Home page
- Fixed: Play on a profile opened the Wardrobe while the top bar showed Home
- Fixed: for about ten minutes after each Mistly Client release, "Check for updates" failed and the mod could not be downloaded, while the new release did not have its files yet. The previous release now keeps serving until then
- Mistly Client still downloads when the Mistly site is down: the launcher then takes the same file from GitHub
- Fixed: the optimization mods were put in a profile whose Fabric Loader is too old for Mistly Client, where they could stop the game from starting too; they now go only where Mistly Client runs
- The launch screen now also shows Mistly Client and the optimization mods in its steps, with the version of the mod and the number of mods put in place, and stays on screen while they download
- Fixed: in quick play, when the optimization mods of a new Minecraft version could not be downloaded, those of the previous version stayed in the mods folder and could stop the game from starting. The game now starts without them
- Optimization pack (Settings, on by default): profiles with Mistly Client also get Sodium, Iris (shaders), Lithium, FerriteCore, EntityCulling, ImmediatelyFast and ModernFix, from Modrinth, in their latest version for your Minecraft (FoamFix on Forge 1.7.10, 1.8.9 and 1.12.2). Performance mods only. A modpack that already has its own (Sodium, Embeddium, OptiFine…) is left as it is, and a mod you already have is never added twice. Turned off, the launcher takes its mods back out
- Mistly Client updates are now read on the Mistly site, which also keeps a copy of the mod: no more "Looking for the latest version…" stuck when GitHub limits your connection (60 requests an hour), and the mod downloads from the site. GitHub is still used if the site does not answer
- Your Mistly outfit is shared with Mistly Client: what you equip in the wardrobe is worn in game at once, and what you equip in game shows here (hat, cape, mist wings and their colour; the Minime too). The Mistly site keeps it for your Microsoft account, so you find it again on another PC
- Wardrobe: a cosmetic the Mistly team turns off is no longer offered or shown on your character; your choice comes back when it is turned on again. The bunny ears, the hats and the mist wings now show a padlock when your account does not have them
- Wardrobe → Hats: a witch hat, black and pointed with a purple band and a silver buckle, to try on your character and wear in game with Mistly Client
- Wardrobe → Hats: a Christmas hat, a red Santa hat with its white pompom, to try on your character and wear in game with Mistly Client
- Wardrobe → Emotes: "Piggyback", like on the shop: you carry a second player (Alex) on your back
- Wardrobe → Wings: "Mistly elytra" is gone, it was the Mistly cape on elytra (the elytra button under the character already shows it); players who had it equipped get the Mistly cape with elytra shown
- Light theme: the dark veil behind a mod, resource pack or shader card now covers the whole window, top bar included, like the other popups
- Microsoft sign-in now uses the launcher's own Xbox Live chain only (same device code on microsoft.com/link): faster to build, and every error is the exact one from Xbox
- Welcome → Telemetry: "Share nothing" now says what still goes out: no logs or crashes, but your profile and online status stay shared with your friends and the Mistly team (see the privacy policy)
- Wardrobe → Capes: pick a vanilla cape (Mojang, seen by everyone) and a Mistly Client cape separately; each tile says which one it is, and the cape switch under the character shows or hides the cape for everyone
- Crashes: when the game crashes for a common reason (incompatible or missing mods, a mod for another Minecraft version, the same mod twice, Java too old for a mod, not enough memory, graphics drivers), a window explains it and lists the mods in cause, without reading the logs; these crashes are not sent by the telemetry
- Crashes: on Fabric and NeoForge with Mistly Client, the crash window also suggests trying again without Mistly Client
- Startup: a launcher update is now installed during the loading screen, then Mistly restarts; Settings → About has a switch to turn it off (Mistly then asks first)
- Settings → Mistly network: a "Disconnect" button; your friends no longer see you online and the launcher sends nothing until you press Reconnect
- Startup: after the patch notes, a "What can we improve?" window asks for a rating from 1 to 5 stars and a comment, with "Don't show again", "Remind me later" and "Submit" (one review per player: a new one replaces the old)
- Servers: MCPVP (mcpvp.club), DonutSMP (donutsmp.net) and 9b9t (9b9t.com) are in the server list
- Settings: the "Home background", "Interface size" and "Simultaneous downloads" bars are now smooth sliders with a handle; the value next to them has a fixed width, so "Hidden" no longer moves the slider
- Settings → Appearance: "Interface size" no longer asks to restart after every change; an "Apply" button appears when the size changed and restarts the launcher
- Choose a version: Snapshots, Betas and Alphas show their versions directly in the big middle area instead of a single row
- Modpacks: a Fabric modpack that pins an older Fabric Loader than Mistly Client needs now starts without Mistly Client instead of crashing ("requires version … of mod 'Fabric Loader'")
- Wardrobe: the 3D character no longer freezes after the PC sleeps or locks (the launcher thought it was still in the background and stopped drawing it until restarted); it also keeps drawing whenever the mouse is over it
- Friends chat: long messages now wrap onto new lines in the message box, which grows up to 5 lines (Enter sends, Shift+Enter starts a new line)
- Friends chat: right-click one of your messages to delete it, for you and your friend
- Friends chat: sending too fast now doubles the wait each time (1, 2, 4, 8 s… up to 5 minutes) instead of asking for 1 second again and again, and messages sent during the wait are refused
- Profiles: sort the mods by name (A→Z or Z→A), by side (client, then client + server, then server), enabled first or disabled first; the choice is remembered
- Profiles: click a mod, resource pack or shader to open its card: description, authors, version, downloads, categories, file name and a link to its Modrinth or CurseForge page (mods added by hand show what their file says)
- Settings → Appearance: a "Recent profiles on Home" switch hides the row of recent profiles at the bottom of Home
- Friends chat: the "Delete message" menu is smaller and cleaner, with the icon lined up with the text
- Friends: the online count is a compact badge that no longer stretches across the title
- Profiles: "Update all" asks for confirmation before updating every file
- Profiles: the filter field shrinks when space is short instead of going past the window edge
- Profiles: clicking a mod from Modrinth or CurseForge no longer closes the launcher
- Friends chat: deleting a message keeps your place in the conversation instead of jumping to the bottom
- Home: the "Recent profiles on Home" switch also hides the Horizon build card at the bottom (the build is still chosen with the game button)
- Profiles: the All / Mods / Resource packs / … / Maps filters sit on the same row as Content and Discover, which leaves much more room for the search field
- Profiles: a "Change version" button on each mod, resource pack or shader from Modrinth or CurseForge lists the versions that work with the profile (the installed one is marked) and swaps the file, to go back to an older version or try a beta
- Settings → Appearance: an "Interface size" setting (70 % to 100 %) makes the launcher window and everything in it smaller for small screens; the launcher offers to restart to apply it
- Home: the "Latest news" card no longer shows raw Markdown links (like the commit links of dev builds)
- Security: game libraries (LiteLoader, old Forge versions) are always downloaded over HTTPS, Horizon build names are checked before being used as folder names, and on Linux the Mistly data folder and its files (accounts, sessions) are only readable by you

### Mistly Client (in game)
- Offline accounts linked to a Mist ID are on the Mistly network: their cosmetics show in game, on offline-mode servers too
- Change account without restarting (Minecraft 26.1 and later): "Change account" above your head on the Mistly menu
- Fixed: the Mistly conversations sometimes never loaded (some modpacks, slow connection), and "No Mistly friends yet" was drawn over their title
- Fixed: with some modpacks (SkyBlock Enhanced, or any pack with ForceCloseLoadingScreen) the game never left the "Loading Minecraft" screen and showed "Resource reload failed"
- A modpack's own main menu (SkyBlock Enhanced's…) now has the Mistly buttons, top left: Mistly settings, conversations, patch notes and wardrobe
- Fixed: the Mistly menu let a modpack's own menu through for good once it had come back three times, even long after (going back to the title screen later in the game): it now only gives way to a menu that comes back again and again within a moment
- Early cape: in elytra mode, the wings now have feathers like the Mistly cape instead of big blocks

## 0.5.2
### Launcher
- Settings → Behavior: a "Patch notes at startup" switch turns off the "What's new" window shown after an update (the patch notes stay in the top bar)
- Wardrobe: clicking Capes, Wings, Hats, Tags or Emotes turns the camera to that part of the character, like clicking on the character; All goes back to the front view
- Servers: Mistly SMP (play.mistly.cc), the official Mistly server, is in the Mistly recommended list

## 0.5.2-beta.2
### Launcher
- Share a profile with a code: Export → Share code gives an 8-character code (copied for you) that works for 24 hours. A friend types it in Profiles → Import modpack → With a share code and gets the same Minecraft version, loader and mods. Only the list is sent to Mistly, never the mods: a personal mod that is not on Modrinth or CurseForge is listed as not available
- Modpacks: a mod shipped inside a modpack that is not on Modrinth or CurseForge is flagged as unknown (it could contain a virus), and you choose to remove it (recommended) or keep it before playing
- Modpacks only download their files from Modrinth, GitHub, GitLab and CurseForge: a file hosted anywhere else is skipped and listed
- Settings → About: a Mistly network panel shows whether the launcher is connected (and as who), when it last synced, the errors, and a log you can copy, to find out why a friend does not see you online
- Friends: the online count is a small badge next to the title, and is hidden when none of your friends is online
- Account menu (top right): each account shows its skin's head
- Links from the news, the server list and CurseForge only open in the browser when they are web links
- Updated libraries (Slint 1.19 and others)
- Friends chat: receiving a message while the Friends page was open could close the launcher; this is fixed
- Friends chat: sending is limited (5 messages in 5 seconds, 20 per minute, the same message 3 times in a row at most), and the error tells you how many seconds to wait
- Friends chat: very long words, piles of empty lines and stacked accents no longer stretch or freeze the conversation
- Friends chat: the error above the message box fits in the panel and says plainly what happened (offline, too fast…)
- Mistly network: players who installed Mistly before 0.4.1 never connected to it (it waited for welcome screens they never see), so their friends could not see them online; this is fixed
- Settings → About: the Mistly network state is a coloured badge (Connected, Connecting, Error, Unavailable) instead of a lone dot
- Settings → Account: every account shows its skin's head, and offline accounts are in the same list as Microsoft accounts (with a field to add one at the bottom)
- Friends: removing a friend, or accepting a request, shows up on the other side within seconds, and you can message each other right away
- Friends: sending a request no longer puts the player in your list (with an unavailable chat) before they accept
- Taskbar icon (Windows): its menu shows the version, your account and whether a game is running, with shortcuts to Friends (unread messages), the game console, Settings and Patch notes
- After an update, a "What's new" window lists everything that changed since the version you had (once, right after the update), with a shortcut to the full patch notes
- Loading screen: the bar follows the real start-up steps (files, accounts and profiles, Minecraft versions) and moves smoothly to the end instead of stopping near the last blocks
- Faster start-up: the update check and the Mistly Client list are read in the background instead of holding the loading screen (up to 10 seconds on a slow connection)
- Friends chat: the error above the message box is a compact line again instead of filling the chat
- Friends: the Friends / Requests switch slides smoothly, like the edition selector
- Profiles: a Maps filter lists the profile's worlds (saves), which you can delete from there
- Mistly network: when the game and the launcher (or two PCs) connected with the same account, each connection logged the other one out, so you could appear offline in the launcher while being online in game; both now stay connected
- Top bar: the Friends icon shows a red badge with your unread messages and received friend requests (even with message notifications turned off)
- Choose a version: Releases, Snapshots, Betas and Alphas are a sliding switch (one type at a time), like Friends / Requests
- Wardrobe: the 3D character is drawn at a higher resolution and smoothed, so its edges no longer look pixelated when zoomed in
- Installer: the "Create a desktop shortcut" and "Add to the Start menu" boxes can be ticked and unticked again (clicking them did nothing), and their check mark is drawn properly

## 0.5.2-beta.1
### Launcher
- Mistly Client on NeoForge 1.21.1, 26.1.2 and 26.2: tick Mistly Client in a NeoForge profile and the launcher adds the mod with Sinytra Connector, which runs it on NeoForge (with Forgified Fabric API, and Launchpad on 26.x). Mods you already have are not added twice, and the box starts unticked so your NeoForge modpacks stay as they are
- Bedrock Edition: Play starts the game again instead of opening the Documents folder (the Xbox app version uses another app name)
- Opening the Bedrock Edition home no longer freezes the launcher for a moment (the game is looked for in the background)
- Friends: a Friends / Requests switch at the top of the list; requests you receive and send have their own tab
- Friends: your list follows the Mistly server, so someone who removed you or never accepted no longer shows up as a friend
- Friends: private messages with your friends, in a chat next to their profile, with unread counts in the list
- Appearance: more main colours (red, yellow, cyan), and a colour wheel to pick any colour (or type its hex code)
- Mods and modpacks: the Client, Server and Client & server labels are coloured (blue, orange, green)
- Lighter on the processor: the home decor stops animating on the other pages, and the unused background landscape is no longer generated at start-up
- New languages: German, Dutch, Polish, Turkish, Ukrainian, Korean, Indonesian, Chinese (Simplified) and Japanese, with their flags
- Choose a version: the Mistly Client pictures have rounded corners and no longer spill out of their card
- Friends are for Microsoft accounts only: with an offline account, the Friends page offers to sign in
- Friends work straight from the launcher: no need to start Mistly Client once to add friends, chat or see who is online
- Friends see which launcher page you are on (Servers, Profiles, Skin, Settings…), and Discord shows Discover too
- Profiles: the Mistly Client tick is visible again (it was white on white)
- A modpack on Forge, NeoForge or Quilt no longer deletes Mistly Client: it is turned off in the profile's mods, and comes back on Fabric
- Linux: after moving the window, the launcher no longer keeps the move cursor everywhere and its buttons can be clicked again
- The Discord button opens discord.mistly.cc, which always leads to the current Mistly server invite
- Install in one command: `curl -fsSL https://mistly.cc/install.sh | sh` on Linux, `irm https://mistly.cc/install.ps1 | iex` in PowerShell on Windows
- Friends: a request sent to a player who never opened Mistly shows their name instead of a number
- Profiles → Install a modpack: the page is called Modpacks, has a back button, and no longer shows a lone Modpacks tab
- Settings → Home background: the first block hides the landscape (Hidden), the next ones go from 10 to 100%, and the value next to the blocks is no longer cut off
- Horizon: the Choose button fits in its panel, even with a long build name
- Mist theme: the landscape at the bottom of Home is a daytime one, for Mistly Client, Java, Bedrock and Horizon
- Mist theme: the Mistly Client versions in Choose a version are light too
- Linux: the welcome screen no longer shows bits of the top bar over its steps
- Only one Mistly Launcher at a time: opening it again (shortcut, Start menu) shows the window of the one already running, even from the notification area
- Windows notifications from Mistly show up even without a Start menu shortcut
- Friends: a Windows notification when a friend writes to you, while Mistly is in the background or on another page (Settings → Privacy to turn it off)
- Friends: read receipts, with two blue checks under your messages once your friend has read them (Settings → Privacy to turn them off; then you don't see theirs either)
- Friends: members of the Mistly team have a blue check next to their name
- Discord: every friend's head shows in your status again (some showed Steve), taken from mistly.cc
- With telemetry on, the launcher joins the Mistly network as soon as it opens: friends see you online right away
- Friends: conversations load reliably, even when you switch quickly from one friend to another
- Wardrobe: the Early player cape can be equipped by everyone
- Home: the sponsor card is gone (it stays in Servers), leaving room for a third profile
- Profiles: pin a profile to Home (pin button on its line) so it always stays there
- New Windows installer: pick your language, then Release, Beta or Dev build, then the folder and the desktop / Start menu shortcuts. It downloads the latest version of the chosen channel from mistly.cc and checks its signature, so the same installer always installs the newest launcher

## 0.5.1
### Launcher
- Discover: Previous and Next now show the other pages of results (they showed page 1 again)
- Bedrock Edition is found and starts wherever it is installed, on another drive (D:\XboxGames…) too, with the Xbox app version
- With a custom main colour, the PLAY button keeps its text readable when the mouse is over it
- Wardrobe: hats and ears from the website (Cloudly, bunny ears) show their top faces instead of being see-through
- Signing in: the code window explains that Microsoft may say “Minecraft for Nintendo Switch”, and that it's normal
- Settings: new “Launcher updates” choice between Main release, Beta and Dev build (the latest changes, built automatically)

## 0.5.0
### Launcher
- Discover has Minecraft version and mod loader filters, next to the sort; it no longer has a back button (the Profiles tab brings you back)
- Choose a version shows Mistly Client as cards, one per family (26.x, 1.21, 1.20…), with its versions to pick from
- Updating a modpack happens in the modpack window: its versions (the installed one is marked), a summary, then a progress bar and Cancel
- Manual downloads show a window with every file and where it is: waiting, page opened, downloading, moved into the profile
- Manage storage: tick several items to delete them together
- Home shows the sponsored server (Elyzium, coming soon) next to two profiles, in the style of the Friends and News cards, with its Discord
- Servers: Elyzium as sponsor (coming soon), BoatLabs and CubeCraft as Mistly's picks; sponsors show their banner and link
- Home ends with MISTLY in wide pixel letters, barely lighter than the background
- The Servers page's Refresh button waits 20 seconds between two refreshes
- Installing a mod, resource pack, shader, datapack or map lets you pick its version (the newest first, betas marked)
- Discover shows results page by page, with Previous and Next
- A profile's Discover tab also lists maps
- Appearance: pick a main colour (pink, green, blue, purple, orange) under the light and dark themes
- Language shows each language's flag
- Horizon Home drops its two decorative cards
- The sponsor card on Home is as wide as a profile card and a bit taller; the profile cards now sit over the MISTLY footer
- Windows: closing the window keeps Mistly in the notification area (the game's console and the Discord status keep going); click its icon to open it again, a notification says so the first time, and Settings → Game can turn it off
- Fixed: after sending logs, the report code in the console's header pushed its buttons out of the window
- Settings → Downloads no longer repeats the storage size at the bottom
## 0.4.9-beta.1
### Launcher
- Mistly Client on older versions: Forge 1.7.10, 1.8.9 and 1.12.2 (played with Forge, from Choose a version or in Forge profiles) and Fabric 1.16.5
- Mistly Client on 1.16.5 starts the game with Java 17, which the mod needs there
- New Servers tab: sponsors, Mistly's picks and more good servers, with their players online and message of the day. Copy an address, add a server to your list in every version, or Join to start the game right on it
- Profiles: tick several mods, resource packs or shaders to enable, disable, update or delete them together
- Installing a modpack can be cancelled while it downloads
- Servers and hotbars added in the official Minecraft launcher now reach Mistly at each game, and a new profile gets your options (keys, sound, graphics)
- Settings open on Game, and picking another section leaves Manage storage
- The Background setting now sets how visible the landscape at the bottom of Home is
- The Tabs setting only lists the tabs you can hide
- Choose a version says Forge for the Mistly Client versions played with Forge
- Fixed: the folder button next to PLAY opened the main folder instead of the chosen profile's
- Linux: copying text (console, server addresses) works, and the official launcher's folder is found in ~/.minecraft
## 0.4.8-beta.1
### Launcher
- New installer written for Mistly, Mistly-Setup: a welcome screen with the version, and when Mistly is already installed, Update or Repair, or Uninstall with the choice to keep your data
- Modpack files that CurseForge keeps for its website now download by themselves: Mistly opens their download pages one by one and moves each file into the profile as soon as it arrives
- Emotes have their own tab in the Wardrobe, next to Hats and Tags
- Choose a version groups the Mistly Client versions by family (26.x, 1.21, 1.20…), each one can be folded
- Profiles → Install a modpack only shows modpacks
- The same modpack can be installed several times: each install makes a new profile ("Name (2)", "Name (3)"…)
- A smaller launcher and installer
- Fixed: the Mist Wings were cut and badly placed on the character; the camera also steps back to show them whole
- Fixed: the selected Mistly Client version was not highlighted in Choose a version
- Fixed: the edition selector showed above Choose a version
- Fixed: your head at the top right could show square
- Fixed: the console's Send to the team button overflowed with the report code (the code now shows next to the title)
- The grass block is gone from Bedrock Home
## 0.4.7-beta.1
### Launcher
- New installer in Mistly's style: pick the folder, accept the terms, Install, then Launch Mistly
- Patch notes moved to a button in the top bar, next to Settings, which gets a new gear icon
- Java and Bedrock Home show their own pixel landscape at the bottom, fading into the page like Mistly Client and Horizon
- The console has a Close button, and its All / Warnings / Errors filters slide like the edition selector
- A game that writes hundreds of log lines per second no longer floods the console (the lines stay in the log file), and logs can be sent to the team once a minute
- Two launchers open on the same PC count as one player online
- Smoother opening and closing of the console and of the profile windows
- Fixed: the bottom profile cards on Home had different widths
- Fixed: the selected version was invisible in Choose a version; the rows are taller
- Fixed: Friends online and Latest news were cut off on Horizon Home
- Fixed: tags at the bottom of Discover cards could go past the card
- Fixed: on Linux, the window corners showed black and the logo flickered; the window is now square there
## 0.4.6-beta.1
### Launcher
- Friend requests: adding someone sends them a request, and requests you receive show under Pending on the Friends page, to accept or decline (needs one game with Mistly Client and a Microsoft account)
- The Launching screen shows its steps (Java, game version, libraries, sounds and textures, launch), the number of files and the download speed
- The loading screen follows the new design and says when Mistly checks for updates, with a tip at the bottom
- Patch notes have their own button on Home and a new page: the versions on the left, the notes of the one you pick on the right
- The console shows each line in columns (time, level, message), with warnings and errors highlighted, and Copy and Send to the team at the top
- The version choice only shows the versions of the edition you are on, one per line
- Java and Bedrock Home have a pixel landscape in the background, grey and white for Bedrock
- Home only shows your profiles at the bottom, and no longer the feature chips and the label above the title
- Profiles show their content (number of mods), and the second New profile button under the list is gone
- The window can no longer be made smaller than the size the interface is designed for
- Fixed: the green dot of Friends online showed even when nobody was online
- The Texture packs page and its pack editor are removed; resource packs can still be installed in a profile from Discover
- Fixed: the languages in Settings were too close together
## 0.4.5-beta.1
### Launcher
- Choose the colour of your Mist Wings like on the website: Mistly, Crimson, Amethyst, Jade, Gold, Shadow or Snow, or your own colours for the membrane and the bones
- Play the website's emotes on your character in the Wardrobe: Wave, Clap, Dance, Cheer, Facepalm and Hug
- The 3D cosmetics of the Mistly website are in the Wardrobe: Cloudly and the bunny ears on the head, and the Mist Wings on the back, worn on top of your cape. They are free for everyone for now
- Discover now has Maps from CurseForge: pick a profile and the world appears in its saves
- Fixed: the versions column of the modpack window was too narrow
- Fixed: your head went past its round frame at the top right, and so did your friends' heads
- Fixed: the edition selector (Mistly Client, Java, Bedrock, Horizon) showed in the Wardrobe
## 0.4.4-beta.1
### Launcher
- Mistly uses much less memory: the interface is now drawn by the processor (about 90 MB instead of 250 MB). Settings → Appearance → Hardware acceleration brings back drawing by the graphics card
- Discover shows mods, resource packs, datapacks and shaders too, not only modpacks: pick the profile to install them in
- Installing a modpack opens its own window: choose the version, see what it contains (Minecraft version, loader, download size, date), then follow the installation there
- Files a CurseForge author keeps off launchers are looked for on Modrinth first; for the others, Mistly watches your Downloads folder and puts them in the right place as soon as you download them
- The profile page, the console, the dialogs and the account choice follow the new design, and Home shows a Launching screen while a version installs
- Storage management opens as a full page in Settings, with one bar segment per category; Manage storage sits next to Clear cache
- The Wardrobe shows the Mistly cosmetics your account can wear, as the Mistly website gives them (including the ones offered to you)
- The edition selector (Mistly Client, Java, Bedrock, Horizon) only shows on Home
- New installs no longer get a "Mistly" offline account: the welcome makes you choose one
- Fixed: long tags and descriptions went past the bottom of Discover cards
## 0.4.3-beta.1
### Launcher
- Fixed: signing in with Microsoft failed with "The provided request must include a 'response_type' input parameter"
- The welcome has a 4th step, Sign in, with the new sign-in screen: sign in with Microsoft, or type a username to play offline. Players who never chose how to play see the same screen
- Friends: your friends on the left, the profile of the one you pick on the right, with their status and a Remove friend button
- Profiles are now a list with their loader, version and last game, and New profile shows the loaders as cards and the Minecraft versions as a grid
- The white pill of the edition selector (Mistly Client, Java, Bedrock, Horizon) now slides to the one you pick
- Fixed: the text of the telemetry lists went past the bottom of their cards, and the line between your account and the window buttons touched them
## 0.4.2-beta.1
### Launcher
- Security: Minecraft versions you already installed now get the library fixes Mojang publishes. Before, the launcher kept the version file it downloaded the first time, so a library Mojang replaced after a security issue (like the one fixed on November 24) stayed on the old version. At each launch the version file is now compared with Mojang's, downloaded again if it changed, and the new libraries come with it
- Discover, Wardrobe, Texture packs and Settings now match the new design: no more frame around the pages, bigger titles, sharp icons on Linux too, and wider margins
- Discover: one big search bar, the content type and source as pills, and results in cards of three columns
- Wardrobe: your character on the left, every cosmetic in one grid on the right, with All, Capes, Wings, Hats and Tags tabs
- Texture packs: square previews of each pack in a four-column grid, with Edit, export, folder and delete on each card
- Settings: the memory, background blur and parallel downloads are now set with pixel blocks, simple settings are grouped in one card, the game window size has presets (720p, 1080p…), languages show their code, and About lists the website, Discord, license and GitHub
## 0.4.1-beta.1
### Launcher
- New look: the Night theme. Black window, round buttons, white Play button, pixel-art scenes and the Geist font. Mist (light), Christmas and Halloween keep their own colors, and buttons, pages and menus now move smoothly
- New top bar: pick your edition next to the logo (Mistly Client, Java, Bedrock or Horizon), then Home, Discover, Wardrobe, Instances, Packs, Friends and Settings. Your account is behind your pixel avatar, and the window buttons sit at the right end
- Each edition has its own home page: Mistly Client (the default), Java vanilla, Horizon (Minecraft in Rust) and Bedrock, which starts the Microsoft Store version on Windows
- New Microsoft sign-in: the launcher shows a code, you type it on microsoft.com/link in your browser. Same on Windows and Linux, no more sign-in window or address to paste. Accounts you already added keep working
- First launch: a short welcome where you choose your language (English by default), accept the license, privacy policy and terms of use, and choose whether to share Mistly Telemetry
- Settings, redesigned: Game (game window size, start in fullscreen), Account (ask which account to use at launch), Appearance, Language, Downloads (what takes space in the game folder, pause downloads while playing), Privacy and About
- New installs start in English with the Night theme. Your current language and theme stay as they are
- New Discord tile at the top of the launcher: one click opens the Mistly Discord server
- Settings → About now shows your Mistly Client version and whether it is up to date, with an Update button that downloads the latest version right away instead of waiting for your next game
- Links now point to mistly.cc and to the renamed Mistly-MC organisation on GitHub
### Mistly Client (in game)
- Removed the damage indicators: showing the damage you deal over what you hit counts as cheating on servers
- The potions and totems counters keep their first slot where you placed it: each new kind of potion is added on its left, or on its right with the new "Right" option behind the module's gear. Before, a centred counter grew on both sides and its first slot moved
- New: Mistly Client for Minecraft 1.8.9 with Forge, for PvP. A movable HUD (FPS, CPS, ping, reach, combo, coordinates, clock, keystrokes, armor, potions), its editor on Right Shift, zoom on C, fullbright and the Misty cape. For now, download its jar from the Mistly Client release and put it in the `mods` folder of a Forge 1.8.9 profile: the launcher doesn't install it by itself yet
## 0.4.0
### Launcher
- Mistly Launcher is now available on Linux: download `Misty-0.4.0-linux-x86_64.tar.gz`, extract it and run `Misty`. Your Microsoft sign-in opens in your browser, then you paste the address of the final page in the launcher. Updates install themselves, like on Windows
- Updates are now verified before they install: the downloaded file must match its SHA-256 checksum and carry the Mistly team's signature. If either check fails, the file is deleted, nothing is installed and you get a message explaining why
- Your Microsoft accounts are better protected: their sign-in tokens are now kept in the Windows Credential Manager (on Linux, in your keyring) instead of a plain file that any program could read. Accounts you already added are moved over automatically when you start the launcher, with no need to sign in again
- Your accounts, settings and profiles can no longer be lost or left half written if the launcher or your PC stops while they are being saved
## 0.3.9
### Launcher
- Security fix for Java4Shell (CVE-2026-114938), a flaw in Java that lets a server run code on your computer as soon as it shows up in your server list or you join it: every game now starts with Java's fast Base64 decoder turned off (-XX:-UseBASE64Intrinsics), the fix recommended until Java is patched. Nothing to do on your side: update the launcher and restart your games
- Fixed: when Mojang updated a Java runtime, only the files that changed size were downloaded again, leaving a mix of old and new files (Java could then fail to load some of its own parts). Each file is now checked, and Java runtimes already updated that way are repaired at the next game
### Mistly Client (in game)
- Java4Shell: if the game was started without the protection (an older launcher, or another launcher) on a processor that is affected, the menu says so and a warning comes before the server list opens
## 0.3.8
### Launcher
- The Start menu and desktop shortcuts are now called Mistly (existing "Misty" shortcuts are renamed), and Windows shows "Mistly Launcher" in the Task Manager and the file properties
- Mistly Client is no longer built into the launcher: it is downloaded from GitHub (the Misty-Client releases) the first time a game needs it, and each new Mistly Client release reaches you without a launcher update
- Fixed: joining a server could fail with "Invalid session" when the launcher had stayed open for a long time. The Microsoft session is now renewed before a game starts if it would expire during the game
- Stopping a game with the console's Stop button, or closing it yourself (Quit, the window's X, Alt+F4), no longer counts as a crash: no crash report is sent and the console says the game was stopped or closed
- Mistly Client and Horizon work like the Minecraft versions: clicking a version or a build only selects it, and a "Choose …" button at the bottom confirms it. A Horizon build is downloaded when you press PLAY, with the progress shown in the PLAY tile
- Lighter on your PC: the animated landscape pauses while the launcher is in the background, minimized, or while a game runs, so it no longer keeps redrawing behind the game
- Lighter on your PC, again: the animated landscape is now redrawn 30 times per second instead of at every screen refresh (up to 144 on fast monitors), with the same slow drift on screen
- Skin tab: the 3D character pauses like the landscape (launcher in the background, minimized, or a game running); it used to keep rendering behind the game. It also uses less processor while it is on screen
- While a game runs and you are not looking at the launcher, the launcher switches to Windows efficiency mode and gives its unused memory back to Windows, so the processor and the memory go to the game. It returns to normal as soon as you come back to it
- Console: uses less memory (the last 5,000 lines of each game are kept instead of 10,000, and they are no longer held twice while the console is closed). The full log is still written to the game's log file
- Browsing mods, modpacks and texture packs for a long time no longer keeps every icon in memory
- Mistly Client updates: before a game, the launcher checks the latest Mistly Client release again if it has been open for a while, and downloads the mod again if the copy it kept does not match the release
- Play page: next to the latest news, a new pill shows how many Mistly players are online right now (and how many are in game), updated every minute
- Version picker: Mistly Client and Horizon now look like the Minecraft versions, with their versions or builds on the left and the banner and the Choose button on the right
- Skin tab: the "Equipped: you see it in game…" message is gone (the warning without Mistly Client stays)
- Friends: the remove button is always shown; it used to vanish as soon as the mouse reached it
- The PLAY tile no longer shifts when the Cancel tile replaces your account during a download
- The Mistly Client panel of the version picker drops its feature cards, so its buttons stay in view
- Misty is now called Mistly: the new name shows everywhere in the launcher (title, logo, loading screen, texts in every language) and in the installer. Your data, profiles and shortcuts stay where they were, and updates keep working
- New: select log lines in the console and copy them. Click a line, drag or Shift+click to select several, then press Ctrl+C or the copy button; Ctrl+A selects everything
- Fixed: on some setups the bottom bar (profile, Play, account) was cut off at the bottom of the window
- Fixed: the MISTLY logo and the news pill on the Play page trembled while the mist drifted behind them
- Texture pack cards: Edit, Export, Open folder and Delete are now always shown at the bottom of the card (the buttons that appeared on hover vanished as soon as the mouse reached them)
- Fixed: a pack imported from Modrinth or CurseForge stayed marked Imported in Browse after you deleted it
- Settings: the allocated memory is shown once, next to its slider, and the line under the selected tab is centered
- New layout in tiles, all aligned on one grid with the same gap everywhere: the Misty logo, a top bar with the tabs (Play, Skin, Profiles, Release notes, Texture packs, Friends), a column with Quick play and each of your profiles (one click picks it), the page in the middle (on Play, the Misty landscape in a large frame with the MISTY logo, and the latest news in a small pill). A barely visible mist drifts over the landscape, and a launch bar at the bottom with Settings, the version or profile, a Play tile in Misty blue, your account with a white cloud when online or a grey one when offline, and your avatar. The console has its own tile at the top right
- First launch: the screen is split in two to choose how you play, Premium (sign in with Microsoft) or Offline (just a username)
- The version picker and the settings open in the middle of the window instead of over it: the page clears and the version posters fall in one after another. Clicking the version tile again closes the picker
- Redesigned settings: the categories are tabs at the top (Appearance, Language, Accounts, Memory, Behavior, Resources, Troubleshooting) and each setting is its own tile, two per row, with the search next to the category description
- The Blur effects switch is gone from the settings (the window no longer blurs behind them); the background blur slider stays
- Fixed: the drifting mist and the shadow under the character showed hard straight edges
- The tooltip of the game folder button opens below it
- Smoother controls everywhere: Misty blue switches whose knob grows on hover, thinner sliders with a gradient and a ringed knob, fields with a blue focus ring, squarer buttons and cards
- Redesigned Skin tab: the character fills a tall tile on the left; on the right, your player card (Classic and Slim side by side, sign in or apply); My skins sits as a column of heads in the scene, under Front / Side / Back and one slot per cosmetic (cape, wings, tag, hat) showing what you wear. Hover the character to see which parts you can change (they light up in blue, with their name next to the cursor), and click directly on it (the head for hats, the cape itself for capes, the wings for wings, your name above the head for tags), or on a slot, and the list of what can go there shows on the side while the camera turns to that part. The categories that are not available yet are gone
- Clicking a tab (or your avatar) while the settings or the version picker are open closes them and opens that page
- New tags: styles for your name above your head (Classic or Cloud), previewed on your own name. They are saved and passed to Misty Client with your other cosmetics
- A Reset button next to Rotate in the Skin tab brings the character back to the front view, and going back from a cosmetic list does the same
- Modpack profiles show their logo in the profile column on the left
- Cleaner, easier to read interface everywhere: small labels and badges use the regular font instead of the pixel one (which stays for the big titles), no text is smaller than 11 px, cards are more opaque on the light sky, and long texts are cut with … instead of spilling out of their button (checked in every language)
- Scrollbars, lists and fields follow Misty's theme (Mist or Night) instead of the Windows one, and "Sync with Windows" now follows Windows when you switch its mode while Misty is open
- The minimize, maximize and close buttons stay on top of every window (version picker, settings, console, dialogs), which leave them room
- Profile names and version numbers show as typed instead of in capitals
- Your server list and saved hotbars are now the same in every version and profile: add a server once, find it everywhere. The first time, the lists of your profiles are merged (no server is lost) and the servers of the official Minecraft launcher are imported. Can be turned off in Settings → Behavior
- Redesigned Skin tab: the character in the middle, your player card and My skins on the left (the heads of the last skins you wore or tried; click one to bring it back, then Apply), and the cosmetics in a strip at the bottom that scrolls sideways
- Redesigned version picker: one poster per update with its pixel-art picture, and on the right the chosen update with its versions, the mod loaders and a single button that says what you pick ("Choose 1.21.4 · Fabric"). Misty Client and Horizon are now filters next to Releases and Snapshots
- Redesigned profiles: one tile with a header (title, number of profiles, Import, Install a modpack, New profile), the loader filters, then a grid of cards that fills the width. Each card shows the picture of its Minecraft version, its version, loader and a Modpack label; Play, Manage and Delete show on hover. Modpacks open in the same tile, with a back button
- Redesigned release notes in two tiles: on the left every version with its picture, date and Latest or Beta label; on the right the chosen version with a banner (picture, number, date, number of new features and fixes, View on GitHub), filters (new features, fixes, launcher, Misty Client) and its notes
- Redesigned texture packs: a Get started banner, cards that show the textures you changed, and New: import a resource pack you already have (.zip) to edit it in Misty
- The Texture packs page is one tile like Profiles: its title with the number of packs, Import and Create at the top, and cards that fill the width of the window
- New: Browse in Texture packs searches Modrinth and CurseForge for resource packs and imports the one you pick into your packs, ready to edit. Packs in the new pack.mcmeta format (Minecraft 1.21.9 and later) can now be imported, and pack descriptions no longer show Minecraft color codes
- The Get started banner of Texture packs no longer has floating blocks
- Profile cards: Play, Manage and Delete are now always shown at the bottom of the card, next to the last game, instead of appearing over the picture on hover (they disappeared as soon as the mouse moved onto them)
- Redesigned console: it opens as a large tile under the top row, which stays usable. The Logs tile opens and closes it, and a tab closes it too. Fixed: two sets of window buttons showed at the same place while the console was open
- Friends: the message after adding a friend goes away after a few seconds, or as soon as you type another username
- Settings: New search field that finds any setting, and a live preview of the launcher at the top of Appearance that changes with the theme, season and blur
- New: the Friends page works. Add friends by their Minecraft username (their head shows on their card) and see who is playing with Misty Client right now; the list refreshes every minute while the page is open. The online status uses the Misty network sign-in that Misty Client keeps after you play once with a Microsoft account
- Fixed: heads of old 64 × 32 skins no longer show as a black square
- New loading screen when the launcher starts, the same as Misty Client's in game: the night landscape scrolling by, the Misty cloud and name in pixel art, and a blue progress bar. With the Mist (light) theme it shows the same landscape by day
- New Sidebar settings (Settings → Sidebar): choose which tabs show in the sidebar (Skin, Profiles, Release notes, Texture packs, Friends, game folder). Hidden tabs leave their place to the others
- Redesigned release notes: the versions are listed on the left with their date and a Latest or Beta badge, and the notes of the chosen version show on the right, grouped by Launcher and Misty Client, with NEW and FIX labels and a link to the release on GitHub
- Fixed: with a profile selected, the home page stayed on "Loading versions…" after the launcher started
- Redesigned settings: each category opens with its own header, and the settings are grouped in cards with room around them, so no button or switch sits against an edge anymore
- New language: Portuguese (Portugal), with its flag in the language selector
- Fixed: Misty pinned to the taskbar (or its Start menu and desktop shortcuts) no longer stops working after an update. Shortcuts now point to a launcher whose path never changes (`Misty.exe` next to the version folders), which starts the newest version. Existing shortcuts and pins are redirected to it automatically, and the Misty window and its pin share one taskbar button

### Mistly Client (in game)
- Fixed: joining a server could rarely be refused because Mistly's account check ran at the same moment
- Misty Client is now called Mistly Client: the main menu, loading screen, settings, HUD editor and every text in game show the new name. Your settings and cosmetics are kept
- New Reach module: the distance of the last player you hit, in blocks (from your eyes to their hitbox). The farther the hit, the redder (green up to 2 blocks, yellow around 2.6, red at 3); the colour can be turned off in the module settings
- The ping module changes colour with your ping: green under 80 ms, yellow under 150 ms, orange under 250 ms, red above. The colour can be turned off
- The ping module shows your ping right away when you join a server and refreshes it every second: Misty now measures it itself instead of waiting for the player list, which the server only updates every few seconds
- New Combo module: the players you hit in a row without being hit back. Made for combat since 1.9: only hits that land count (the target gets hurt), not clicks spammed during the cooldown or on an invulnerable player. Being hit, or 3 seconds without landing a hit, ends the combo
- HUD modules with their own settings have a gear before their switch in the Misty settings: click it to set the module up (for example, turn off the colour of the ping)
- New Hitboxes option (Misty settings, HUD category): shows the hitbox of the entities around you, like F3 + B, without opening F3
- Fixed: dragging the character in the Misty menu and the wardrobe turned it the wrong way
- Fixed: joining a server could fail with error 429 (too many requests at Mojang). To show your Misty badge and cosmetics, Misty Client proves your account to Mojang, the same way the game does when it joins a server, and Mojang refuses an account that does it too often. Misty Client now keeps its Misty session between games instead of proving the account at every start, waits 20 seconds after the game starts and 30 seconds after a server join begins, and no longer retries in a loop when the Misty site refuses it

## 0.3.8-beta.2
### Misty Client (in game)
- Misty Client now runs on Minecraft 1.21.11, 26.1, 26.1.1, 26.1.2, 26.2 and 26.3. Pick one in the Misty Client section of the version picker
- Modpacks that ship an older Fabric Loader no longer crash with Misty Client: it now asks only for the loader it really needs (0.17.3 on 1.21.11, 0.18.4 on 26.1 and 26.2, 0.19.3 on 26.3)
- If a part of Misty Client does not fit a Minecraft version, only that feature is turned off: the game no longer crashes
- Old Misty Client files are cleaned up: at each start, Misty looks at every Misty Client jar in the profile's mods, keeps only the newest one for this Minecraft version and deletes the others
- New Music module: the song playing on your computer (Spotify, Deezer, a browser…) with its cover, artist and progress, read from Windows by the launcher. Nothing to sign in to
- New cosmetics: Cloudly, a little cloud floating over your head (worn with a cape), and the early player cape, kept for the first Misty players. Equip them in the Skin tab or the in-game wardrobe; the other Misty players see them
- The Misty cloud now shows in the name above the Misty players' head, and a new option shows your own name tag in third person (F5)
- Zoom: new "Reset zoom" option (on by default): the mouse wheel only changes the zoom while the key is held, the next zoom starts from your level again
- Fixed: the modules of the HUD editor could not be moved on Minecraft 26.3 (a left click was taken for a right click), and the CPS module counted the left clicks as right clicks

### Profiles
- New "Export the modpack" button on a profile: saves it as a `.mrpack` file (mods, configs, resource packs, shaders and options, without the worlds) that Misty, the Modrinth App and Prism can import. Misty Client goes with it when its box is ticked
- New "Misty Client" box next to Content and Discover on Fabric profiles of a Minecraft version Misty Client runs on: ticked, the mod is added to the profile; unticked, it is removed. Each profile keeps its own choice
- The "Misty Client" setting moved to Settings › Troubleshooting: it now chooses whether the box is ticked by default

### Home and versions
- The Misty Client versions of the version picker wrap onto several lines instead of pushing the panel off the window

### Skin studio
- The 3D preview draws about four times faster

### Discord
- The small image of the Discord status is now your player head

## 0.3.8-beta.1
### Misty Client (in game)
- New Zoom module: hold C to zoom in, the mouse wheel zooms more or less, the mouse turns slower while zoomed. Smooth by default, the key can be changed in Options › Controls
- New Fullbright module: everything is lit, caves, nights and the Nether. Turn it on in the Misty settings, or give it a key in Options › Controls
- The Singleplayer, Multiplayer and Options menus (and every menu outside a world) now have the Misty landscape behind them, with Misty buttons, sliders, text fields and tabs
- Misty settings redone: categories on the left (General, HUD, Zoom, Fullbright, Cosmetics) and a live animated preview of each one
- The Misty settings can also be opened from the classic Minecraft menu (top right), so the Misty menu can be turned back on
- HUD editor: dragging a module now follows the mouse
- New main menu: the launcher's night landscape scrolling behind (stars, moon, mountains, mist), the entries along a glowing path with custom blue icons, and you in 3D on the right with what you wear, your head following the mouse
- New wardrobe, laid out like Essential's: categories on the left (capes now; hats, wings, pets and emotes coming), the cosmetics in the middle, your outfit in 3D on the right. A cosmetic equipped in game is kept by the launcher
- New Misty loading screen instead of Mojang's red one: the same landscape, the Misty cloud and a blue progress bar
- New "Misty" versions at the top of the version picker, above Horizon: pick Misty 26.3 and play, Misty starts Fabric with Misty Client for you (even when the in-game setting is off). The choice is kept for the next start
- New: Misty now comes into the game, like PvP clients. Misty Client is a mod built into the launcher, installed on its own in **Fabric 26.3** profiles (nothing to download, switchable in Settings)
- Misty main menu instead of the Minecraft one: the cloud, your account, and the same entries as before
- HUD: FPS, ping, clicks per second, coordinates, keystrokes, armor and clock. Press Right Shift in game to arrange it: drag a module to move it, click to turn it on or off, scroll to resize
- The Misty cloud shows in front of the Misty players, in the player list (Tab) and in the chat
- The Misty cape and elytra of the Skin tab are now really equipped: you wear them in game, the other Misty players see them, and your choice is kept. Equip one while the game runs and it appears right away
- To recognize each other, the game proves your Microsoft account to the Misty site the way it does to a server (your Minecraft token never leaves the game) and tells it you are online and what you wear. "Misty network" in the in-game Misty settings turns this off

### Modpacks
- Modpacks can now be updated: a new button on a modpack profile lists its versions (the installed one is marked) and switches to the one you pick. The modpack's mods and configs are replaced, your worlds, options and the mods you added yourself are kept
- An imported modpack file (`.mrpack` or CurseForge `.zip`) is recognized on Modrinth or CurseForge when it is published there, so it can be updated too
- Files that CurseForge authors don't allow apps to download are now looked for on Modrinth (the exact same file first, then the project with the same name for your Minecraft version and loader). Only those that can't be found are left to download by hand

### Profiles
- The filters of a profile's content (All, Mods, Resource packs, Datapacks, Shaders) now show how many items each one holds, for example "Mods (12)"
### Home and versions
- New "Cancel" button while a version downloads, for when the wrong version was started by mistake
- Version picker: turning off every version type no longer empties the list (the last type stays on), and the "no version" message no longer covers Horizon

### Skin studio
- Opening a skin file picks the right arm model on its own: slim (Alex) or wide (Steve)

### Online players
- Misty counts the players online: while it is open, it sends an anonymous signal every minute (a random id drawn at each start, and whether a game is running). The total is public at `misty-launcher.online/api/online`

### Texture packs
- You can now create texture packs for Minecraft 1.0 to 1.5.2 (before 1.6): the original textures are extracted from the game, they are sorted in the editor like the other versions, and the exported zip uses the old layout (textures at the root, description in pack.txt)

## 0.3.7
### Game console
- New console over the launcher, like PvP launchers: the game's logs live, colored by level (info, warnings, errors, Misty's own messages), for Minecraft and Horizon
- Minecraft's XML logs are turned into readable lines (`[12:34:56] [Render thread/INFO]: …`), with the full stack trace of each error
- Filters (All / Warnings / Errors) with counters, search, auto-scroll that stops when you scroll up and a "Follow" button to come back down
- Copy the logs, open the logs folder, or stop a game that froze
- "Send logs": sends the last lines of the game and gives you a report code (copied for you) to share on Discord to get help
- Opens when a game starts (can be turned off in the settings), and on its own when a game crashes
- New LOGS button next to PLAY, in the same style, to open it anytime
- Follows the theme: light with the light theme, dark with the dark theme

### Several games at once
- PLAY is available again as soon as a game starts: run several Minecraft versions, profiles or Horizon builds at the same time
- The console splits the screen: one panel per game (side by side, 2 × 2 for 4 games, up to 3 × 2), each with its own state, counters and buttons. Maximize one panel with a double-click or its button
- Each game keeps the account that was picked when PLAY was clicked, even if you switch accounts while it downloads
- Microsoft and offline accounts are now in a single list on the home page: pick one, play, pick another, play again. The button next to it adds another Microsoft account

### Quilt
- New mod loader: Quilt can now be picked in the version picker and in the profile creation, for every Minecraft version from 1.14 on that Quilt supports
- Quilt modpacks are now supported: Modrinth modpacks (`quilt-loader`) and CurseForge modpacks install and launch with the right Quilt version. Before, CurseForge Quilt modpacks were refused as an unsupported loader
- Misty picks the latest stable Quilt loader by default and skips beta and release candidate builds
- Quilt profiles also load Fabric mods, so Modrinth and CurseForge searches show both
- Fix: Quilt crashed on recent Minecraft versions because an old loader was picked. Misty now picks the highest stable Quilt loader

### Modpacks and profiles
- New "Import a modpack" button on the Profiles page: pick a Modrinth `.mrpack` or a CurseForge `.zip` file and Misty creates a profile from it, with its mods, configs and the right mod loader
- The profile takes the name written in the modpack. Mods that CurseForge authors don't allow apps to download are listed so you can get them by hand
- A clear error message when the file is not a modpack, and a half-created profile is removed if the import fails
- Mods, resource packs, shaders and datapacks added by hand to a profile's folders now show up right away in the profile, without reopening it

### Updates
- New update window with a progress bar: percentage, MB downloaded and the source, then unpacking and restart
- If GitHub is down or out of quota, updates now come from the Misty website, which keeps a copy of the latest version
- The downloaded update is checked (complete file, right version) before it is installed
- New setting "Pre-release updates" (Settings › Troubleshooting): also get the beta and pre-release versions published on GitHub

### Logs and telemetry
- Misty now keeps its own log (`logs/misty/launcher.log`) and a log file for each of the last 10 games, with a "Misty log" button in Settings › Troubleshooting
- Optional anonymous telemetry, asked once and switchable in the settings: Misty version, Windows, RAM, games started, crashes with their last log lines (username, folders and tokens removed). Never your account, password or email

### Fixes and changes
- Horizon no longer opens a black console window on some PCs
- Version picker: the mod loader row no longer overflows the window on small screens, and the Done button stays inside
- Skin studio: removed the "Wave" animation

## 0.3.6
### Horizon
- Fix: Horizon builds failed to start with "unrecognized argument: --launch-api". Misty now works with every Horizon build: stable versions (v0.2.x) and the latest nightlies
- Fix: Mojang republished the Minecraft 26.3 files, which Horizon refused. Misty now downloads the exact version Horizon expects
- Horizon can be played without a Microsoft account: with an offline account, the game starts offline under your username. With a Microsoft account, you are still signed in and can join online servers
- Clearer error messages when Horizon can't start (only the useful line, not the whole help text)

### Skin studio
- Clicking a cosmetics category turns and zooms the camera onto what it dresses: the back for capes, the head for hats, the shoulder for pets, the name tag for tags…
- Zoom in and out with the mouse wheel. Double-click, Front / Side / Back or Rotate bring back the full view
- New hand cursor on the character: open hand on hover, closed fist while you turn it
- The Misty cape and elytra tiles now show their real texture, like the Mojang capes
- Nothing moves by itself anymore: no more floating character, breathing halo, fireflies or drifting buttons
- Removed the NameMC profile link

### Version picker
- Each update banner now has its own landmark: trial spawner (1.21), cherry tree (1.20), the Warden (1.19), snowy cliff (1.18), amethyst and axolotl (1.17), Nether portal (1.16), bee nest (1.15), village house (1.14), dolphin (1.13), colored concrete (1.12), woodland mansion (1.11), polar bear (1.10), End city (1.9), ocean monument (1.8) and Ferris the crab for Horizon
- Large banners now show the ground and the landmark
- Removed the mod loader filters at the top (Fabric, Forge…): the mod loader is still chosen at the bottom of the picker

### Friends (preview)
- New Friends page in the sidebar: add a friend by username, Online / All / Requests tabs, and a chat. It is only the interface for now: friends and chat are coming soon

### Launcher
- Release notes in the launcher now show only the releases published on GitHub
- Offline accounts added in the settings show up right away in the account list next to Play
- Removed the floating particles and their setting
- Removed the Versions tab from the settings: the version picker has its own filters
- Removed the "Reload the version list" button from the home page
- Texture packs: the empty page is centered, like the profiles page
- Removed the small hover animations on the sidebar icons and buttons
- Fix: a Misty shortcut pinned to the taskbar or the Start menu stopped working after an update. Misty now repairs it on startup
- Misty.exe and the installer are now signed with the ENDERR.WIN certificate (self-signed for now, so Windows SmartScreen may still show a warning)
- The old C# version was removed from the repository

## 0.3.5
### New look
- New settings window inspired by the Modrinth App: it opens as a popup over a blurred background, with categories in a sidebar
- Night theme based on the Misty website, and smoother animations everywhere in the launcher
- The window can now be resized and maximized, and the layout adapts to large windows
- New cloud logo, replacing the grass block
- The pixel landscape of the Misty website is now the launcher background, with a blur you can change in the settings (2 by default)
- Seasonal themes: Halloween and Christmas decorations appear automatically 3 days before and after the holiday
- Loading screen at startup, and faster switching between tabs
- Latest news card on the home page
- Lighter launch bar at the bottom of the home page, with a blue Play button and a simpler version card (for example "26.3 VANILLA")

### Version picker
- New full-size version picker, inspired by Lunar Client: versions are grouped by update (1.21 Tricky Trials, 1.20 Trails & Tales, 26.x...), each with its own pixel-art banner
- Filters at the top for releases, snapshots, betas and alphas, and for the mod loader (Vanilla, Fabric, Forge, NeoForge, OptiFine...): only the compatible versions are shown
- Search bar to find a version quickly
- Profiles tab inside the picker, to launch one of your profiles directly
- Fix: the text in the update banners no longer moves slightly

### Horizon (Minecraft rewritten in Rust)
- Misty can now play Horizon (playhorizon.dev), an open source (MIT) rewrite of Minecraft: Java Edition 26.3 in Rust. It is not official
- Horizon is pinned at the top of the version picker, with the same layout as the other versions: a banner, then its builds
- Builds come straight from Horizon's GitHub releases. Nightlies and stable versions can be filtered, and you can install several builds and choose which one to play. The Horizon launcher is not needed
- Click a build to download it (the chip fills up while it downloads), then click it again to select it. Installed builds can be deleted
- The first launch installs Minecraft 26.3 and its Java, then prepares the build once. Horizon needs a Microsoft account that owns the game

### Skin studio
- The Skin page has been rebuilt like the shop on the Misty website, with a live 3D renderer: drag the character to turn it, with tilt and inertia
- Animations: Idle, Walk, Run, Fly, Wave and Crouch (the character sneaks and stands back up), all smoother than before
- The cape moves with the character
- Misty capes and elytra can be tried on, the cosmetics shop is coming soon
- Your name tag is shown above the head, with a new Tags category
- New Skin button in the sidebar
- Fixes: the Fly animation was upside down, the hand went into the head while waving, Run moved diagonally and stayed leaning forward, the elytra were not spread enough while crouching, the wings were invisible from below, and a grey block stayed after removing a cape

### Profiles and modpacks
- The "Install a modpack" and "New profile" buttons now have the same size, and so do the buttons in the search results (Install, Create profile)

### Discord
- Discord Rich Presence with the Misty logo, a status for each page of the launcher, the version you are playing and "Playing as" with your username

### Other
- README with a screenshot gallery and the themes

## 0.3.4
- "Check for updates": only the two arrows now spin while Misty is searching, the button keeps its size so nothing moves around it anymore
- Removed the white vertical line between the account and the profile on the home page
- The default offline account created at the first launch is now called Misty
- Skin tab: the skin and the capes are loaded in the background at startup and kept on your disk, so the tab opens instantly and switching capes is immediate (the cape change is shown right away and sent to Mojang afterwards)
- Skin tab: the character preview is computed on all CPU cores, and a full 3D Steve is shown when you are not signed in
- When Mojang limits the number of requests, Misty keeps showing your last known skin and capes, tells you with a message, and checks your setup again by itself as soon as the limit is lifted
- The head of your account on the home page now comes from your saved skin instead of an external website
- Changing capes quickly no longer triggers Mojang's request limit: only the last chosen cape is sent, Misty retries by itself if Mojang asks to wait, and a clear message replaces the raw error
- Skin tab: the cape now hangs slightly diagonally behind the character, like on NameMC, and Front / Side / Back buttons under the preview turn the character to that view. Walk and Elytra buttons sit at the top right of the preview: the character walks with legs and arms swinging in opposition, and the wings use your cape texture. Front, Side and Back take the shortest way round, and Side shows the other side
- New "Manage storage" window in the settings: lists what can safely be deleted (Minecraft versions one by one, libraries, assets, Java, downloads, cache, logs and crash reports) with the size of each, detects leftovers and incomplete versions, and explains what happens before deleting. Worlds, instances and other personal data are never touched

## 0.3.3
- Misty now uses the new GitHub repository (Misty-MC/Misty) to look for updates: this version keeps your updates going without reinstalling
- New "Check for updates" button in the settings (About card)
- Several Microsoft accounts: add as many as you want, switch from the home page or from the settings, and forget one without losing the others
- Modpacks: Misty now lets you pick the version to install (Modrinth and CurseForge) and asks for a confirmation before creating the profile
- English is now the default language of the launcher (you can change it in the settings: English, French, Spanish, Italian, Russian)
- New cloud logo, used for the app icon and the sidebar
- The settings button moved to the bottom of the sidebar
- Skin tab: a full 3D Steve is shown when you are not signed in, instead of just a head
- The account head on the home page now uses your real skin when you are signed in with Microsoft
- Fix: dropdown lists no longer open on top of their own button when there is no room below, they open above it
- Fix: the dark background behind the new profile, new texture pack and modpack loading dialogs now covers the whole window
- The empty profile list is now centered, without an icon
- Removed the "experimental" popup when opening texture packs
- The installer license now shows the correct year and name

## 0.3.2
- New SKIN tab on the home page, next to PLAY (vertical text on the far right): change your skin and your cape from the launcher
- The character preview is now a real 3D model: drag it to turn it around and see your cape from behind
- Skin change: pick a PNG file (64x64 or 64x32), choose classic (Steve) or slim (Alex) arms, and it is sent straight to your Microsoft account; the chosen skin is previewed before sending
- Capes: every cape on your account is shown with a clear preview, 4 per row, one click equips it and None removes it
- The account badge on the home page shows the new head as soon as the skin is changed
- The tab needs a Microsoft account (otherwise a message offers to sign in) and is translated in every language
- Added new languages: Spanish, Italian and Russian, with their flags in the language selector

## 0.3.1
- Rounded window: the app background now follows rounded corners, with crisp edges on every side
- Improvement: the version selector (main menu) opens on the chosen version instead of going back to the top of the list, which makes it easy to pick the version just before or after
- Fix: every drop-down list now behaves the same way (profile, mod loader, …)
- Fixed minor display bugs
- Fixed OptiFine on the latest versions

## 0.3.0
- Much lower RAM usage of the launcher

## 0.2.4.3
- Separate the modified textures from the template
- Added the language selector
- The whole interface is translated (French / English), including messages and dialogs; changing the language applies immediately
- Windows installer (Misty-Setup.exe): no administrator rights needed, installs .NET 10 if required, Start menu / desktop shortcuts
- Redesigned texture pack editor: categories with counters, clearer tools and colors, recent colors, pack icon, export from the editor
- Editor: fast strokes no longer leave gaps, a single undo per stroke, shortcuts (Ctrl+Z/Y/S, B, E, G, I), zoom with Ctrl + wheel
- Editor: a texture modified in Paint.NET is reloaded automatically, the current texture is saved when leaving the page
- Packs: correct pack_format for versions before 1.14 and after 1.21.9, clear message for versions that are too old
- Fixes: Discord Rich Presence (a single client, the option is respected everywhere), PLAY button that stayed in French, "experimental" warning shown only once

## 0.2.4.2
- Improved the texture pack editor

## 0.2.4.1
- A profile can be deleted directly from the profile list
- Fix curseforge key 
- Added resource pack editing (Experimental)
- Rich presence can be turned off

## 0.2.4
- CurseForge in addition to Modrinth: choice of the platform in the browser (mods, resource packs, datapacks, shaders, modpacks)
- CurseForge modpacks: the files whose authors keep them to the CurseForge website are listed, with their page to open
- Profiles (instances): each one has its version, its mod loader and its own game folder; the profile is chosen from the home page
- Modrinth browser in each profile: mods, resource packs, datapacks and shaders, with dependencies installed
- Content of a profile: enable / disable, delete, identification of files added by hand
- One-click install of Modrinth modpacks (.mrpack)
- Offline usernames become "offline accounts"
- New WPF interface: sky background, frosted glass cards, pixel font titles, smooth animations
- Side navigation Play / Options / Release notes, built-in dialogs
- Redesigned options: profiles as pills, RAM slider, switches for the versions and the shortcut
- Skin head shown next to the account, download progress in the PLAY button
- The update is no longer offered when the GitHub release is older than the installed version
- Added the Quilt mod loader
- Project reorganized: `src/Misty` with `Forms/` and `Services/`, renamed forms (`MainForm`, `SettingsForm`, `ChangelogForm`), renamed controls
- Fixes: the shortcut is created again after an update, the snapshot/beta/alpha options apply even with a premium account, migrating `C:\TEXT` no longer deletes the old folder when the copy failed
- Added the README and the CHANGELOG

## 0.2.3.9.5.1
- Computes the size of the folder, which can now be emptied

## 0.2.3.9.5
- Changed the save folder (`C:\TEXT` → `%LOCALAPPDATA%\Misty`)