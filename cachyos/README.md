# Adareva · CachyOS (KDE Plasma 6)

*Türkçesi: [BENIOKU.md](BENIOKU.md)*

Adareva for CachyOS with KDE Plasma 6. It speaks English and Turkish: it takes your system's language, and Adareva Settings → Island and tabs changes it. This package installs:

- **An island**: a black drop at the top of the screen (or a floating pill). It shows the time and date, the song that plays, a timer and how many notifications are unread. Point at it and a card opens below. A click keeps the card open, a middle click pauses the music. Windows go under the island; it takes no room away. Its tabs:
  - **Music**, with a line that moves to the sound (seven styles) and, if you like, the lyrics
  - **Search and AI:** apps, files, settings and sums, with ChatGPT, Claude, Gemini and others one click away
  - **Calendar**, **Notes and to-dos**, **Widgets** (weather, disks, timer), **Clipboard**, **Notifications**, **Screen time**
  - **Files:** screenshots, a converter for close to 200 formats, and a shelf that holds files for a while
  - **Apps**, in the order you drag them into; your own scripts and AppImages too
  - **Task Manager**, with a **History** of what has worked the PC most since the first day (it stays on this PC), and **System** (sensors)
  - **Quick Settings:** sound, brightness, the Wi-Fi networks and Bluetooth devices around, night light and more
  - **Wallpapers:** a video for each screen, ready pictures, a new picture every day
  - **Maintenance:** updates, clean-up, repair and reports for this PC
- **A taskbar** at the bottom with your pinned apps and the system tray, on the side screen too.
- **Video wallpapers**, each screen its own, on the lock screen as well. They pause while a window covers them.
- **A sensor screen on a spare phone**, in four looks. It finds the parts of your PC by itself and lays itself out for them.

## Install and update

1. Unpack the archive: right-click it in Dolphin and choose **Extract → Extract archive here**.
2. In the folder that appears, right-click an empty place, choose **Open Terminal Here** and type:

   ```
   bash kur.sh
   ```

3. Type your sudo password. It asks for nothing else: it installs the packages that are missing. Your wallpaper stays.

After the first install a window with four short steps opens: the language, the parts (the phone panel, a video wallpaper), the look, and a few things to try. **Backup and status** in the settings opens it again.

A new version installs the same way, over the old one. Your panels, settings and videos stay, and only your password is asked for. Your KDE layout is backed up before anything changes, and Plasma restarts once.

**Updates by itself:** once a day Adareva looks at its release page and tells you when there is a new version. **Update** downloads it, checks that it is the published file (SHA-256) and installs it; KDE asks for your administrator password once. The new version is tried first where it lies, and then watched: if its service doesn't answer, or the island doesn't come up, the version from before comes back by itself and Adareva tells you. You can switch the looking off.

- Lay the panels out anew: `bash kur.sh --sadece-duzen`
- Prepare the screens' videos for the screens again: `bash kur.sh --video`
- Ask for the kernel setting that opens the fans: `bash kur.sh --fanlar` (see "Fans" below)

## Settings

Right-click the island and choose **Adareva Settings…**, or use the gear on the card, or **Adareva Settings** in the app menu. Every change counts at once.

- **Island and tabs:** language, shape, what stands beside the clock, sizes, lyrics, which tabs in which order, how long the history is kept
- **Apps**, **Shortcuts** (Meta+F opens Search), **Taskbar**, **Wallpaper**, **AI**
- **Phone panel:** port, Wi-Fi, USB, devices on Wi-Fi, names and order of fans, disks and memory, limits for power and temperature
- **Backup and status:** the guides with pictures (use, and the sensor panel; they open as PDFs), a backup of settings and notes in one file, updates, reporting a problem

Lyrics come from lrclib.net and are off by default. When they are on, the song's name, artist and length are asked there. Notes, tasks, the shelf and screen time stay in `~/.local/share/adareva/veri`.

## Converting files

Drag a file onto the island: the card shows what it can become. Drop it on a format, or on **All** for the whole list. The new file is saved beside the old one, which stays as it is.

Programs on your PC convert the usual formats (FFmpeg, ImageMagick, Poppler, LibreOffice if installed). [Filee](https://github.com/KnifeLemon/Filee) (KnifeLemon, MIT) does the rest. It is optional, like the other extra packages in Settings: each is downloaded once, only when you ask for it. Everything happens on this PC; your files aren't sent anywhere.

## Maintenance

The wrench on the card has seven ready choices: Full maintenance, Quick clean-up, Update, System repair, Game and power settings, Virus scan, Reports only. Each opens a window where you tick the jobs yourself.

- KDE asks for your administrator password when it starts. Without it nothing is done.
- It goes on when you close the window. The PC restarts or switches off only if you chose that, and you get two minutes to call it off.
- Your documents, passwords and browser history aren't touched. Jobs that delete for good (trash, orphaned packages) are in no ready choice. Settings for the mouse and power change only with **Game and power settings**.
- **Virus scan:** it uses ClamAV, which the first scan installs, with its virus definitions (about 200 MB). The *quick* one looks where something bad comes in or starts from: running programs, what starts by itself, downloads, the desktop, temporary files, AUR builds. *All disks* goes through every mounted disk and can take hours. Both let other programs go first and keep the processor cool: they take a third of it at most, on its thriftiest cores (an Intel's E cores), whose clock follows the heat (about 70 °C is what they aim for; the other cores stay as fast as ever, and the clock is put back afterwards); ClamAV runs only meanwhile (about 1.5 GB of memory).
- A suspicious file is **not deleted**. **Fix** puts it in quarantine, where it can't be opened or run; **Put back what is in quarantine** (under Troubleshooting) undoes that after a false alarm.
- **Check of the AUR packages:** in the summer of 2026 malware was put into hundreds of AUR packages. Yours are compared with the list that Arch published and with the days it happened, and the traces it leaves are looked for. You are also told which packages were taken out of the AUR or are looked after by nobody; for that, their names are asked of aur.archlinux.org. The list may not have every one.
- What can be put right has a **Fix** button. A line you delete isn't told again until the same happens anew.
- New BIOS versions and AUR packages are only told of. Nothing is signed for Secure Boot unless you press the button for it.
- The old values of settings are kept; **Put settings back** restores them.

Reports are in `/var/log/adareva-bakim/raporlar`, in the language Adareva speaks.

## Phone

The panel is off until you switch it on in Adareva Settings → Phone panel: USB, Wi-Fi or both. Adareva then completes what is missing, and KDE asks for your password: Google's adb for USB, and for Wi-Fi an opening in the firewall for your home network and the panel only.

- **USB:** switch on **USB debugging** in the phone's developer options and answer **Always allow** when it asks. The panel opens by itself. When the PC goes off or to sleep, the phone's screen goes off too.
- **Wi-Fi:** open the address that the same page shows (`http://<the PC's IP>:8642`) in the phone's browser. Easiest is **QR code**: press it and point the phone's camera at it, and the panel opens without a code (for one device, 5 minutes). Opened by its address, a new device is asked for a code of 6 digits, which the island and Adareva Settings → Phone panel show. A code is good for 5 minutes and works once; after several wrong tries no new one is given for a while. You can make Adareva forget a device on the same page. A tap on the panel keeps the phone's screen on and hides the browser's bar; on an iPhone, use Share → **Add to Home Screen** and open it from there.
- **Security:** what a phone reaches only shows the panel. No command can go from the phone to the PC, neither over Wi-Fi nor by cable. The island uses a door of its own (port 8643) that can't be reached from the network. The page goes over Wi-Fi unencrypted (http): someone on your home network with the right tools could see temperatures and load, and nothing else.
- On the PC: `http://localhost:8642`. Which sensors were found: `http://localhost:8642/kurulum`.

A few values differ from Windows. NVIDIA cards don't tell their hot spot and memory temperature on Linux. The mainboard's chip knows fans only by number; name them in Adareva Settings → Phone panel → **Names and order**. **Errors** counts the hardware errors the kernel has recorded since it started and should be 0.

## Fans, voltages and chipset (optional)

On some mainboards (many by ASUS) the chip for fans and voltages is closed to Linux because the PC's own firmware uses it. The panel then lacks these values; everything else works.

The kernel setting `acpi_enforce_resources=lax` opens it. If your PC needs it and starts with Limine, the setup asks once whether to add it (the default is **No**). After a No it doesn't ask again; `bash kur.sh --fanlar` does. It backs up `/etc/default/limine`, adds one line, runs `limine-mkinitcpio`, signs again with `sbctl` if you use it, checks the signature and takes everything back if something is wrong. The fans show after a restart.

- By hand with Limine: add `KERNEL_CMDLINE[default]+=" acpi_enforce_resources=lax"` to `/etc/default/limine` and run `sudo limine-mkinitcpio`. With Secure Boot, check `sudo sbctl verify` before you restart.
- GRUB: add it to `GRUB_CMDLINE_LINUX_DEFAULT` in `/etc/default/grub`, then `sudo grub-mkconfig -o /boot/grub/grub.cfg`.
- systemd-boot: add it to `/etc/kernel/cmdline` or the `options` line in `/boot/loader/entries`.

The setting gives direct access to the sensor chip beside ACPI. That is fine on most desktops. If anything behaves oddly, remove it again; `kaldir.sh` offers to.

## Uninstall

```
bash /usr/local/share/adareva/kaldir.sh
```

It puts the KDE layout back as it was before Adareva and asks whether to delete your notes and prepared videos too. To undo the layout only: `bash /usr/local/share/adareva/kaldir.sh --sadece-duzen`

## If something doesn't work

**Adareva Settings → Backup and status → Report a problem** opens the form on the project's page with Adareva's latest records in it; you write what happened and send it. Your name, the PC's name, network addresses and the names of your files are taken out. **Show the records** lets you look first, and nothing is sent before you send it. If the settings don't open, `adareva-sensors --kayitlar` prints the same in Konsole.

- **The panel doesn't open:** `systemctl --user status adareva-sensors`, `journalctl --user -u adareva-sensors -n 50`
- **No processor power:** `systemctl status adareva-power`
- **The wallpaper is black after a start:** its video is on a disk that isn't mounted yet. Click the disk in Dolphin, then run `bash kur.sh --video`.
- **A tab or the settings don't open:** `systemctl --user restart adareva-sensors plasma-plasmashell`
- **Converting fails:** remove Filee in Settings, Extra packages and get it again; its row says why if that fails
- **Packages don't download ("no servers configured for repository"):** Maintenance → Troubleshooting → **Repair the package repositories**; `bash kur.sh` does it before it installs. CachyOS' repositories, the lists of servers and other settings that a wrong key in `pacdiff` emptied come back from a restore point or a kept copy.
- **Maintenance doesn't start or breaks off:** `journalctl -u adareva-bakim -n 50`
- **Plasma keeps crashing with a video:** switch to a console (Ctrl+Alt+F3), sign in, take the videos out and restart:

  ```
  sed -i 's/^Video=.*$/Video=/g' ~/.config/plasma-org.kde.plasma.desktop-appletsrc ~/.config/kscreenlockerrc
  ```

## Licences

- Adareva: MIT (`LICENSE`)
- [Filee](https://github.com/KnifeLemon/Filee): MIT, Copyright (c) 2026 Myeonggu Kim (KnifeLemon) and Filee contributors (`lisanslar/Filee.txt`). An optional extra package, not in this one; it is downloaded when asked for, and so is Pandoc (GPL).
- The Rust libraries in the service: `lisanslar/rust-kutuphaneleri.txt`
- The panel's typefaces (Inter, Saira): SIL Open Font License (`lisanslar/`)
