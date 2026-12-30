<p align="center"><img src="resimler/afis-en.jpg" alt="Adareva: an island at the top of your screen, a dock below, a video wallpaper behind and a phone as a sensor screen" width="100%"></p>

<p align="center"><a href="https://github.com/NoThing2LoseTR/adareva"><img src="resimler/dil-tr.svg" alt="Türkçe oku" height="46"></a></p>

<p align="center">
<a href="https://github.com/NoThing2LoseTR/adareva/raw/indir/Adareva-Setup-0.0.5.zip"><img src="resimler/indir-windows-en.svg" alt="Download for Windows" height="58"></a>
&nbsp;
<a href="https://github.com/NoThing2LoseTR/adareva/raw/indir/Adareva-CachyOS-0.0.5.tar.gz"><img src="resimler/indir-cachyos-en.svg" alt="Download for CachyOS" height="58"></a>
</p>

<p align="center"><a href="kilavuz/Adareva-User-Guide.pdf"><img src="resimler/kilavuz-en.svg" alt="User guide (PDF)" height="58"></a></p>

# Adareva

A small island lives at the top of your screen. It shows the time and the song that is playing; rest the pointer on it and it opens into your music, notes, files, apps, quick settings and the state of your PC. A dock can sit below, a video can play behind your windows, and an old phone can become the PC's sensor screen.

It is one light program written in Rust, for **Windows 11** and for **CachyOS** (KDE Plasma 6). It is free, open source, has no account and sends nothing about you anywhere.

<p align="center"><img src="resimler/video-en.webp" alt="Scenes from the video" width="100%"></p>

<details>
<summary><b>Watch the whole video, with sound</b> (1 minute 38 seconds)</summary>

https://github.com/user-attachments/assets/6220e331-e13c-433e-8878-ac67e93e8381

<p align="center">It starts muted; the speaker on the player turns the sound on. <a href="https://github.com/NoThing2LoseTR/adareva/raw/indir/Adareva-Promo.mp4">Download it in full size (48 MB)</a></p>

</details>

If something doesn't work on your PC, tell us from **Settings → Report a problem** or [here](https://github.com/NoThing2LoseTR/adareva/issues).

<p align="center"><img src="resimler/ada-en.jpg" alt="Tabs of the island: music, search with AI assistants, quick controls, files, task manager and notes" width="100%"></p>

<p align="center"><img src="resimler/pencere-en.jpg" alt="Four windows: task manager, its history since day one, the video editor and disk space" width="100%"></p>

## What is in it

| | |
| --- | --- |
| **Music** | The playing song with a line that moves to its sound, in seven drawings. Synced lyrics if you turn them on. |
| **Search and AI** | Apps, files, settings and sums in one field; ChatGPT, Claude, Gemini and others one click above it. What you type can be asked to them too: choose which one at the end of the field. |
| **Files** | Drop a file on the island: it shows what it can become and what else can be done with it. About 200 formats; make it smaller, join, split into pages, turn, take the location out of a photo. It all happens on your own PC and the original never changes. A shelf for things on their way elsewhere, and screenshots. |
| **Video editor** | Drop a video on the island: crop it, trim it, turn it, take its sound out, pick a size from 4K to 720p. There are ready settings for places like YouTube and e-mail, and it saves as MKV, WEBM, GIF, MP3 and some 80 other types. A video you only trim keeps its picture untouched. |
| **Quick controls** | Sound, each app's own volume, brightness of every monitor, Wi-Fi networks, Bluetooth devices, night light. |
| **Modes** | Game, Work and Saver: power, notifications and videos change with one press, and everything goes back when the mode ends. When a laptop goes on battery, it asks about Saver. |
| **Notes, tasks, calendar** | "Pay the bill tomorrow" goes to tomorrow by itself. |
| **Task manager** | Processor, graphics card, memory, disks and network, and what uses them. It has a **history** too: go back to any day since you installed it and see what wore your PC out and what was written to its disk. On Windows it also opens in its own window. |
| **Maintenance** | Cleaning, repairs, updates, a virus scan and settings; you choose what is done, and it ends in a single report. **Disk space** shows what filled your disk: the largest file on top, with a map of the folders. |
| **Screen time, clipboard, notifications, weather, timers, apps** | Each a tab; turn off the ones you don't need and put the rest in your order. |
| **Video wallpapers** | A different one on each monitor, or ready pictures with a new one every day. They stop by themselves behind a game or a full window, and while a laptop runs on its battery. |
| **Dock** | An island of its own for your windows, or your usual taskbar: your choice. |
| **Settings** | Type what you need, in your own words, in the box on the left: it finds the setting, lights up its row and lists the guide's page too. |
| **Phone sensor screen** | See below. |

**[User guide (PDF)](kilavuz/Adareva-User-Guide.pdf):** everything from installing to the sensor panel in one document, 53 pages with pictures. Arrows show where to press.

On CachyOS it is part of KDE Plasma 6: the island, the dock and the video wallpaper sit on your own desktop, and removing Adareva brings your old panels back.

<p align="center"><img src="resimler/kde-en.jpg" alt="Adareva on CachyOS: the island opened on a KDE Plasma desktop with a video wallpaper" width="100%"></p>

## An old phone as a sensor screen

Plug an unused Android phone into the PC, or scan the QR code with a phone, a tablet or an iPhone on your home Wi-Fi: it shows temperatures, load, fans, memory and (on Windows) the frame rate, in four looks that fit a screen of any size. The screen goes dark when the PC sleeps or shuts down.

This part is off until you switch it on, in the first steps or in Settings; what it needs (HWiNFO, adb) is then installed and set up with one button.

**The phone can only look.** Neither over Wi-Fi nor through the cable can it, or anything else on the network, make the PC do something. A new device on Wi-Fi has to scan the QR code on your PC's screen or type the code that stands there; without them it sees nothing. The page goes over Wi-Fi unencrypted, so somebody inside your home network with the right tools could read the temperatures, and that is all there is to read.

<p align="center"><img src="resimler/telefon-en.jpg" alt="The four looks of the phone sensor screen" width="100%"></p>

The moment it is on it finds the parts in your PC (processor, graphics card, memory and its speed, disks, the fans that turn) and lays the screen out for them; nothing you don't have leaves a gap. You can give fans and disks names of your own in the settings.

On Windows load, clocks, power, the graphics card, memory and NVMe temperatures show at once; the processor's temperature, fans, voltages and the frame rate need [HWiNFO](https://www.hwinfo.com) (free); one button in Settings installs it, chooses in it what the panel needs and makes it start with Windows. On CachyOS everything is read straight from Linux.

## Installing

**Windows 11** (Windows 10, version 2004 or later, works too, with a plainer glass and without other apps' notifications)

1. [Download the zip](https://github.com/NoThing2LoseTR/adareva/raw/indir/Adareva-Setup-0.0.5.zip), open it and run `Adareva-Setup`.
2. Windows may say **"Windows protected your PC"**: the program isn't signed with a paid certificate yet. **More info → Run anyway** starts it.
3. It asks for an administrator once, only to show other apps' notifications on the island. You can say no; everything else works.

**CachyOS** (Arch with KDE Plasma 6 should do too)

1. [Download the tar.gz](https://github.com/NoThing2LoseTR/adareva/raw/indir/Adareva-CachyOS-0.0.5.tar.gz) and unpack it.
2. Right-click an empty place in its folder, choose **Open Terminal Here** and type `bash kur.sh`. It says what it will change and asks only for your password. Your panels are kept and come back if you remove it (`bash /usr/local/share/adareva/kaldir.sh`).

The first start takes you through **four short steps**: the language, which parts you want, how it looks, and the keys. The settings open them again whenever you like.

After that Adareva **keeps itself up to date**: it looks once a day. On Windows it updates while you are away from the PC, on CachyOS it tells you and asks for your password. **If a new version doesn't work on your PC, the one before comes back by itself.** You can turn it off in its settings.

## What leaves your PC

Nothing about you, and no statistics. It goes online only for what you use:

- the weather of the town you typed ([Open-Meteo](https://open-meteo.com)), and lyrics if you turn them on ([LRCLIB](https://lrclib.net)),
- the words you ask an assistant or search the web for: only when you pick that row in the search field (it is already marked when nothing on your PC matches), in your browser; a question is also copied, so that you can paste it,
- wallpapers you browse (Bing, Picsum, Wallhaven), and calendars you add by their link,
- optional extra packages: the file converter ([Filee](https://github.com/KnifeLemon/Filee)), FFmpeg and others are downloaded once, only when you ask for them (from this page or their maker),
- the update servers of your own system when you run the maintenance window; on CachyOS also ClamAV's definitions for the virus scan, and for the check of AUR packages the names of the ones you have (aur.archlinux.org) and Arch's list of those that were taken over,
- this page, once a day, to see whether there is a new version.

The phone page is off until you turn it on. Notes, clipboard and settings stay in files on your PC.

**If you report a problem**, a form on this page opens in your browser with your version, your system and the program's latest records already in it. Your name, the PC's name, network addresses and the names of your files are taken out first, and you can look at the records before. It is sent when you press the button there, not before.

## Languages

- **Windows:** English, Turkish, German, French, Spanish, Portuguese, Russian, Simplified and Traditional Chinese, Japanese, Korean, Vietnamese, Hindi, Hebrew.
- **CachyOS:** English and Turkish.

It takes your system's language by itself; you can change it in the settings. The phone screen and the report at the end of a maintenance are in English or Turkish.

## Building it

- Windows: `windows/scripts/build-gnu.sh` builds the setup on Linux (Rust, MinGW-w64).
- CachyOS: `cachyos/paketle.sh` makes the package (Rust, Python 3).

## Thanks and licences

Adareva is under the [MIT licence](LICENSE). The Windows version is built on [PixelPerch](https://github.com/Rover1218/PixelPerch) by Rover1218 (MIT): the island and the dock there began as its work. Files are converted by [Filee](https://github.com/KnifeLemon/Filee) by KnifeLemon (MIT). Weather data by Open-Meteo.com (CC BY 4.0). Fonts: Inter and Saira (SIL OFL). Logos of the assistants: Lobe Icons and Simple Icons; they belong to their owners. The libraries inside are listed in [KUTUPHANELER.txt](KUTUPHANELER.txt).
