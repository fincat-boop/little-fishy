use super::*;
use crate::text::len16;

const QUIET: &[&str] = &[
    // Code
    "const user = await getUser(id);", "let total = 0", "return items.map(i => i.price)", "def send_email(to, subject):", "for user in users:",
    "if (user.isActive && !user.deleted) {", "import React from 'react'", "from datetime import timedelta", "public static void main(String[] args) {",
    "fn main() {", "func load() async throws -> [Item] {", "print(\"hello world\")", "useEffect(() => {", "});", "}", "console.log(user.name)",
    "#include <stdio.h>", "x += 1;", "class UserService {", "else:", "user.address.city", "export default function App() {",
    // Hebrew in strings and comments
    "const title = \"שלום עולם\";", "// טוען את המשתמשים מהשרת", "print(\"נשמר בהצלחה\")", "total = price * 1.18  # כולל מע\"מ", "<p>שלום לכולם</p>",
    "{\"name\": \"דנה\", \"city\": \"חיפה\"}", "/* כותרת ראשית */", "throw new Error('לא נמצא משתמש');", "<button class=\"ok\">שמירה</button>",
    // Commands
    "npm install", "git commit -m \"fix login\"", "git push origin main", "cd ~/Code/app", "ls -la", "sudo rm -rf node_modules", "docker compose up -d",
    "curl -s https://example.com/api | jq .data", "cat errors.log | grep timeout", "python3 manage.py migrate", "brew install ripgrep", "$ npm run dev",
    "export NODE_ENV=production", "ssh deploy@10.0.0.4",
    // Paths, links, addresses
    "/Users/dana/Documents/report.pdf", "src/components/Button.tsx", "C:\\Users\\dana\\file.txt", "https://example.com/a/b?c=1", "dana@example.com", "~/Library/Logs",
    // Data, tokens, IDs, numbers
    "{\"id\": 5, \"ok\": true}", "\"version\": \"1.2.0\",", "[1, 2, 3]", "<div class=\"card\">", "<?xml version=\"1.0\"?>", "color: #fff;", ".card { padding: 24px; }",
    "a94a8fe5ccb19ba61c4c0873d391e987982fbbd3", "550e8400-e29b-41d4-a716-446655440000", "demo_key_7Qm2Xw9Lk4Rz8Tn5Vb3Hc6Yd", "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0",
    "054-1234567", "1,250.00", "INV-20931", "user_id", "getUserName",
    // SQL, logs, traces, diffs
    "SELECT * FROM users WHERE id = 5;", "select id, name from orders where paid = true", "UPDATE users SET active = false WHERE id = 3;",
    "2026-12-31 10:22:01 INFO Server started on port 3000", "[ERROR] Connection refused", "    at Object.run (/app/index.js:10:5)",
    "TypeError: Cannot read properties of undefined (reading 'name')", "Traceback (most recent call last):", "npm ERR! code ELIFECYCLE", "diff --git a/app.ts b/app.ts",
    "@@ -10,6 +10,7 @@ function run() {",
    "with open('a.txt') as f:", "name: my-app", "Exception in thread \"main\" java.lang.NullPointerException", "i++", "a, b = b, a", "case 'open':",
    "title: \"שלום\",", "const he = {\n  title: 'שלום',\n  save: 'שמירה',\n};", "const [open, setOpen] = useState(false)", "192.168.1.1:8080", "#ff6600",
    // One line out of its query
    "and p.tags ? 'sale') as products_on_sale", "where s.city = 'חיפה'", "left join orders o on o.user_id = u.id", "order by created_at desc", "- name: build",
    // Several lines
    "function add(a, b) {\n  // מחבר שני מספרים\n  return a + b;\n}", "def add(a, b):\n    # מחבר שני מספרים\n    return a + b",
    "body {\n  margin: 0;\n  color: red;\n}", "git add .\ngit commit -m \"done\"\ngit push",
    "2026-12-31 10:22:01 INFO start\n2026-12-31 10:22:02 WARN slow query\n2026-12-31 10:22:09 INFO done",
];

const SHOWN: &[&str] = &[
    // Hebrew chat
    "אוקיי", "מה קורה?", "סבבה אחי", "תודה!!", "יאללה נדבר מחר", "אני בדרך 🚗", "זה עולה 1,250 ש\"ח כולל מע\"מ", "נפגש ב-8:30?", "אהבתי, שלח לי את זה בוואטסאפ",
    "שלחתי לך את ה-invoice ב-Google Drive", "הוא אמר \"אין מצב\" והלך", "רשימה: חלב, ביצים, לחם", "כן/לא", "ראשון (בבוקר); שני (בערב)", "# סיכום הפגישה", "- לקנות חלב",
    "הפונקציה getUserName לא עובדת", "תפתח את config.json", "תריץ npm install ואז תגיד לי", "יש לי שאלה על React", "שורה 40 ב-main.ts נופלת", "if זה עובד אז מעולה",
    "\"שלום לך\"", "import של סחורה מסין", "תשלח ל-dana@example.com",
    // English chat
    "thanks!", "ok", "lol", "See you at 5", "sounds good", "can u send me the file", "on my way 🙂", "Let me know what you think", "running late, be there in 15",
    "The invoice is attached.", "Is Dana coming?", "Invoice attached", "git push is failing again, can you take a look?", "make sure you call me", "let me check",
    "find me a good place for lunch", "return the book when you can", "import taxes went up again", "class starts at 5", "Can you check getUserName()? It returns null",
    "I updated README.md, please review", "go home", "cat is so cute", "open the door please", "for me it's fine", "while you're there, get some milk", "select the one you like from the list",
    "Meeting moved to Tuesday", "Congrats Dana!", "Perfect!", "What a day...", "update: we're waiting for the client", "Hi Dana, how are you? I sent the contract yesterday.",
    "The server is down & customers are calling", "time is money", "Buenos días, ¿cómo estás?", "Привет, как дела?",
    "brb", "yalla", "np", "Best regards,", "Your order has shipped", "The API returns an error when I log in", "I think the price is too high; let's talk",
    "I told them what you asked for:", "note: call Dana",
    // A message with code under or above it
    "תראה מה קיבלתי:\nTypeError: x is not a function\n    at run (/app/a.js:1:2)", "Can you check this?\nconst a = 1;\nconst b = 2;\nrun(a, b);",
    "const a = 1;\nזה לא עובד לי, יש לך רעיון?",
];

const MIXED: &[(&str, &[&str])] = &[
    ("תוכל לבדוק למה getUserName מחזיר null?", &["getUserName"]),
    ("הרצתי את `npm run build` וזה נפל", &["`npm run build`"]),
    ("תשנה את user_id ל-account_id בטבלה", &["user_id", "account_id"]),
    ("הקובץ נמצא ב-/Users/dana/Documents/report.pdf, תסתכל עליו", &["/Users/dana/Documents/report.pdf"]),
    ("תריץ עם --force ותגיד לי אם זה עבד", &["--force"]),
    ("הפונקציה calcTotal() לא מטפלת במע\"מ", &["calcTotal()"]),
    ("תפתח את src/app/main.ts בשורה 40.", &["src/app/main.ts"]),
    ("שלחתי לך מייל מ-dana@example.com אתמול", &["dana@example.com"]),
    ("הקישור (https://example.com/a?b=1&c=2) עובד?", &["https://example.com/a?b=1&c=2"]),
    ("אחרי הקומיט a1b2c3d הכול נשבר", &["a1b2c3d"]),
    ("צריך להוסיף את API_KEY לקובץ .env לפני שמעלים", &["API_KEY", ".env"]),
    ("תעשה git pull ואז תריץ שוב", &["git pull"]),
    ("שיניתי את maxRetries מ-3 ל-5 ב-config.json", &["maxRetries", "config.json"]),
    ("האתר example.co.il למטה", &["example.co.il"]),
    ("תחליף את {{name}} בשם הלקוח", &["{{name}}"]),
    ("תראה:\nconst a = 1;\nזה נכון?", &["const a = 1;"]),
    ("ככה:\n```\nnpm test\n```\nותגיד לי", &["```\nnpm test\n```"]),
    ("Please rename user_id to account_id.", &["user_id", "account_id"]),
    ("Try it with --dry-run first, ok?", &["--dry-run"]),
    ("The bug is in parseDate(), it ignores the timezone.", &["parseDate()"]),
    ("Did you see www.example.com yet?", &["www.example.com"]),
    // Nothing to protect
    ("זה עולה 1,250 ש\"ח ו/או 24/7", &[]),
    ("נפגש ב-10am או 11:30", &[]),
    ("יש לי שאלה על React ועל Google Drive", &[]),
    ("See you at 5pm and/or tomorrow", &[]),
];

#[test]
fn code_stays_quiet() {
    let wrong: Vec<_> = QUIET.iter().filter(|t| is_language(t)).collect();
    println!("quiet: {} of {}", QUIET.len() - wrong.len(), QUIET.len());
    assert!(wrong.is_empty(), "shown: {wrong:#?}");
}
#[test]
fn messages_are_shown() {
    let wrong: Vec<_> = SHOWN.iter().filter(|t| !is_language(t)).collect();
    println!("shown: {} of {}", SHOWN.len() - wrong.len(), SHOWN.len());
    assert!(wrong.is_empty(), "missed: {wrong:#?}");
}
#[test]
fn pieces_are_found_exactly() {
    let wrong: Vec<_> = MIXED.iter().map(|(t, want)| (t, pieces(t).into_iter().map(|(a, b)| &t[a..b]).collect::<Vec<_>>(), want)).filter(|(_, got, want)| got != *want).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(MIXED.iter().all(|m| is_language(m.0)));
}
#[test]
fn changed_pieces_are_noticed() {
    let s = "תשנה את user_id ל-account_id";
    assert!(intact(s, "Change user_id to account_id"));
    for o in ["Change user id to account_id", "Change user_id to user_id and account_id", "Change User_id to account_id"] {
        assert!(!intact(s, o), "{o}");
    }
}
#[test]
fn a_comment_in_the_middle_of_code() {
    let t = "def add(a, b):\n    # מחבר שני מספרים\n    return a + b\n\n# סיכום\nהיה טוב\n```\nשלום\n```\nסוף";
    let line = |s: &str| Range { start: len16(&t[..t.find(s).unwrap()]), len: len16(s) };
    assert!(inside_code(t, line("# מחבר שני מספרים")) && inside_code(t, line("שלום")));
    assert!(!inside_code(t, line("היה טוב")) && !inside_code(t, line("סוף")));
}
#[test]
fn editors_and_terminals() {
    for id in ["com.microsoft.VSCode", "com.microsoft.VSCodeInsiders", "com.jetbrains.WebStorm", "com.apple.Terminal", "com.apple.dt.Xcode"] {
        assert!(is_code_app(id), "{id}");
    }
    for id in ["com.apple.TextEdit", "net.whatsapp.WhatsApp", "com.apple.mail", ""] {
        assert!(!is_code_app(id), "{id}");
    }
    assert!(surely_language("הפונקציה לא עובדת") && surely_language("please check this one"));
    assert!(!surely_language("Building target") && !surely_language("ok"));
}
#[test]
fn quick_enough_for_every_change() {
    let long = "תבדוק את getUserName ב-src/app/main.ts, הוא מחזיר null. ".repeat(40);
    let t = std::time::Instant::now();
    for _ in 0..20 {
        assert!(is_language(&long));
    }
    println!("{} characters: {:?} each", long.chars().count(), t.elapsed() / 20);
    assert!(t.elapsed().as_millis() < 20 * 50);
}

#[test]
fn web_code_editors() {
    for m in ["inputarea monaco-mouse-cursor-text", "cm-content cm-lineWrapping", "ace_text-input", "SQL Editor"] {
        assert!(is_code_field(m), "{m}");
    }
    assert!(!is_code_field("composer text entry area Message editor"));
}
#[test]
fn a_message_under_pasted_code() {
    let t = "select id\nfrom users\nwhere paid = true;\nזה לא עובד לי, יש לך רעיון?";
    let own = "זה לא עובד לי, יש לך רעיון?";
    let range = Range { start: len16(&t[..t.find(own).unwrap()]), len: len16(own) };
    assert!(!inside_code(t, range) && is_language(own));
}

#[test]
fn messages_in_other_languages_are_shown() {
    let all = [
        "Vale", "Vale, nos vemos mañana", "¿Puedes revisar user_id en la tabla?", "Gracias por todo", "Te mando el archivo report.pdf hoy", "Hola",
        "Danke", "Kannst du mir das schicken?", "Der Fehler ist in parseDate(), kannst du schauen?", "Alles klar", "Bis morgen",
        "Спасибо", "Проверь user_id в таблице, пожалуйста", "Завтра в 10:30", "تمام", "ابعتلي الملف report.pdf لو سمحت", "بكرا الصبح",
        "D'accord, à demain", "Va bene, grazie", "Beleza, até amanhã",
    ];
    let wrong: Vec<_> = all.iter().filter(|t| !is_language(t)).collect();
    assert!(wrong.is_empty(), "missed: {wrong:#?}");
    for code in ["SELECT de, la FROM es WHERE en = 1;", "const de = require('./de')", "import { es, fr } from 'date-fns/locale'", "lang=es", "locale: es", "de.json", "en es de"] {
        println!("{code}: {}", is_language(code));
    }
}

/// Typing by someone who writes in English. The caret is at the end.
#[test]
fn typed_messages_in_english() {
    let shows = |t: &str| {
        let start = t.rfind('\n').map_or(0, |i| i + 1);
        let (a, b) = (crate::text::len16(&t[..start]), crate::text::len16(&t[start..]));
        typed_english(t, Range { start: a, len: b })
    };
    let quiet = [
        // Queries, whole and half typed, in any case.
        "select", "select *", "SELECT * FROM users", "select name from users", "select name, email from users where", "select id from orders where status = 'open' and", "where created_at > now()",
        "order by date desc", "and name is not null", "update users set name = 'Dan' where id = 5", "insert into orders values (1, 'open')", "left join orders on orders.user_id = users.id", "group by user", "drop table users",
        "SELECT count(*)\nFROM messages\nWHERE sent", "select u.name, count(*) from users u\njoin orders o on o.user_id = u.id\ngroup by u.name\norder by name", "delete from users where name is null",
        "SELECT id FROM users\nwhere the name is", "create index on users", "limit 10", "case when total then", "from users", "select all from the users",
        // Commands.
        "git status", "git commit -m \"fix the login\"", "git checkout main", "npm install", "npm run dev", "cd ~/Code", "ls -la", "brew install jq", "docker compose up -d", "kubectl get pods", "python3 main.py", "make test", "sudo rm -rf build", "ssh me@host", "cargo test --all", "cat file.txt | grep name",
        // Code and remarks.
        "const name = user.name;", "if (user) {", "for item in list:", "return true", "import os", "def get_name(user):", "// check the user name first", "# this is where we load the file", "/* not in use */", "-- get all the open orders", "<div class=\"card\">", "user.name", "console.log(name)", "let total = 0", "print(name)", "<!-- the menu -->", "type User = {", "else:", "try:", "while True:",
        "const a = 1;\nconst b = 2;\nthis is", "function load() {\n  // wait for the\n  return", "{\n  \"name\": \"Dan\",\n  \"open", 
        // Logs and messages of programs.
        "Error: could not connect to the server", "ERROR: relation \"users\" does not exist", "warning: unused variable", "Build failed", "Compiled successfully in 340ms", "Server started on port 3000", "Listening on http://localhost:3000", "command not found: fishy", "INFO Starting the worker", "Connection refused", "Deployment completed", "Loading...",
        // Names, titles, addresses, search words.
        "Dan Levi", "Google Drive", "New York", "221B Baker Street", "John Smith, 5 Main Street", "Q3 Budget Review", "README.md", "invoice_2027.pdf", "https://example.com/the/page", "me@example.com", "12:30", "1,250.00", "AirPods Pro", "user name", "password", "iphone", "weather",
        // Other languages are not this person's.
        "Hola, ¿cómo estás?", "Nos vemos mañana por la tarde", "Ich komme morgen um zehn", "Привет, как дела?", "שלום, מה שלומך?", "Je suis en retard", "Obrigado, até amanhã", "On se voit demain",
    ];
    let bad: Vec<&str> = quiet.into_iter().filter(|t| shows(t) && crate::abroad::english(&words_only(&t[t.rfind('\n').map_or(0, |i| i + 1)..]))).collect();
    assert!(bad.is_empty(), "a panel over {bad:#?}");

    let shown = [
        "Hi", "Thanks!", "ok", "Good morning", "Hi Dan", "See you tomorrow", "see you at 5", "how are you?", "On my way", "I'm running late, sorry", "Can you send me the file?", "can you call me", "sounds good", "Let's meet on Monday at 3pm",
        "I'll be there in ten minutes", "Happy birthday!", "what time is the meeting", "Thank you so much for your help", "Please find the invoice attached.", "We need to move the meeting to Thursday", "The client asked for a discount of 10%", "It costs $40 and ships on Friday.",
        "Did you get my message?", "no problem", "I have no idea", "That's great news", "Where are you?", "When will it be ready?", "Is this still available?", "is it open today?", "Who is coming tonight?", "lol that's so funny", "gonna be late", "brb", "Miss you",
        // Words of code in plain sentences.
        "Select the file you want and send it to me", "Update me when you can", "Set it to ten please", "If you want, we can talk later", "Let me know when you're free", "Return the book when you finish", "Where is the key?", "And then we can go home", "For me it works", "Try again tomorrow", "Order the same one as last time please",
        "With pleasure, see you then", "Drop me a line when you are in town", "As I said, the price is final", "Import taxes are not included in the price", "From Monday I will be in the office", "When are you coming?", "Create a group and add me", "In the morning I have a meeting",
        // Messages about code, with pieces of it.
        "Can you run `npm install` and tell me what happens?", "The user_id column is missing, can you add it?", "I pushed the fix to main, please pull", "Open https://example.com/a and tell me what you see", "The build failed again, can you check?", "Please change user.name to the full name in the email", "Why does get_name() return null here?",
        "I get an error when I open the page: can you look?", "Run git pull and then restart the server, it should work", "The query is slow because we have no index on orders",
        // Under other text.
        "Hi Maya,\n\nThanks for the quick answer", "Dear team,\nThe office will be closed on Friday.\nPlease plan", "- milk\n- bread\n- can you also get eggs?",
    ];
    let missed: Vec<&str> = shown.into_iter().filter(|t| !shows(t)).collect();
    assert!(missed.is_empty(), "no panel for {missed:#?}");
}
