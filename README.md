<p align="center"><img src="docs/fish.svg" width="150" alt="A curved, leaping fish with a big round eye"></p>

<h1 align="center">little fishy</h1>

<p align="center"><b>Type in English. Send in Spanish. Translated on your computer.</b></p>

<p align="center"><a href="https://github.com/fincat-boop/little-fishy/releases">Download for Mac or Windows</a> · free, open source, beta</p>

![Typing in English, with the Spanish translation in a small panel](docs/panel.png)

little fishy translates while you type, in the app you are already in. A small panel shows the translation as you write.
Press one shortcut and it takes the place of your text. Then you send it yourself.

Got a reply in Spanish? Select it, and the panel shows it in your language.

## 100% on your computer

- **Your words stay on your computer.** The translation model runs there, not on a server.
- **No account, no cloud, no statistics.**
- **It works offline.** The only download is the translation model, once, when you click the button. On a Windows without
  Microsoft's WebView2, which Windows 11 has, the installer also fetches that.
- **Nothing you type or translate is saved**, in a file or in a log. Only your settings are, with the names that you teach it.
- **It never sends a message for you.** It never presses Return.

## Languages

| From English into | How it does |
| --- | --- |
| Spanish, Italian | Good in everyday messages |
| Portuguese (Brazil) | Good in everyday messages |
| German, French | Good, sometimes too formal between friends |
| Russian | Usually right, sometimes misses the meaning. Read before you send |
| Arabic | Written, formal Arabic. Sometimes misses the meaning. Read before you send |
| Hebrew | The weakest. Read before you send |

You can also write in **Hebrew**, into English, Spanish, Portuguese, German, Russian or Arabic
([how those do](docs/DETAILS.md#from-hebrew)).

These notes come from reading 26 invented sentences in each language, not from a formal evaluation.

<a name="install"></a>

## Get started

On Windows? [Go to the Windows steps](#windows).

### Mac

You need a Mac with Apple silicon (M1 or later), macOS 14 or later, and about 7 GB free while it installs.

1. Download `little-fishy-0.2.0-arm64.dmg` from the [Releases page](https://github.com/fincat-boop/little-fishy/releases)
   ([how to check the file](docs/DETAILS.md#check-the-download)), open it, and drag little fishy to Applications.
2. Open it. macOS stops it the first time, because this beta is not signed with a paid Apple developer account and Apple
   has not checked it. If you trust it, go to **System Settings → Privacy & Security**, scroll down, and click **Open
   Anyway**. Prefer not to? [Build it yourself](#build-it-yourself).
3. Choose the language you write in, and say hello to the fish.
4. Allow **Accessibility**. little fishy needs it to read and replace text in other apps.
5. Read the model's terms and download the model: 3.3 GB once, of which 2.5 GB stays.

<a name="windows"></a>

### Windows

The Windows version is new. You need Windows 11 and about 7 GB free while it installs.

1. Download the installer from the [Releases page](https://github.com/fincat-boop/little-fishy/releases):
   `little-fishy-0.2.0-windows-x64.exe` for most computers, or `little-fishy-0.2.0-windows-arm64.exe` for Windows on ARM
   ([how to check the file](docs/DETAILS.md#check-the-download)).
2. Open it. Windows may warn you, because this beta is not signed. If you trust it, click **More info**, then **Run
   anyway**. Prefer not to? [Build it yourself](#build-it-yourself).
3. Choose the language you write in, and say hello to the fish.
4. Read the model's terms and download the model: 3.3 GB once, of which 2.5 GB stays.

Translation runs on your own computer, so the stronger your graphics card, the faster it is. The ARM
version uses the processor.

<img src="docs/welcome.gif" width="360" alt="The first window: a green fish swims above the question, My language">

### Start typing

Press the first shortcut and start typing.

| | Mac | Windows |
| --- | --- | --- |
| Turn live translation on or off | ⌃⌥T | Ctrl+Alt+T |
| Replace your text with the translation | ⌃⌥R | Ctrl+Alt+R |
| Turn it off while the panel shows | Esc | Esc |

Live translation is off each time little fishy starts. You can change the first two shortcuts in the settings, and drag the
panel to where you like it.

<img src="docs/settings.png" width="560" alt="The settings, in English">

## Made for real messages

- **It stays quiet over code.** Commands, links and logs are left alone.
- **It keeps names as you wrote them.** You can also set how a name should look in the translation.
- **It holds back what you didn't write.** A translation that says much more than your text is not shown.
- **It points at what may be wrong**: a weekday, a time, a number, a currency or a name that seems to have changed. It does not
  catch everything, so read before you send.
- **It fixes the wrong keyboard language**, if you type in both English and Hebrew: `akuo` becomes שלום.

<a name="what-it-reads-and-what-it-keeps"></a>

## What it can read

An app that reads what you type deserves suspicion. This is all of it:

- **The text field you are in**, while live translation is on, and text that you select.
- **Your key presses**, only while keyboard fixing is on. It is on from the start, and you can turn it off in the settings,
  under Keyboard. It keeps the current word and up to eight before it, in memory, and forgets them as you move on.
- **Never password fields.**

In some apps little fishy has to copy and paste to read or replace text. It puts your clipboard back afterwards.
[SECURITY.md](SECURITY.md) has the details, including what is not protected.

## Early days

- This is a beta. The Mac version has been used on one Mac so far, and its download has not been tried on another one.
- In the Mac download 0.2.0, ⌘Z does not take back a keyboard fix made with the shortcut. It is fixed in the code, and will be
  in the next Mac version.
- Writing in English is new in this version and has not been in daily use yet.
- On the Mac, tested in TextEdit and in web text fields. Not yet tested in WhatsApp, Mail or Gmail, in every browser, in full-screen
  apps, or with several displays.
- Short, unfinished phrases are where it most often misunderstands. In the middle of a word it can guess wrong.
- The model takes about 2.8 GB of memory while it runs. A Mac with 8 GB will feel it.
- On an Apple M5, a short sentence is ready about a second after you stop typing. Older Macs are slower.
- The Windows version is newer still. It was tested in plain text boxes and in web text fields, on GitHub's Windows machine and
  on one Windows 11 on ARM. Not yet tested: a computer with a graphics card, WhatsApp, Gmail, Outlook, Windows 10, or several
  displays.

Something off? [Open an issue](https://github.com/fincat-boop/little-fishy/issues). Please leave private text out of it.

## Build it yourself

Needs [Rust](https://rustup.rs), Node, Python 3 and Apple's Command Line Tools (`xcode-select --install`).

    tools/fetch-engine.sh   # llama.cpp's official build, fixed version and hash
    cargo test --workspace
    tools/build.sh          # target/release/bundle/dmg/

On Windows it needs Rust, Node and Visual Studio's C++ tools. The installer ends up in `target`:

    tools\windows\build.ps1              # or: -Arch arm64

Checking the download, every shortcut, keyboard fixing, moving from fishy 0.1, removing the app, signing your own build and
how the code is laid out: [docs/DETAILS.md](docs/DETAILS.md).

## Credits

MIT License, Copyright (c) 2026 fincat-boop. It covers little fishy's own code, not the model.

Translation by Google's TranslateGemma 4B, as packed by Ollama and downloaded separately. Gemma is provided under and subject
to the [Gemma Terms of Use](https://gemma.ai/resources/terms/), including its
[prohibited uses](https://gemma.ai/resources/prohibited-use/). It runs on [llama.cpp](https://github.com/ggml-org/llama.cpp).
little fishy is an independent project; Google did not make or endorse it. Keyboard fixing follows
[HebrewLayoutFixer](https://github.com/fincat-boop/hebrew-layout-fixer), by the same author. Everything else:
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md), and [for Windows](THIRD-PARTY-NOTICES-windows.md).
