<p align="center"><img src="docs/fish.svg" width="150" alt="A curved, leaping fish with a big round eye"></p>

# little fishy

**100% on your computer. What you type never leaves it.**

No account, no cloud, no statistics. The only connection is the one-time download of the translation model, when you
click the button.

Live translation while you type, in any Mac app. A small panel shows the translation as you write. One shortcut puts it
in place of your text, and you send it yourself.

**Today it translates what you write in Hebrew** into English, Spanish, Portuguese, Russian, German or Arabic, and shows
text that you select in those languages in Hebrew. It does not translate what you write in English yet. It also repairs
Hebrew and English typed with the keyboard in the wrong language: `akuo` becomes שלום.

Translation runs on your own computer, with Google's TranslateGemma. little fishy is an independent project;
Google did not make or endorse it.

![The panel while typing](docs/panel.png)

**Beta, for Macs with Apple silicon (M1 or later) and macOS 14 or later.** The screens are in Hebrew only. There is no
Windows version yet. The current download, 0.1.1, still has the earlier name, **fishy**, on its files and its screens.

[עברית למטה](#עברית)

## What it reads, and what it keeps

An app that reads what you type deserves suspicion. This is all of it:

- **The text field you are in**, while live translation is on, and text that you select. The text goes to a translation
  program inside little fishy, on your computer. It is never sent anywhere.
- **Your key presses**, while layout correction is on. little fishy keeps the current word and up to eight before it,
  in memory only. It forgets them at a click, an arrow key, Return or a shortcut, and when correction is turned off.
- **Not password fields.** little fishy skips them, and macOS does not give it key presses from them.
- **Nothing you type or translate is saved**, in a file or in a log. little fishy saves its settings and the names
  that you teach it.
- **One connection to the internet**: downloading the translation model, once, when you click the button. It carries
  nothing that you typed. There is no account, no statistics and no check for updates. The two links to the model's terms
  open in your browser.
- **little fishy never presses Return and never sends a message.**

In some apps little fishy has to copy and paste to read or replace a selection. It puts your clipboard back afterwards.
[SECURITY.md](SECURITY.md) says what is protected and what is not.

## Install

The app in this version is still called fishy, so that is the name you will see on your Mac.

1. From the [Releases page](https://github.com/fincat-boop/little-fishy/releases), download `fishy-0.1.1-arm64.dmg` and
   `fishy-0.1.1-arm64.dmg.sha256` into the same folder, and check that the file is the one that was published. It should
   answer `OK`:

       cd ~/Downloads && shasum -a 256 -c fishy-0.1.1-arm64.dmg.sha256

2. Open the file and drag fishy to Applications.
3. Open fishy. macOS stops it, because this beta is not signed with a paid Apple developer account and Apple has not
   checked it. If you trust it, close the message, open **System Settings → Privacy & Security**, scroll down, and click
   **Open Anyway** next to fishy. This is needed once per version. If you would rather not, [build it
   yourself](#build-from-source).
4. fishy asks for the **Accessibility** permission, which it needs to read and replace text in other apps. Turn fishy on
   in the list that opens.
5. In fishy's settings, read the model's terms, agree, and click the download button: 3.3 GB once, of which 2.5 GB
   stays. You need about 7 GB free while it installs. Layout correction works without the model.

A new beta may need the Accessibility permission again: remove fishy from the list with the minus button, and add it
again.

## Use

| | Shortcut |
| --- | --- |
| Turn live translation on or off | ⌃⌥T |
| Replace your text with the translation | ⌃⌥R |
| Turn it off while the panel shows | Esc |
| Fix the keyboard language of the selection, or of the wrong words in the paragraph you are in | ⇧⌘H |
| Take back a fix, right after it | ⌘Z |

All except Esc can be changed in the settings. Drag the panel to where you like it. Live translation is off each time
little fishy starts.

- Layout correction can also work by itself after a number of words that you choose. A translation never goes in
  without its shortcut.
- little fishy stays quiet over code, commands, links and logs, and keeps code inside a message as it is.
- Names of common products are recognised in Hebrew spelling. You can add your own.
- The panel points out a weekday, number, currency or name that seems to have changed. It does not catch everything, so
  read before you send.

![The settings](docs/settings.png)

## Languages

From Hebrew into the language you choose, and from selected text in that language into Hebrew. Writing in English is not
supported yet. These notes come from reading a few dozen invented sentences in each language, not from a formal evaluation.

| | |
| --- | --- |
| English | The best tested. Two tones: professional and casual. |
| Spanish, Portuguese (Brazil) | Good in everyday messages. |
| Russian, German | Usually right, sometimes too formal between friends. |
| Arabic | Written, formal Arabic. Sometimes misses the meaning. |

## Known limits

- Early software, used on one Mac so far. Tested in TextEdit and in web text fields. **Not yet tested in WhatsApp, Mail,
  Gmail, every browser, full-screen apps or with several displays.**
- The app in the download has not yet been tried on another Mac, and Apple has not checked it.
- While running, the model takes about 2.8 GB of memory. A Mac with 8 GB will feel it.
- On an Apple M5, a short sentence is ready about a second after you stop typing. Older Macs are slower.
- In code editors and terminals only selected text is translated.

## Build from source

Needs [Rust](https://rustup.rs), Node, Python 3 and Apple's Command Line Tools (`xcode-select --install`).

    tools/fetch-engine.sh   # llama.cpp's official build, fixed version and hash
    cargo test --workspace
    tools/build.sh          # target/release/bundle/dmg/

An app that you build yourself opens without the warning. macOS treats every build as a new app and asks for the
Accessibility permission again; to avoid that, sign with an identity of your own: `FISHY_SIGN="name" tools/build.sh`.

| Part | Where |
| --- | --- |
| When to translate, and the checks before replacing | `crates/core/src/controller.rs` |
| Layout correction, and the memory of the last words | `crates/core/src/layout.rs` |
| Talking to the engine on this computer | `crates/core/src/engine.rs` |
| The model: address, hash, download | `crates/core/src/model.rs` |
| Reading and replacing text in other apps, key presses | `app/src/platform/` |
| Windows, shortcuts, starting the engine | `app/src/` |
| The panel and the settings | `ui/` |

`bench/` holds invented sentences for comparing models.

## Remove

Quit fishy from the menu bar and move it to the Trash. Delete `~/Library/Application Support/local.fishy.translate`,
which holds the settings and the model, and remove fishy under System Settings → Privacy & Security → Accessibility.

## Credits and licences

- little fishy's own code: MIT License, Copyright (c) 2026 fincat-boop, in [LICENSE](LICENSE). It does not cover the model.
- The model: Google's TranslateGemma 4B, as packed by Ollama, downloaded separately. Gemma is provided under and subject
  to the [Gemma Terms of Use](https://gemma.ai/resources/terms/), including its
  [prohibited uses](https://gemma.ai/resources/prohibited-use/).
- The engine: [llama.cpp](https://github.com/ggml-org/llama.cpp).
- The font: [Handjet](https://github.com/rosettatype/Handjet) by Rosetta Type, SIL Open Font License 1.1.
- Layout correction follows [HebrewLayoutFixer](https://github.com/fincat-boop/hebrew-layout-fixer), by the same author.
- Everything else: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

## עברית

<div dir="rtl">

**100% על המחשב שלכם. מה שאתם כותבים לא יוצא ממנו.**

בלי חשבון, בלי ענן ובלי איסוף נתונים. החיבור היחיד הוא הורדת מודל התרגום, פעם אחת, כשאתם לוחצים על הכפתור.

כותבים בעברית בכל אפליקציה במק, וחלונית קטנה מראה את התרגום תוך כדי כתיבה. קיצור מקלדת אחד מחליף את הטקסט בתרגום, ואתם
שולחים בעצמכם. מסמנים הודעה באנגלית, והיא מופיעה בעברית. little fishy גם מתקן טקסט שנכתב כשהמקלדת בשפה הלא נכונה.

- **שום דבר ממה שאתם כותבים או מתרגמים לא נשמר**, לא בקובץ ולא ביומן.
- **תיקון שפת המקלדת** זוכר את המילה הנוכחית ועד שמונה לפניה, בזיכרון בלבד. שדות סיסמה לא נקראים.
- **התקנה:** מורידים את קובץ ה-dmg [מדף הגרסאות](https://github.com/fincat-boop/little-fishy/releases), פותחים אותו (האפליקציה בגרסה הזאת עדיין נקראת fishy), גוררים את fishy ל-Applications ופותחים. מק יעצור אותו, כי הגרסה הזאת לא נבדקה על ידי
  Apple. אם אתם סומכים עליה: הגדרות המערכת ← פרטיות ואבטחה ← למטה, "פתח בכל זאת". אחר כך מאשרים נגישות, ובהגדרות של
  fishy מורידים את המודל.
- גרסת בטא, למק עם מעבד של Apple ו-macOS 14 ומעלה. עדיין לא נבדקה בוואטסאפ, ב-Mail וב-Gmail, וההורדה עוד לא
  נוסתה על מק אחר. אין גרסה לווינדוס.

</div>
