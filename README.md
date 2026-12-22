<p align="center">
  <img src="docs/img/banner.png" alt="Capsule — Dynamic Island for Windows" width="100%">
</p>

<p align="center">
  <b>English</b> · <a href="README.ru.md">Русский</a>
</p>

<p align="center">
  <a href="https://github.com/gandrabols/capsule/releases/latest"><img src="https://img.shields.io/github/v/release/gandrabols/capsule?style=for-the-badge&color=1c1c1e&label=version" alt="Latest version"></a>
  <a href="https://github.com/gandrabols/capsule/releases"><img src="https://img.shields.io/github/downloads/gandrabols/capsule/total?style=for-the-badge&color=1c1c1e" alt="Downloads"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-1c1c1e?style=for-the-badge&logo=windows" alt="Windows 10 and 11">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-1c1c1e?style=for-the-badge" alt="MIT license"></a>
</p>

<p align="center">
  <a href="https://github.com/gandrabols/capsule/releases/latest/download/Capsule-Setup.exe">
    <img src="https://img.shields.io/badge/Download%20for%20Windows-Capsule--Setup.exe-ffffff?style=for-the-badge&logo=windows&logoColor=000000&labelColor=ffffff" alt="Download for Windows" height="44">
  </a>
</p>

<p align="center">
  A glass capsule that lives at the top of your screen.<br>
  It shows what is playing, counts down your timer, tells you when the volume or keyboard layout changes —<br>
  and opens into a whole panel with your desktop, search, weather, calendar and tools.
</p>

<p align="center">
  <img src="docs/img/opening.webp" alt="The capsule opening into the panel" width="800">
</p>

> [!NOTE]
> The interface is in Russian for now. Everything below works the same way whatever language your Windows uses.

---

## ✨ What it does

### A live island
The capsule changes with what is happening: the track that is playing, a timer running beside it, volume, keyboard layout, charging, reminders, a finished timer, and a note when a new version is out. Hover over it to get the player controls.

<p align="center"><img src="docs/img/states.png" alt="States of the island" width="100%"></p>

### Everything in one panel — <kbd>Alt</kbd> + <kbd>Q</kbd>
Player with cover art, weather for three days, a calendar with notes, your pinned apps and live CPU, memory, disk and network.

<p align="center"><img src="docs/img/home.png" alt="Home" width="100%"></p>

### Your desktop, sorted
All the icons from your desktop, grouped into apps, games, folders, documents, images, video and more. The files stay where they are, and the desktop icons can be hidden for a clean screen.

<p align="center"><img src="docs/img/desktop.png" alt="Desktop sorted into groups" width="100%"></p>

### Quick translation — <kbd>Alt</kbd> + <kbd>T</kbd>
Select French or English text anywhere and press <kbd>Alt</kbd> + <kbd>T</kbd> (or <kbd>Ctrl</kbd> + <kbd>C</kbd> twice). The capsule opens with the Russian translation, ready to copy.

<p align="center"><img src="docs/img/translate.png" alt="Quick translation" width="80%"></p>

### Nearby — phone, Mac and PC on the same Wi-Fi
In **Friends → Nearby** you see the phones, Macs and PCs on your Wi-Fi that run [LocalSend](https://localsend.org) (free for Android, iPhone, macOS, Windows and Linux) — Capsule speaks its protocol, so this PC shows up in their LocalSend too. Drag a file onto a device to send it; the clipboard button sends what you copied (text, or files copied in Explorer). From a phone or Mac, send to this PC in LocalSend: files land in the box, text goes straight to the clipboard — press Ctrl+V. Star your own devices: they send without questions, everyone else gets asked once. A device is recognised by its certificate, which can't be faked by another device on the network. No internet needed, Wi-Fi speed. The first time, allow Capsule in the Windows Firewall prompt.

Star your devices. Shake a file while dragging it — the box opens; drop files in and press one of your devices to send them. Received files go straight to Downloads (Windows and Mac).

### Capsule for Mac
A menu-bar icon, nothing else: the devices nearby, files both ways, and the box (shake a file to open it) — the same as on Windows. Download **Capsule-Mac.zip** from the release, unzip, move Capsule to Applications. It isn't signed by Apple: the first time, right-click → Open (on macOS 15, System Settings → Privacy & Security → Open Anyway), and allow it to find devices on the local network.

### Friends — Capsule to Capsule
In the **Friends** tab, create an invite code and send it to a friend (it works for 10 minutes); when they paste it, you accept, and you are friends — no accounts, no sign-up. Then write short messages (click the speech bubble next to a friend; a message that comes in shows on the capsule — click it to reply), send a wave, a heart, a flame or a thumbs-up, or drag files onto a friend (or onto **To a friend** while dragging over the capsule): they accept, and the file lands in their box. Built on [iroh](https://github.com/n0-computer/iroh): computers connect directly, end-to-end encrypted with their own keys; when routers keep them apart, the traffic goes through a relay that sees only encrypted data. Only friends can reach you at all. Messages are kept only while Capsule runs, and reach a friend who is online. Capsule uses the proxy Windows is set to, so it works with VPN apps and bypass tools.

### Your own keys
Every Capsule key can be changed in Settings: click it and press the new keys (<kbd>Esc</kbd> keeps the old ones, <kbd>Backspace</kbd> turns it off).

### A box for files
Grab some files, give the mouse a quick shake — a glass box appears right under the pointer. Drop the files in and take them out later wherever you need them, like cut and paste you can see.

<p align="center"><img src="docs/img/container.png" alt="The file box" width="45%"></p>

### Shelf, timer, clipboard and more
Drop folders on the island to keep them on the shelf. A two-ring timer, a to-do list, clipboard history, a calculator with buttons (or type: `200 + 15%`, `(2 + 3)^2 / 7`), and disk cleaning: one button clears old temporary files, crash dumps and graphics caches on the system drive — and the Recycle Bin, only if you tick it. Browsers are never touched, so you stay signed in everywhere.

<p align="center"><img src="docs/img/tools.png" alt="Tools" width="100%"></p>

### Themes
Seven themes on the Themes tab, from clear glass to watch dials, a radio and a poster. Colours, type, shapes and the layout of Home change; everything keeps working the same.

<p align="center"><img src="docs/img/themes.png" alt="Themes" width="100%"></p>

### Settings and updates
The glass density, auto-hiding, the layout hint, what is visible in screen recordings — and updates: Capsule checks GitHub on its own and updates itself in one click.

<p align="center"><img src="docs/img/settings.png" alt="Settings" width="100%"></p>

---

## ⬇️ Install

1. Download **[Capsule-Setup.exe](https://github.com/gandrabols/capsule/releases/latest/download/Capsule-Setup.exe)**.
2. Run it and press **Install**. No administrator rights are needed; it takes a couple of seconds.
3. The capsule hides behind the top edge of the screen. Move the mouse to the top centre or press <kbd>Alt</kbd> + <kbd>Q</kbd>. The first time, it shows a few short tips.

<p align="center"><img src="docs/img/setup.png" alt="The installer" width="48%"> <img src="docs/img/setup_done.png" alt="Installed" width="48%"></p>

> [!IMPORTANT]
> **"Windows protected your PC"?** Capsule is not code-signed yet (signing through the SignPath Foundation is being set up), so SmartScreen does not know the publisher. Click **More info → Run anyway**. You can check the file against the `Capsule-Setup.exe.sha256` published with every release.

**Requirements:** Windows 10 (version 2004 or newer) or Windows 11, 64-bit.

## ⌨️ Shortcuts

| Keys | What happens |
|---|---|
| <kbd>Alt</kbd> + <kbd>Q</kbd> | open or close the island |
| <kbd>Alt</kbd> + <kbd>T</kbd> | translate the selected text |
| <kbd>Ctrl</kbd> + <kbd>C</kbd> twice | translate what you just copied |
| shake files while dragging | open the file box |
| <kbd>Tab</kbd> | next tab · <kbd>Enter</kbd> open what you found · <kbd>Space</kbd> pause the music |
| right click on the capsule | settings |

## 🔄 Updates

Capsule looks for a new release on GitHub a little after it starts and then twice a day. When there is one, the capsule tells you; one click in **Settings** downloads the installer, checks its SHA-256 against the one GitHub lists for the release, installs it quietly and starts the new version.

## 🔒 Privacy

No accounts, no ads, no analytics. Capsule only goes online for:

| What | Where | When |
|---|---|---|
| Weather | `open-meteo.com` | if you set a city |
| Translation | `translate.googleapis.com`, `api.mymemory.translated.net` | only the text you ask to translate |
| Updates | `api.github.com`, `github.com` | at start and twice a day |
| Nearby | devices on your own network only (LocalSend protocol, HTTPS) | always listening on port 53317 |
| Friends | the friend's computer directly; n0.computer relay and address lookup to find each other (all encrypted end to end) | only when friends are used |

Settings, notes and tasks stay in `%APPDATA%\Capsule` on your computer.

## 🗑 Uninstall

**Settings → Apps → Capsule → Uninstall**. The uninstaller brings the desktop icons back if Capsule hid them, and asks whether to keep your settings.

<p align="center"><img src="docs/img/uninstall.png" alt="The uninstaller" width="48%"></p>

## 🛠 Build from source

Capsule is written in Rust on top of Direct3D 11, Direct2D, DirectWrite and DirectComposition, with no frameworks. Releases are cross-compiled on Linux by [GitHub Actions](.github/workflows/release.yml):

```bash
sudo apt install gcc-mingw-w64-x86-64 binutils-mingw-w64-x86-64 python3-pil python3-numpy
rustup component add rust-src
bash tools/build_setup.sh dist/Capsule-Setup.exe
```

`src/main.rs` is the app, `src/setup.rs` the installer and uninstaller (the app is packed inside it), `assets/glass.hlsl` the glass itself.

## 📝 Code signing

See [CODE_SIGNING.md](CODE_SIGNING.md). Release builds are made only by GitHub Actions from this repository.

## 📄 License

[MIT](LICENSE) © gandrabols. Fonts: [Inter](https://github.com/rsms/inter) (SIL OFL 1.1). Icons: [Lucide](https://lucide.dev) (ISC). Full list in [installer/Licenses.txt](installer/Licenses.txt).
