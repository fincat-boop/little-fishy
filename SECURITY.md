# Security

little fishy reads text in other apps, on the Mac with the Accessibility permission, so a flaw in it can matter. Please report one privately, with "Report a
vulnerability" on the Security tab of this repository, and not in a public issue. Do not include real messages
or passwords; made-up text is enough.

Only the latest version gets fixes. This is a small project without a promised response time.

## What little fishy defends against

- **Web pages.** The engine listens on 127.0.0.1, on a random port, and answers only to a random key made for
  each run. A page that finds the port learns that it is alive, and nothing more.
- **Other users of the computer.** The key is not on the command line.
- **The network.** The program itself has no code for https. The one download is made by the `curl` that comes with macOS and with Windows, from
  a fixed address over https, and the file is used only if its SHA-256 hash is the one in
  `crates/core/src/model.rs`.
- **Writing in the wrong place.** Text is replaced only if the field still holds exactly what was translated.
- **The last words you typed**, while layout correction is on, so that it can rewrite them. They are kept in memory only,
  never in a file, and forgotten at a click, an arrow key, Return or a shortcut.
- **Password fields.** They are not read, and macOS does not deliver key presses from them. Windows does, so there little fishy
  asks whether the field is a password field and keeps nothing from it.

## What it does not defend against

- **Other programs that run as you.** They can read your files, and with the same permission your screen and keys,
  with or without little fishy.
- **Clipboard managers.** In apps that do not let little fishy read a selection directly, it copies the selection and
  puts the earlier clipboard back. A clipboard manager can see that copy, and so could your other Apple devices if
  Universal Clipboard is on. What little fishy itself puts on the clipboard stays on this computer and is marked as
  confidential, which most clipboard managers respect.
