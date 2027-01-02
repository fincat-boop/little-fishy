# Details

What the [front page](../README.md) leaves out.

- [Check the download](#check-the-download)
- [The first start](#the-first-start)
- [Moving from fishy 0.1](#moving-from-fishy-01)
- [All the shortcuts](#all-the-shortcuts)
- [Keyboard fixing](#keyboard-fixing)
- [Translation](#translation)
- [From Hebrew](#from-hebrew)
- [What it reads and keeps](#what-it-reads-and-keeps)
- [Build and sign](#build-and-sign)
- [How the code is laid out](#how-the-code-is-laid-out)
- [Windows](#windows)
- [Remove](#remove)

## Check the download

From the [Releases page](https://github.com/fincat-boop/little-fishy/releases), download
`little-fishy-0.2.0-arm64.dmg` and `little-fishy-0.2.0-arm64.dmg.sha256` into the same folder. This checks that the file
is the one that was published. It should answer `OK`:

    cd ~/Downloads && shasum -a 256 -c little-fishy-0.2.0-arm64.dmg.sha256

On Windows, run this in PowerShell, and compare the answer with the `.sha256` file beside the installer. Capital and small
letters are the same here:

    Get-FileHash ~\Downloads\little-fishy-0.2.0-windows-x64.exe

## The first start

- macOS asks you to allow the app under **Open Anyway** once per version.
- A small window asks for **My language**: English or Hebrew. It is what you write in, what replies are translated into, and
  the language of the settings. You can change it later, under General. Then the settings open.
- The **Accessibility** permission is a switch in the list that macOS opens.
- The model is downloaded from the settings, after you agree to its terms. Keyboard fixing works without the model.

<img src="settings-general.png" width="560" alt="The settings: my language, and what runs on this computer">

## Moving from fishy 0.1

The app has a new name, so quit fishy and move it to the Trash before you open little fishy. Your settings and the model
stay. macOS may need the Accessibility permission again: remove fishy from the list with the minus button, and allow little
fishy. If you used it in Hebrew, My language stays Hebrew and the first window does not appear.

## All the shortcuts

| | Mac | Windows |
| --- | --- | --- |
| Turn live translation on or off | ⌃⌥T | Ctrl+Alt+T |
| Replace your text with the translation | ⌃⌥R | Ctrl+Alt+R |
| Turn it off while the panel shows | Esc | Esc |
| Fix the keyboard language of the selection, or of the wrong words in the paragraph you are in | ⇧⌘H | Ctrl+Shift+H |
| Take back a fix, right after it | ⌘Z* | Ctrl+Z |

\* In the Mac download 0.2.0, ⌘Z takes back a fix that happened by itself, but not one made with the shortcut. The next Mac
version does both.

All except Esc can be changed in the settings, under Shortcuts.

## Keyboard fixing

With an English and a Hebrew keyboard, little fishy repairs text that was typed in the wrong one: `akuo` becomes שלום, and
`יקךךם` becomes hello.

- It is on from the start, and also works by itself: after three words in the wrong language, or another number that you
  choose. Both can be turned off under Keyboard.
- The shortcut fixes the selection, or the wrong words in the paragraph you are in.
- It does nothing in code and in password fields.
- To do this it reads key presses. It keeps the current word and up to eight before it, in memory only, and forgets them at a
  click, an arrow key, Return or a shortcut, and when fixing is turned off.

## Translation

- A translation never goes in without its shortcut.
- To read a reply, turn live translation on and select the reply. It is translated from the language you chose under
  "Translate to".
- In code editors and terminals only selected text is translated.
- little fishy stays quiet over code, commands, links and logs, and keeps code inside a message as it is. In version 0.2.0 it
  sometimes takes a sentence with a price for code, such as "The total comes to $1,250, including shipping.", and then
  nothing shows.
- Names stay as you wrote them, and you can set how a name should look in the translation. From Hebrew, names of common
  products are recognised in Hebrew spelling.
- The settings show a note beside the weaker languages.

## From Hebrew

These notes come from reading a few dozen invented sentences, not from a formal evaluation.

| From Hebrew into | How it does |
| --- | --- |
| English | The best tested. Two tones: work and casual |
| Spanish, Portuguese (Brazil) | Good in everyday messages |
| German | Usually right, sometimes too formal |
| Russian | Usually right, sometimes too formal or off |
| Arabic | Written, formal Arabic. Sometimes misses the meaning |
| Italian | Not offered: it changed days and relations |
| French | Not offered: often too formal |

## What it reads and keeps

The [front page](../README.md#what-it-can-read) has the list, and [SECURITY.md](../SECURITY.md) says what is protected and
what is not. In addition:

- The text goes to a translation program inside little fishy, on your computer. It is never sent anywhere.
- macOS does not give little fishy key presses from password fields, and little fishy skips those fields.
- The one connection to the internet, the download of the model, carries nothing that you typed. There is no check for
  updates. The two links to the model's terms open in your browser.

## Build and sign

    tools/fetch-engine.sh   # llama.cpp's official build, fixed version and hash
    cargo test --workspace
    tools/start-check.sh    # starts the whole app, shows nothing, and checks that every part answers
    tools/build.sh          # target/release/bundle/dmg/

An app that you build yourself opens without the warning. macOS treats every build as a new app and asks for the
Accessibility permission again; to avoid that, sign with an identity of your own: `FISHY_SIGN="name" tools/build.sh`.

## How the code is laid out

| Part | Where |
| --- | --- |
| When to translate, and the checks before replacing | `crates/core/src/controller.rs` |
| Language or code | `crates/core/src/speech.rs` |
| Holding back what the text does not say | `crates/core/src/extra.rs` |
| Keyboard fixing, and the memory of the last words | `crates/core/src/layout.rs` |
| Talking to the engine on this computer | `crates/core/src/engine.rs` |
| The model: address, hash, download | `crates/core/src/model.rs` |
| Reading and replacing text in other apps, key presses | `app/src/platform/` |
| Windows, shortcuts, starting the engine | `app/src/` |
| The panel and the settings | `ui/`, with its texts in `texts/` |

`bench/` holds invented sentences for comparing models.

## Windows

- It installs for you alone, without administrator rights, and lives in the notification area, near the clock. Opening it again
  shows the settings.
- Windows 11 has WebView2, the part of Microsoft Edge that draws the windows. Where it is missing, the installer downloads it
  from Microsoft. Inside little fishy it is cut off from the internet, and Windows keeps it up to date outside the app.
- Windows asks for no permission. Any program on it can read text fields and key presses, so little fishy can too.
  [What it reads](../README.md#what-it-can-read) is the same as on the Mac.
- Keyboard fixing by itself needs Windows' own dictionaries for both languages, which come with the languages in Windows'
  settings. The shortcut works without them.
- The x64 version translates on the graphics card where the computer has one that supports Vulkan, and otherwise on the
  processor. The ARM version uses the processor.
- The program is built by [a workflow](../.github/workflows/windows.yml) in this repository, which then installs it and tries it
  in real windows (`tools/windows/check.py`).

## Remove

Quit little fishy from the menu bar and move it to the Trash. Delete `~/Library/Application Support/local.fishy.translate`,
which holds the settings and the model, and remove little fishy under System Settings → Privacy & Security → Accessibility.

On Windows, uninstall it under Settings → Apps, and delete the folder `%APPDATA%\local.fishy.translate`.
