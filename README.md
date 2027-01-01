<p align="center"><img src="docs/fish.svg" width="150" alt="A curved, leaping fish with a big round eye"></p>

# little fishy

**100% on your computer. What you type never leaves it.**

No account, no cloud, no statistics. The only connection is the one-time download of the translation model, when you
click the button.

You write in English, in any Mac app. A small panel shows it in Spanish, French, Italian, Portuguese, German, Russian,
Arabic or Hebrew while you type. One shortcut puts the translation in place of your text, and you send it yourself.
Select a reply, and the panel shows it in English.

![Typing in English, with the Spanish translation in the panel](docs/panel.png)

- **Private by design.** Translation runs on your Mac. It keeps working with the internet off.
- **Your language comes first.** "My language" sets what you write in, what replies are translated into, and the language
  of the settings. It can be English or Hebrew.
- **Keyboard fixing.** With English and Hebrew keyboards it also repairs text typed in the wrong one: `akuo` becomes שלום.

It uses Google's TranslateGemma. little fishy is an independent project; Google did not make or endorse it.

**Beta, for Macs with Apple silicon (M1 or later) and macOS 14 or later.** A Windows version is being
worked on and is not available yet.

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

1. From the [Releases page](https://github.com/fincat-boop/little-fishy/releases), download
   `little-fishy-0.2.0-arm64.dmg` and `little-fishy-0.2.0-arm64.dmg.sha256` into the same folder, and check that the file is
   the one that was published. It should answer `OK`:

       cd ~/Downloads && shasum -a 256 -c little-fishy-0.2.0-arm64.dmg.sha256

2. Open the file and drag little fishy to Applications.
3. Open little fishy. macOS stops it, because this beta is not signed with a paid Apple developer account and Apple has not
   checked it. If you trust it, close the message, open **System Settings → Privacy & Security**, scroll down, and click
   **Open Anyway** next to little fishy. This is needed once per version. If you would rather not, [build it
   yourself](#build-from-source).
4. The first time, a small window asks for **My language**: English or Hebrew. It is what you write in, what replies are
   translated into, and the language of the settings. You can change it later, under General. Then the settings open.
5. little fishy asks for the **Accessibility** permission, which it needs to read and replace text in other apps. Turn it on
   in the list that opens.
6. In the settings, read the model's terms, agree, and click the download button: 3.3 GB once, of which 2.5 GB
   stays. You need about 7 GB free while it installs. Keyboard fixing works without the model.

<img src="docs/welcome.gif" width="360" alt="The first window: a green fish swims above the question, My language, with the answers English and Hebrew">

**Coming from fishy 0.1?** The app has a new name, so quit fishy and move it to the Trash before you open this one. Your
settings and the model stay. macOS may need the Accessibility permission again: remove fishy from the list with the minus
button, and allow little fishy. If you used it in Hebrew, My language stays Hebrew and the first window does not appear.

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
- Names stay as you wrote them, and you can set how a name should look in the translation. From Hebrew, names of common
  products are recognised in Hebrew spelling.
- The panel points out a weekday, time, number, currency or name that seems to have changed. It does not catch everything, so
  read before you send.

<img src="docs/settings.png" width="560" alt="The settings: translation">

<img src="docs/settings-general.png" width="560" alt="The settings: my language, and what runs on this computer">

## Languages

From your language into the one you choose, and from selected text in that language back into yours. These notes come from
reading 26 invented sentences in each language from English, and a few dozen from Hebrew, not from a formal evaluation.

| | From English | From Hebrew |
| --- | --- | --- |
| English | | The best tested. Two tones: work and casual. |
| Spanish, Portuguese (Brazil) | Good in everyday messages. | Good in everyday messages. |
| Italian | Good in everyday messages. | Not offered: it changed days and relations. |
| French | Good, sometimes too formal between friends. | Not offered: often too formal. |
| German | Good, sometimes too formal between friends. | Usually right, sometimes too formal. |
| Russian | Usually right, sometimes misses the meaning. | Usually right, sometimes too formal or off. |
| Arabic | Written, formal Arabic. Sometimes misses the meaning. | The same. |
| Hebrew | The weakest. Sometimes clumsy or wrong. | |

The settings show a note beside the weaker ones. Read those before you send.

## Known limits

- Early software, used on one Mac so far. Tested in TextEdit and in web text fields, writing in Hebrew. Writing in English is
  new: it passed the automatic tests and the comparison above, and has not been in daily use. **Not yet tested in WhatsApp, Mail,
  Gmail, every browser, full-screen apps or with several displays.**
- The app in the download has not yet been tried on another Mac, and Apple has not checked it.
- While running, the model takes about 2.8 GB of memory. A Mac with 8 GB will feel it.
- On an Apple M5, a short sentence is ready about a second after you stop typing. Older Macs are slower.
- Short, unfinished phrases are where it most often misunderstands.
- In code editors and terminals only selected text is translated.

## Build from source

Needs [Rust](https://rustup.rs), Node, Python 3 and Apple's Command Line Tools (`xcode-select --install`).

    tools/fetch-engine.sh   # llama.cpp's official build, fixed version and hash
    cargo test --workspace
    tools/start-check.sh    # starts the whole app, shows nothing, and checks that every part answers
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
| The panel and the settings | `ui/`, with its texts in `texts/` |

`bench/` holds invented sentences for comparing models.

## Remove

Quit little fishy from the menu bar and move it to the Trash. Delete `~/Library/Application Support/local.fishy.translate`,
which holds the settings and the model, and remove little fishy under System Settings → Privacy & Security → Accessibility.

## Credits and licences

- little fishy's own code: MIT License, Copyright (c) 2026 fincat-boop, in [LICENSE](LICENSE). It does not cover the model.
- The model: Google's TranslateGemma 4B, as packed by Ollama, downloaded separately. Gemma is provided under and subject
  to the [Gemma Terms of Use](https://gemma.ai/resources/terms/), including its
  [prohibited uses](https://gemma.ai/resources/prohibited-use/).
- The engine: [llama.cpp](https://github.com/ggml-org/llama.cpp).
- Layout correction follows [HebrewLayoutFixer](https://github.com/fincat-boop/hebrew-layout-fixer), by the same author.
- Everything else: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

## עברית

<div dir="rtl">

**100% על המחשב שלכם. מה שאתם כותבים לא יוצא ממנו.**

בלי חשבון, בלי ענן ובלי איסוף נתונים. החיבור היחיד הוא הורדת מודל התרגום, פעם אחת, כשאתם לוחצים על הכפתור.

כותבים בכל אפליקציה במק, וחלונית קטנה מראה את התרגום תוך כדי כתיבה. קיצור מקלדת אחד מחליף את הטקסט בתרגום, ואתם
שולחים בעצמכם. מסמנים תשובה בשפה אחרת, והיא מופיעה בשפה שלכם. התרגום רץ על המק, ועובד גם בלי אינטרנט.

- **"השפה שלי"** היא אנגלית או עברית: בה כותבים, אליה מתרגמים תשובות, ובה מוצגות ההגדרות. במק בעברית היא עברית מההתחלה.
- **מעברית** מתרגמים לאנגלית, ספרדית, פורטוגזית, גרמנית, רוסית וערבית. **מאנגלית** גם לצרפתית, איטלקית ועברית.
- **תיקון שפת המקלדת:** טקסט שנכתב כשהמקלדת בשפה הלא נכונה מתוקן. `akuo` הופך ל"שלום".
- **שום דבר ממה שאתם כותבים או מתרגמים לא נשמר**, לא בקובץ ולא ביומן. תיקון המקלדת זוכר את המילה הנוכחית ועד שמונה
  לפניה, בזיכרון בלבד. שדות סיסמה לא נקראים.
- **התקנה:** מורידים את קובץ ה-dmg [מדף הגרסאות](https://github.com/fincat-boop/little-fishy/releases), פותחים אותו,
  גוררים את little fishy ל-Applications ופותחים. מק יעצור אותו, כי הגרסה הזאת לא נבדקה על ידי Apple. אם אתם סומכים עליה:
  הגדרות המערכת ← פרטיות ואבטחה ← למטה, "פתח בכל זאת". בפעם הראשונה חלון קטן שואל מה השפה שלכם. אחר כך מאשרים נגישות, ובהגדרות מורידים את המודל.
- **מי שמשתמש ב-fishy 0.1:** סוגרים אותו ומעבירים לפח לפני שפותחים את החדש. ההגדרות והמודל נשארים.
- גרסת בטא, למק עם מעבד של Apple ו-macOS 14 ומעלה. עדיין לא נבדקה בוואטסאפ, ב-Mail וב-Gmail, וההורדה עוד לא
  נוסתה על מק אחר. גרסה לווינדוס בעבודה, ועדיין לא זמינה.

</div>
