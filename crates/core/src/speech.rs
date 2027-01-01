//! Tells human language from code, commands, logs and data, by rules only. Also finds the pieces of
//! code inside a message, which must come through a translation unchanged.
//! When it is not sure about a plain message it says "language": a panel too many is better than a
//! message that is not translated.
use crate::abroad;
use crate::text::{slice, Range};
use regex::{Regex, RegexSet};
use std::sync::LazyLock;

/// Enough to judge a very long selection.
const LOOK: usize = 6000;

fn hebrew(c: char) -> bool {
    ('\u{05D0}'..='\u{05EA}').contains(&c) || ('\u{FB1D}'..='\u{FB4F}').contains(&c)
}
fn hebrew_words(text: &str) -> usize {
    text.split(|c: char| !hebrew(c) && !"\"'׳״".contains(c)).filter(|w| w.chars().any(hebrew)).count()
}

/// Lines that are code whatever words they hold.
static CODE: LazyLock<RegexSet> = LazyLock::new(|| {
    RegexSet::new([
        // Markup, and a line that is one tag or starts and ends with one.
        r"^</?[A-Za-z][\w:-]*(\s[^<>]*)?/?>?$",
        r"^<[A-Za-z!?][^<>]*>.*</?[A-Za-z][^<>]*>$",
        r"^<(!--|!DOCTYPE|\?xml)",
        // Comments.
        r"^(//|/\*|\*/|#!|--\s*\w+\s*:)",
        // JSON and other brackets with quotes, colons or numbers inside.
        r#"^[\[{(].*[":\d].*[\]})],?;?$"#,
        r#"^"[^"]{1,60}"\s*:\s*\S"#,
        r"^[\s{}()\[\];,]+$",
        r"^[})\]]+.*[{(;,]$",
        // Declarations.
        r"^(export\s+(default\s+)?)?(const|let|var|val|final|static)\s+[\w\[{][^=]*[=:]",
        r"^(let|var)\s+(mut\s+)?\w+\s*(=|:|;)",
        r#"^import\s+(\w+\s+)?(type\s+)?([{*"'(]|\w+(\.\w+)*\s*;?$|[\w{}*, ]+\s+from\s+["']|\w+(\.\w+)*\s+as\s+\w+$)"#,
        r"^from\s+[\w.]+\s+import\s",
        r"^(use|package|namespace|using)\s+[\w:.{}*, ]+;$",
        r"^#\s*(include|define|ifdef|ifndef|endif|pragma)\b",
        r"^(export\s+|default\s+|async\s+|public\s+|private\s+|protected\s+|static\s+|pub(\(\w+\))?\s+|override\s+)*(function\*?|def|fn|func|fun|sub)\s+[\w.$]*\s*[(<]",
        r"^(export\s+|default\s+|abstract\s+|public\s+|private\s+|pub\s+|final\s+|data\s+)*(class|interface|struct|enum|trait|impl|protocol|extension|type)\s+[\w<>]+[^.?!]*[{:=]$",
        r"^(public|private|protected|internal)\s+[\w<>\[\], ]+[({;=]",
        r"^@\w+(\.\w+)*(\(.*\))?$",
        // Control flow.
        r"^\}?\s*(if|for|while|switch|catch|elif|else\s+if|until|with|foreach)\s*\(.*\)\s*[\w({;].*[;{})]$",
        r"^\}?\s*(if|for|while|switch|catch|elif|else\s+if|foreach|guard)\b.*[=<>().!&|\[].*\{?[{:]$",
        r"^(for|while|until|if)\s.*;\s*(do|then)$",
        r"^for\s+\w+(,\s*\w+)*\s+in\s+[\w.()]+:$",
        r"^(else|try|finally|do|loop|begin|end|fi|done|pass|break|continue|esac)\s*[:{;]?$",
        r"^(return|throw|raise|yield|await|assert|new|del|delete)\b.*;$",
        r"^(return|yield|await|throw|raise)\s+[\w.]*[({\[]",
        r"^return\s+(None|True|False|null|true|false|self\b.*|-?\d+)$",
        // Statements.
        r"^\w+(\+\+|--);?$|^\w+(,\s*\w+)+\s*=\s*\w",
        r"^case\s+\S+:(\s*\{)?$|^with\s+.*\bas\s+\w+:$",
        r#"^[\w$'"-]+\s*:\s*("[^"]*"|'[^']*'|\x60[^\x60]*\x60),?$"#,
        r"^[a-z][\w-]*:\s+[\w./-]*[\w][./_-][\w./-]*$",
        r#"^[\w.$\[\]"'>*&-]+\s*(\+|-|\*|/|\||&|:|\?\?)?=\s*[^=\s]"#,
        r"^[\w.$]+(\(.*\))+(\.\w+(\(.*\))?)*\s*[;:,{]?$",
        r"^[\w$.\[\]]+\(.*$|^\.\w+\(.*\)?[;,]?$",
        r"^.*[)\]}\w'\x22`]\s*;$",
        r"^.*[)\w]\s*(=>|->)\s*[{(\[].*$|^.*\)\s*\{$|^.*=>\s*\S+\)?[;,]?$",
        r"^.*(===|!==|\|\||&&|::|\+=|\?\.|\$\{).*$",
        // CSS.
        r"^[.#&@:*]?[\w-]+([\s.,>:#\[\]=\x22()-]+[\w-]+)*\s*\{.*$",
        r"^--?[\w-]+\s*:\s*.+;$",
        // SQL.
        r"^(SELECT|WITH)\s.*\b(FROM|AS)\b",
        r"(?i)^select\s+(\*|[\w.,* ]+)\s+from\s+\w+\s*(;|$|where\s|join\s|limit\s|order\s+by|group\s+by)",
        r"^(INSERT\s+INTO|UPDATE\s+\S+\s+SET|DELETE\s+FROM|(CREATE|ALTER|DROP)\s+(TABLE|INDEX|VIEW|OR|POLICY|FUNCTION|DATABASE)|FROM\s+\w+|WHERE\s+\S+\s*[=<>]|(LEFT|INNER|RIGHT)\s+JOIN|GROUP\s+BY|ORDER\s+BY|VALUES\s*\()",
        r"(?i)^(insert\s+into\s+\w+\s*(\(|values)|update\s+\w+\s+set\s+\w+\s*=|delete\s+from\s+\w+(\s+where|;|$)|(create|alter|drop)\s+table\s)",
        // A line from the middle of a query.
        r"(?i)^(and|or|on|where|having|join|(left|right|inner|outer|cross|full)\s+(outer\s+)?join|from|group\s+by|order\s+by|limit|offset|set|values|returning|union|case|when|then|else|end|with|select|as|in|not|coalesce|count|sum)\b.*([=<>{}\[\]_;*]|\s\?\s|\w\.\w+(\s|,|\)|$)|\w\(|'[\w%.-]*'\s*[),]|::)",
        r"(?i)^(from|join|limit|offset|order\s+by|group\s+by)\s+[\w.]+(\s+(asc|desc|\w))?\s*[,;]?$",
        r"(?i)^[\w.*]+(\s+as\s+\w+)?,$",
        r"(?i)^.*\)\s+as\s+\w+,?$|^(count|sum|min|max|avg|coalesce|jsonb?_\w+)\s*\(",
        r"(?i)^case\s+when\s|^\S+\s+as\s+\w+,$|^(else\s+)?when\s.*\sthen\s\S+$|^on\s+conflict\b|^(group|order)\s+by\s+[\d, ]+;?$|^with\s+\w+\s+as\s*\(|^except\b[\w\s(),]*:$|\S\s\?\s.*\s:\s\S",
        r"^-\s+[\w-]+:(\s|$)|^[\w-]+:\s*[|>\[{&*]",
        // Logs, stack traces, diffs.
        r"^\[?\d{4}-\d\d-\d\d[T ]\d\d:\d\d(:\d\d)?",
        r"^\[?\d\d:\d\d:\d\d([.,]\d+)?\]?\s+\S",
        r"^\[?(INFO|DEBUG|WARN|WARNING|ERROR|TRACE|FATAL|NOTICE)\]?(:|\s|\]).*",
        r"^\[\w[\w:./-]*\]\s+\S+.*(\d|error|failed|started|listening)",
        r"^at\s+\S+.*\(?\S+:\d+(:\d+)?\)?$|^at\s+[\w.$<>]+\(.*\)$",
        r#"^File\s+"[^"]+",\s+line\s+\d+|^Traceback \(most recent|^Exception in thread|^Caused by:"#,
        r"^(npm|yarn|pnpm|fatal|error|warning)(\s+(ERR!|WARN)|\[?\w*\]?:)\s",
        r"^([A-Z]\w*\.)*[A-Z]\w*(Error|Exception)\b(:|$)|^(Uncaught|Unhandled|panicked at|thread ')",
        r"^\d{1,3}(\.\d{1,3}){3}\s+-",
        r"^(diff --git|index [0-9a-f]{6,}|@@ -\d|\+\+\+ [ab]/|--- [ab]/|commit [0-9a-f]{7,40}$)",
        // Prompts.
        r"^(\$|%|>>>|➜|PS [A-Z]:.*>)\s+\S|^\w+@[\w.-]+[: ~].*[%$#]\s*",
    ])
    .unwrap()
});

/// Commands whose second word is one of a few, or which are never words in a sentence.
static COMMAND: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^(?:sudo\s+)?(?:\w+=\S+\s+)*(?:",
        r"git\s+(?:add|am|apply|bisect|blame|branch|checkout|cherry-pick|clean|clone|commit|config|diff|fetch|init|log|merge|mv|pull|push|rebase|reflog|remote|reset|restore|revert|rm|show|stash|status|submodule|switch|tag|worktree)\b",
        r"|(?:npm|pnpm|yarn|bun)\s+(?:add|build|ci|create|dev|exec|i|init|install|link|lint|publish|remove|run|start|test|uninstall|update)\b",
        r"|(?:npx|bunx)\s+\S+",
        r"|(?:docker|podman)\s+(?:build|compose|cp|exec|images|logs|ps|pull|push|rm|rmi|run|start|stop)\b",
        r"|docker-compose\s+\w+|kubectl\s+(?:apply|delete|describe|exec|get|logs|port-forward|rollout|scale)\b",
        r"|(?:cargo|go|swift|deno)\s+(?:add|build|check|clippy|doc|fmt|get|install|mod|run|test|update)\b",
        r"|(?:brew|pip|pip3|apt|apt-get|gem|poetry|uv|composer|conda)\s+(?:add|install|list|remove|search|uninstall|update|upgrade)\b",
        r"|(?:gh|vercel|railway|wrangler|supabase|terraform|heroku|aws|gcloud)\s+(?:\w[\w-]*)\b",
        r"|(?:python3?|node|ruby|php|bash|sh|zsh|deno|tsx|ts-node)\s+[\w./~-]+\.\w+",
        r"|(?:curl|wget|ssh|scp|rsync|chmod|chown|mkdir|rmdir|grep|rg|sed|awk|xargs|brew|systemctl|psql|openssl|codesign|xcodebuild|launchctl)\s+\S",
        r")",
    ))
    .unwrap()
});
/// Commands that are also English words: they need something that looks like an argument.
static MAYBE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:sudo|cd|ls|cat|rm|cp|mv|find|touch|echo|export|make|kill|open|tail|head|less|which|source|man|top|node|python3?|go|test|time|env|code|vim|nano|tar|zip|unzip|ping|dig|ps|df|du)(?:\s+-{1,2}\w|\s+(?:\.{1,2}|~|/)(?:/|\w|$)|\s+\S*[/*$]\S*|\s+\S+\.\w{1,5}$|.*\s(?:\||>|>>|&&)\s)|^(?:cd|ls|pwd|clear|sudo|exit|whoami|htop)(?:\s+[\w.-]+)?$").unwrap()
});

/// Pieces of code inside a message. Longer kinds come first.
static PIECE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?s:```.*?(?:```|$))",
        r"|`[^`\n]+`",
        r"|(?i:https?|ftp|file|ssh|wss?)://[^\s<>\x22\p{Hebrew}]+",
        r"|(?-u:\b)www\.[^\s<>\x22\p{Hebrew}]+",
        r"|[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+",
        r"|</?[A-Za-z][A-Za-z0-9-]*(?:\s[^<>\n]*)?/?>",
        r"|\{\{[^{}\n]*\}\}|\$\{[^{}\n]*\}|\{[A-Za-z_][A-Za-z0-9_.]*\}",
        // Paths and file names.
        r"|[A-Za-z]:\\[^\s\p{Hebrew}]+",
        r"|(?:~|\.{1,2})?/[A-Za-z0-9_@.~\[\]-]+(?:/[A-Za-z0-9_@.~\[\]*-]*)+|(?:~|\.{1,2})/[A-Za-z0-9_@.-]+",
        r"|[A-Za-z0-9_@.-]+(?:/[A-Za-z0-9_@.\[\]-]+)+\.[A-Za-z0-9]{1,5}|[A-Za-z0-9_@.-]+(?:/[A-Za-z0-9_@.-]+){2,}",
        r"|[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.(?:com|net|org|io|dev|app|co\.il|org\.il|ai)(?:/[^\s\p{Hebrew}]*)?",
        r"|[A-Za-z0-9_.-]*[A-Za-z0-9_-]\.(?:js|mjs|cjs|ts|tsx|jsx|py|rs|swift|json|html?|css|scss|md|txt|pdf|docx?|xlsx?|pptx?|csv|png|jpe?g|svg|sql|sh|ya?ml|toml|env|zip|dmg|log|xml|java|kt|go|rb|php|cpp|hpp|vue|lock|ini|conf|plist|mp[34])(?-u:\b)",
        r"|\.(?:env|gitignore|zshrc|bashrc|npmrc|dockerignore)(?:\.[a-z]+)?(?-u:\b)",
        // Calls, flags, variables.
        r"|[A-Za-z_$][A-Za-z0-9_$]*(?:\.[A-Za-z_$][A-Za-z0-9_$]*)*\([^()\s\p{Hebrew}]*\)",
        r"|--[A-Za-z][A-Za-z0-9-]*(?:=[^\s\p{Hebrew}]+)?",
        r"|\$[A-Za-z_][A-Za-z0-9_]*",
        r"|@[A-Za-z0-9_][A-Za-z0-9_./-]*",
        // Identifiers: user_id, API_KEY, user.firstName, getUserName, a1b2c3d, UUIDs.
        r"|[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}",
        r"|[A-Za-z0-9]*_[A-Za-z0-9_]*[A-Za-z0-9]",
        r"|[A-Za-z_$][A-Za-z0-9_$]*(?:\.[A-Za-z_$][A-Za-z0-9_$]*)*\.[a-z]+[A-Z][A-Za-z0-9]*|[a-z][a-z0-9_]*(?:\.[a-z_][a-z0-9_]*){2,}",
        r"|[a-z]{2,}[0-9]*(?:[A-Z][a-z0-9]*)+",
        r"|[A-Za-z0-9+=]*(?:[0-9][A-Za-z]|[A-Za-z][0-9])[A-Za-z0-9+=-]{5,}",
    ))
    .unwrap()
});
/// A command inside a Hebrew sentence: the Latin words that follow the tool's name belong to it.
static INLINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:git|npm|npx|pnpm|yarn|docker|kubectl|cargo|brew|pip3?|curl|sudo|ssh)(?: [A-Za-z0-9@./:=_~-]*[A-Za-z0-9/])+").unwrap()
});

/// Words that people write to each other and that rarely stand alone in code.
const CHAT: &str = " a about after again ago all almost already also always am amazing an and any anyone anything are aren't around \
as asap ask at attached available awesome away back bad be because been before best better big bit both bro btw busy but by bye \
call called came can can't cant check cheers client come coming confirm congrats contract cool could couldn't customer date day deal \
dear definitely did didn't do does doesn't doing done don't dont dude each early easy email enough even evening ever every everyone \
everything exactly excellent feel few file fine first food for forgot free friday friend from fun get getting give glad go going \
gonna good got great guys had haha happen happy hard has have haven't he hear hello help her here hey hi him his home hope hour hours \
how however hurry i i'd i'll i'm i've idea if important in interested into invoice is isn't issue it it's its joke just keep kids know \
last late later leave left let let's like little lol long look looking looks lot love lunch made make many match maybe me mean meet \
meeting message might mind minute minutes miss moment monday money month more morning most much my name need never new next nice \
night nm no nobody not nothing now of off office often oh ok okay omg on once one only open or order other our out over paid pay \
people perfect person phone pls plans please possible price probably problem project question quick quote ready really regards \
remember reply right running said same saturday saw say see seems send sent she should shouldn't sick since so some someone \
something soon sorry sounds start still stop stuff such sunday super sure take talk tell than thank thanks that that's the their \
them then there there's these they they're thing things think this those though thought thursday thx till time tired to today \
together told tomorrow tonight too totally tried true try trying tuesday u understand until up update us use very wait waiting want \
wanted was wasn't way we we'll we're wednesday week weekend welcome well went were what what's when where which while who why will \
wish with won't wonderful word work working works worry would wouldn't wow yalla brb gm gn np ty nvm idk tbh fyi ttyl omw wdyt lmk nah nope hmm lmao yeah year yep yes yesterday yet yo you you'll you're your yup ";

/// An everyday English word.
pub fn chat(word: &str) -> bool {
    let w = word.replace('’', "'").to_lowercase();
    !w.is_empty() && !w.contains(' ') && CHAT.contains(&format!(" {w} "))
}

/// Where the pieces are, in bytes. In a selection of several lines, whole lines of code count too.
pub fn pieces(text: &str) -> Vec<(usize, usize)> {
    // Fenced blocks first, whole.
    let mut all: Vec<(usize, usize)> = PIECE.find_iter(text).filter(|m| m.as_str().starts_with("```")).map(|m| (m.start(), m.end())).collect();
    if text.trim().contains('\n') {
        let mut at = 0;
        for line in text.split_inclusive('\n') {
            let body = line.trim();
            if !body.is_empty() && code_line(body) {
                let from = at + line.len() - line.trim_start().len();
                if !all.iter().any(|p| from < p.1 && p.0 < from + body.len()) {
                    all.push((from, from + body.len()));
                }
            }
            at += line.len();
        }
    }
    let he = hebrew_words(text) > 0;
    let mut inside: Vec<_> = PIECE.find_iter(text).chain(INLINE.find_iter(text).filter(|_| he)).map(|m| (m.start(), m.end())).collect();
    // The longer of two that start together.
    inside.sort_by_key(|p| (p.0, usize::MAX - p.1));
    for (mut a, mut b) in inside {
        // The hyphen of "ב-config.json" belongs to the sentence; "--force" keeps its own.
        if text[a..b].starts_with('-') && !text[a..b].starts_with("--") {
            a += 1;
        }
        let before = text[..a].chars().last();
        let glued = before.is_some_and(|c| c.is_ascii_alphanumeric());
        if !text[a..b].ends_with('`') {
            // The sentence's own punctuation.
            while b > a && ".,!?:;'\"".contains(text[a..b].chars().last().unwrap()) {
                b -= 1;
            }
            // "(see https://a.co)" but not "/wiki/A_(b)" or "f()".
            while text[a..b].ends_with(')') && text[a..b].matches(')').count() > text[a..b].matches('(').count() {
                b -= 1;
            }
        }
        // A number such as "1,250" or "24/7", and "5x3" have no code in them.
        let code = text[a..b].chars().any(|c| c.is_ascii_alphabetic()) && !plain_name(&text[a..b]);
        if b > a && code && !glued && !text[b..].starts_with(|c: char| c.is_ascii_alphanumeric()) && !all.iter().any(|p| a < p.1 && p.0 < b) {
            all.push((a, b));
        }
    }
    all.sort();
    all
}

/// "10am", "2nd", "50USD", "COVID19" are read as words.
fn plain_name(s: &str) -> bool {
    let digits = s.trim_start_matches(|c: char| c.is_ascii_digit());
    let letters = s.trim_end_matches(|c: char| c.is_ascii_digit());
    let word = |w: &str| w.len() <= 12 && w.chars().all(|c| c.is_ascii_alphabetic()) && (w == w.to_lowercase() || w == w.to_uppercase());
    s.chars().all(|c| c.is_ascii_alphanumeric()) && s.chars().any(|c| c.is_ascii_digit()) && (word(digits) || word(letters))
}

/// The text without its pieces, to see what is left to translate.
pub fn words_only(text: &str) -> String {
    let (mut out, mut at) = (String::new(), 0);
    for (a, b) in pieces(text) {
        out.push_str(&text[at..a]);
        out.push(' ');
        at = b;
    }
    out + &text[at..]
}

static QUOTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(^|[^\p{Hebrew}])("[^"\n]*"|'[^'\n]*'|`[^`\n]*`)"#).unwrap());
static REMARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(^|\s)(//|#\s|--\s).*$|/\*.*?(\*/|$)|<!--.*?(-->|$)").unwrap());

/// One line, trimmed.
pub fn code_line(line: &str) -> bool {
    let strong = CODE.is_match(line) || COMMAND.is_match(line) || MAYBE.is_match(line);
    if hebrew_words(line) > 0 {
        // Hebrew in strings and comments does not make code a message. Hebrew anywhere else does.
        let comment = line.starts_with("//") || line.starts_with("/*") || line.starts_with("<!--") || line.starts_with("-- ");
        let tag = line.starts_with('<') && line.ends_with('>');
        let bare = REMARK.replace_all(&QUOTED.replace_all(line, "$1\"\""), "").trim().to_string();
        // Hebrew only inside quotes or a remark, with code signs around it.
        let around = !bare.is_empty() && hebrew_words(&bare) == 0;
        return comment || tag || (around && ((strong && CODE.is_match(&bare)) || signs(&bare)));
    }
    (strong || signs(line)) && !sentence(line)
}

/// Brackets that do not balance, or many words with signs that only code has.
fn signs(line: &str) -> bool {
    static FACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[:;=8][-']?[()\[\]]|\w\)\s").unwrap());
    static SIGN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[=<>{}\[\]|\\$;]|\w_\w|[a-z]\.[a-z]|\w\(|^[?*+%&]+$").unwrap());
    let line = line.trim_end_matches(';').to_string() + if line.ends_with(';') { " ;" } else { "" };
    let words: Vec<&str> = line.split_whitespace().collect();
    let marked = words.iter().filter(|w| SIGN.is_match(w) && !w.contains("://") && !w.contains('@') && !FACE.is_match(w)).count();
    let plain = FACE.replace_all(&line, "");
    let (open, close) = (plain.matches(['(', '[', '{']).count(), plain.matches([')', ']', '}']).count());
    marked * 4 >= words.len().max(1) && (marked > 1 || open != close || marked * 2 >= words.len())
}

/// Whether what surrounds a line is code, judged by the lines nearest to it.
fn among_code(text: &str, line: Range) -> bool {
    let (Some(before), Some(own)) = (slice(text, Range { start: 0, len: line.start }), slice(text, line)) else { return false };
    let after = &text[before.len() + own.len()..];
    let near = before.lines().rev().map(str::trim).filter(|l| !l.is_empty()).take(12).chain(after.lines().map(str::trim).filter(|l| !l.is_empty()).take(12));
    let (mut all, mut code) = (0, 0);
    for l in near {
        // A bare number is a line number.
        if l.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        all += 1;
        code += (code_line(l) || l.starts_with("--") || l.starts_with('#')) as usize;
    }
    code >= 2 && code * 2 >= all
}

fn plain_words(text: &str) -> Vec<&str> {
    text.split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|w| !w.is_empty() && w.chars().all(|c| c.is_alphabetic() || "'’-&".contains(c)))
        .collect()
}

/// A Latin line that reads as a sentence although something in it looks like code:
/// "git push is failing again, can you look?"
fn sentence(line: &str) -> bool {
    if line.to_lowercase().starts_with("case when ") || ["; do", "; then"].iter().any(|e| line.ends_with(e)) || line.starts_with("on conflict (") || line.starts_with("Traceback") || line.starts_with("Exception in") || (line.ends_with(':') && line.contains(['(', '\''])) || line.ends_with([';', '{', '}', '>']) || CODE.is_match(line) && line.starts_with(['/', '<', '#', '$', '{', '[', '"', '@', '.']) {
        return false;
    }
    let words = plain_words(line);
    let known = words.iter().filter(|w| chat(w)).count().max(words.iter().filter(|w| abroad::everyday(w)).count());
    // Log lines and comments hold words too, so ask for a good share of everyday ones.
    let log = line.starts_with(|c: char| c.is_ascii_digit() || c == '[') || line.split(':').next().is_some_and(|h| h.ends_with("Error") || h.ends_with("Exception") || h == h.to_uppercase());
    let whole = line.starts_with(char::is_uppercase) && line.ends_with(['.', '!', '?']);
    (known >= 3 || (known == 2 && whole)) && known * 5 >= line.split_whitespace().count() * 2 && !log && !["=>", "->", "();", " = ", "==", " && ", " | "].iter().any(|s| line.contains(s))
}

/// Latin and other scripts, once code lines are out.
fn reads_well(text: &str) -> bool {
    let rest = words_only(text);
    if rest.chars().any(|c| c.is_alphabetic() && !c.is_ascii() && !('\u{c0}'..='\u{24f}').contains(&c)) {
        return true;
    }
    let words = plain_words(&rest);
    if words.iter().any(|w| chat(w)) || words.iter().filter(|w| abroad::everyday(w)).count() * 2 >= words.len().max(1) {
        return true;
    }
    let vowel = |w: &str| w.to_lowercase().contains(|c: char| "aeiouy".contains(c) || !c.is_ascii());
    let like: Vec<_> = words.iter().filter(|w| w.len() > 1 && w.len() < 16 && vowel(w) && !w.chars().skip(1).any(char::is_uppercase)).collect();
    let tokens = rest.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count();
    let ends = rest.trim_end().ends_with(['.', '!', '?', '…']);
    let begins = rest.trim_start().starts_with(char::is_uppercase);
    // Most of it has to be words. One or two unknown ones need a capital or an ending to count.
    like.len() * 3 >= tokens * 2 && (like.len() >= 3 || (like.len() == 2 && (begins || ends)) || (like.len() == 1 && ends))
}

/// Whether there is something here to translate.
pub fn is_language(text: &str) -> bool {
    let text = match text.char_indices().nth(LOOK) {
        Some((i, _)) => &text[..i],
        None => text,
    };
    if !words_only(text).chars().any(char::is_alphabetic) {
        return false;
    }
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let code: Vec<bool> = lines.iter().map(|l| code_line(l)).collect();
    let coded = code.iter().filter(|c| **c).count();
    if coded == 0 {
        return hebrew_words(&words_only(text)) > 0 || reads_well(text);
    }
    let talk: Vec<usize> = (0..lines.len()).filter(|i| !code[*i]).collect();
    // "# comment" and "* comment" lines belong to the code around them.
    let remark = |l: &str| l.starts_with(['#', '*']) || l.starts_with("--") || l.starts_with("\"\"\"") || l.starts_with("'''");
    if talk.iter().any(|i| hebrew_words(&words_only(lines[*i])) > 0 && !remark(lines[*i])) {
        return true;
    }
    let good = |i: usize| !code[i] && !remark(lines[i]) && plain_words(lines[i]).iter().filter(|w| chat(w)).count() >= 2;
    // "Can you check this?" above or below a block of code, or mostly sentences.
    good(0) || good(lines.len() - 1) || talk.iter().filter(|i| good(**i)).count() > coded
}

/// Whether the caret's line sits inside a fenced block, or is a comment in the middle of code.
pub fn inside_code(text: &str, line: Range) -> bool {
    let Some(before) = slice(text, Range { start: 0, len: line.start }) else { return false };
    let Some(own) = slice(text, line) else { return false };
    // Inside a comment or a string of several lines.
    let open = |a: &str, b: &str| before.rfind(a).is_some_and(|i| !before[i + a.len()..].contains(b));
    if open("/*", "*/") || open("<!--", "-->") || before.matches("\"\"\"").count() % 2 == 1 {
        return true;
    }
    if among_code(text, line) {
        // A sentence under pasted code is still a message; a line between two lines of code is not.
        let after = &text[before.len() + own.len()..];
        let bare = REMARK.replace_all(&QUOTED.replace_all(own, "$1\"\""), "").to_string();
        let code = |l: Option<&str>| l.is_some_and(|l| code_line(l.trim()));
        let between = code(before.lines().rev().find(|l| !l.trim().is_empty())) && code(after.lines().find(|l| !l.trim().is_empty()));
        if hebrew_words(&bare) == 0 || between {
            return true;
        }
    }
    if own.starts_with("```") || before.lines().filter(|l| l.trim_start().starts_with("```")).count() % 2 == 1 {
        return true;
    }
    if !own.starts_with(['#', '*', '"', '\'']) && !own.starts_with("--") {
        return false;
    }
    let after = &text[(before.len() + own.len()).min(text.len())..];
    let near = |l: Option<&str>| l.is_some_and(|l| code_line(l.trim()));
    near(before.lines().rev().find(|l| !l.trim().is_empty())) || near(after.lines().find(|l| !l.trim().is_empty()))
}

/// Words that also build queries, conditions and loops. A line that starts with one needs other words.
const BUILDING: &str = " select from where and or not null is in on as by order group having join left right inner outer limit offset set update insert \
into values delete create alter drop table index view case when then else elif end like between exists union all distinct with desc asc count sum primary key \
default if for while do until return import export let const var def function class type new try except catch finally print echo true false none open date user users name file \
add run start stop test check make email id text string int ";
const STARTS: &str = " select from where and or not on in as order group having join limit offset set update insert values delete create alter drop case when then else elif \
end union with if for while until return import export let const var def function class type try except print echo ";
/// Whole messages of a single word.
const ALONE: &str = " brb lol omg congratulations thanks thank hi hello hey ok okay yes no sorry great sure congrats bye welcome perfect cool awesome yep nope please good morning happy dear well nice ";

/// Whether a line that someone is typing is an English message, for people who write in English. Here the doubt goes
/// the other way than in `is_language`: code, queries and commands are made of English words too, and a panel
/// over them is a nuisance. A message that is missed for a moment shows once it has a few more words.
pub fn typed_english(text: &str, line: Range) -> bool {
    let Some(own) = slice(text, line).map(str::trim) else { return false };
    let before = slice(text, Range { start: 0, len: line.start }).unwrap_or("");
    let after = &text[(before.len() + slice(text, line).unwrap_or("").len()).min(text.len())..];
    // Remarks in code, and lines of a list of changes or of a log.
    static REMARKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"^(--|//|/\*|\*/|\*\s|#|<!--|"""|['']{3}|%|;|\$|>\s*\$)"#).unwrap());
    static LOG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(error|warning|warn|info|debug|fatal|notice|failed|success)\b\s*[:\]-]|^(build|deploy(ment)?|compil(ed|ation|ing)|job|task|process|server|connection|request|listening|loading|installing|downloading|fetching)\b.*(\b(failed|succeeded|completed|started|exited|refused|closed|timed out|successfully|on port)\b|\d+ ?m?s\b|\.\.\.$)|^listening on\b|\b(command|file|module|page) not found\b").unwrap());
    if REMARKS.is_match(own) || LOG.is_match(own) || code_line(own) && !sentence(own) {
        return false;
    }
    let rest = words_only(own);
    let words = plain_words(&rest);
    let Some(first) = words.first().map(|w| w.to_lowercase()) else { return false };
    let is = |list: &str, w: &str| list.contains(&format!(" {} ", w.to_lowercase()));
    let asks = own.ends_with(['?', '!', '…']) || own.ends_with('.') && !own.ends_with("..");
    let builds = is(STARTS, &first);
    let known = words.iter().filter(|w| chat(w) && !(builds && is(BUILDING, w))).count();
    let tokens = rest.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count();
    let capital = own.starts_with(char::is_uppercase);
    // Names, titles and addresses: every word has a capital.
    if words.len() > 1 && !asks && !is(ALONE, &first) && words.iter().filter(|w| *w != &"I").all(|w| w.starts_with(char::is_uppercase)) {
        return false;
    }
    // Code above or below, or a field that is mostly code: only what is surely a message.
    let code = |l: Option<&str>| l.is_some_and(|l| code_line(l.trim()));
    let other: Vec<&str> = before.lines().chain(after.lines()).map(str::trim).filter(|l| !l.is_empty()).collect();
    let near = code(before.lines().rev().find(|l| !l.trim().is_empty())) || code(after.lines().find(|l| !l.trim().is_empty()));
    let coded = other.iter().filter(|l| code_line(l)).count();
    if near || coded > 0 && coded * 2 >= other.len() {
        let plain = words.iter().filter(|w| chat(w) && !is(BUILDING, w)).count();
        return plain >= 3 && plain * 3 >= tokens && (capital || asks);
    }
    // "user name", "make test".
    if !asks && words.iter().all(|w| is(BUILDING, w)) {
        return false;
    }
    match known {
        0 => {
            // "Landed safely." but not "Main Street 5" and not "compiled successfully".
            let small = words.iter().filter(|w| w.chars().all(|c| c.is_lowercase() || "'’-".contains(c)) && w.len() > 1).count();
            !builds && capital && small >= 1 && small + 1 >= tokens && (asks && tokens >= 2 || tokens >= 5) || tokens == 1 && asks && chat(words[0])
        }
        1 if tokens == 1 => !builds && (is(ALONE, &first) || (asks && chat(&first))),
        1 => (asks || tokens <= 3) && (!builds || asks) && known * 5 >= tokens,
        _ => known * 3 >= tokens,
    }
}

/// Selected on purpose in an editor or a terminal: only text that is language beyond doubt.
pub fn surely_language(text: &str) -> bool {
    let rest = words_only(text);
    is_language(text) && (hebrew_words(&rest) >= 1 || [chat as fn(&str) -> bool, abroad::everyday].iter().any(|f| plain_words(&rest).iter().filter(|w| f(w)).count() >= 2) || reads_foreign(&rest))
}

/// Cyrillic or Arabic words, which code hardly has.
fn reads_foreign(text: &str) -> bool {
    text.split_whitespace().filter(|w| w.chars().filter(|c| ('\u{400}'..='\u{52f}').contains(c) || ('\u{620}'..='\u{6ff}').contains(c)).count() > 1).count() >= 2
}

/// Every piece of the source is in the output, exactly and as many times.
pub fn intact(source: &str, output: &str) -> bool {
    let all: Vec<&str> = pieces(source).into_iter().map(|(a, b)| &source[a..b]).collect();
    // A piece can be part of another one, so compare with how often it is in the source as a whole.
    all.iter().all(|p| output.matches(p).count() == source.matches(p).count())
}

/// Code editors on web pages, by the class names, identifiers and descriptions of the field.
pub fn is_code_field(marks: &str) -> bool {
    let marks = marks.to_lowercase();
    ["monaco", "codemirror", "cm-content", "cm-editor", "cm-line", "ace_text-input", "ace_editor", "code-editor", "code editor", "codeeditor", "sql editor", "sql-editor", "xterm"].iter().any(|m| marks.contains(m))
}

/// Editors and terminals, by macOS bundle identifier.
pub fn is_code_app(id: &str) -> bool {
    const APPS: [&str; 30] = [
        "com.microsoft.vscode", "com.vscodium", "com.todesktop.230313mzl4w4u92", "com.exafunction.windsurf", "com.trae.",
        "com.apple.dt.xcode", "com.jetbrains.", "com.google.android.studio", "dev.zed.", "com.sublimetext.", "com.sublimehq.",
        "com.panic.nova", "com.barebones.bbedit", "com.macromates.textmate", "org.vim.macvim", "com.neovide.", "org.gnu.emacs",
        "com.coteditor.", "com.apple.terminal", "com.googlecode.iterm2", "dev.warp.", "com.mitchellh.ghostty", "net.kovidgoyal.kitty",
        "org.alacritty", "io.alacritty", "com.github.wez.wezterm", "co.zeit.hyper", "org.tabby", "com.raphaelamorim.rio", "com.apple.scripteditor2",
    ];
    let id = id.to_lowercase();
    APPS.iter().any(|a| id.starts_with(a))
}

#[cfg(test)]
#[path = "speech_tests.rs"]
mod tests;
