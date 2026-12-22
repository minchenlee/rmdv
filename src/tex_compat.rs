//! Display math as notes write it, made ready for `iced_math`.
//!
//! `iced_math` typesets one well-formed formula from Latin Modern Math. Notes
//! hold more than that: `\bm`, `\boxed`, `\tag`, `\newcommand`, a bare
//! `a &= b \\ …`, spacing commands, and Chinese in `\text{…}`. [`prepare`]
//! rewrites those to what it understands; characters its font lacks go in as
//! stand-in glyphs that [`Prepared::finish`] turns into SVG text.
//!
//! `\cancel` and the other strokes are left alone on purpose: dropping the
//! stroke would change what the formula says, so it shows as source.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

/// Commands defined in terms of ones the renderer knows: name, number of
/// arguments, replacement. Only the ones a formula uses are defined.
const MACROS: &[(&str, u8, &str)] = &[
    // Fonts.
    ("bm", 1, r"\boldsymbol{#1}"),
    ("bold", 1, r"\mathbf{#1}"),
    ("pmb", 1, r"\boldsymbol{#1}"),
    ("mathscr", 1, r"\mathcal{#1}"),
    ("mathbbm", 1, r"\mathbb{#1}"),
    ("mathds", 1, r"\mathbb{#1}"),
    ("Bbb", 1, r"\mathbb{#1}"),
    ("frak", 1, r"\mathfrak{#1}"),
    // Boxes and structure whose frame or link the renderer cannot draw.
    ("boxed", 1, "{#1}"),
    ("mathop", 1, "{#1}"),
    ("mathrel", 1, "{#1}"),
    ("mathbin", 1, "{#1}"),
    ("mathord", 1, "{#1}"),
    ("mathinner", 1, "{#1}"),
    ("mathopen", 1, "{#1}"),
    ("mathclose", 1, "{#1}"),
    ("mathpunct", 1, "{#1}"),
    ("smash", 1, "{#1}"),
    ("mathclap", 1, "{#1}"),
    ("mathllap", 1, "{#1}"),
    ("mathrlap", 1, "{#1}"),
    ("ensuremath", 1, "{#1}"),
    ("href", 2, "{#2}"),
    ("raisebox", 2, "{#2}"),
    ("prescript", 3, "{}^{#1}_{#2}{#3}"),
    ("sideset", 3, "{}#1#3{}#2"),
    ("xRightarrow", 1, r"\overset{#1}{\Longrightarrow}"),
    ("xLeftarrow", 1, r"\overset{#1}{\Longleftarrow}"),
    ("xLeftrightarrow", 1, r"\overset{#1}{\Longleftrightarrow}"),
    ("xleftrightarrow", 1, r"\overset{#1}{\longleftrightarrow}"),
    ("xmapsto", 1, r"\overset{#1}{\longmapsto}"),
    ("xlongequal", 1, r"\overset{#1}{=}"),
    // Operators.
    ("mod", 1, "\\text{\u{2003}mod\u{2005}}#1"),
    ("cosec", 0, r"\operatorname{cosec}"),
    ("cotg", 0, r"\operatorname{cotg}"),
    ("argmax", 0, r"\operatorname{argmax}"),
    ("argmin", 0, r"\operatorname{argmin}"),
    ("injlim", 0, r"\operatorname{injlim}"),
    ("projlim", 0, r"\operatorname{projlim}"),
    ("varlimsup", 0, r"\overline{\lim}"),
    ("varliminf", 0, r"\underline{\lim}"),
    ("tr", 0, r"\operatorname{tr}"),
    ("Tr", 0, r"\operatorname{Tr}"),
    ("rank", 0, r"\operatorname{rank}"),
    ("diag", 0, r"\operatorname{diag}"),
    ("sgn", 0, r"\operatorname{sgn}"),
    ("sign", 0, r"\operatorname{sign}"),
    ("softmax", 0, r"\operatorname{softmax}"),
    ("tg", 0, r"\operatorname{tg}"),
    ("ctg", 0, r"\operatorname{ctg}"),
    ("arctg", 0, r"\operatorname{arctg}"),
    ("sh", 0, r"\operatorname{sh}"),
    ("ch", 0, r"\operatorname{ch}"),
    ("th", 0, r"\operatorname{th}"),
    ("idotsint", 0, r"\int\cdots\int"),
    ("dotsint", 0, r"\int\cdots\int"),
    // Number sets.
    ("R", 0, r"\mathbb{R}"),
    ("N", 0, r"\mathbb{N}"),
    ("Z", 0, r"\mathbb{Z}"),
    ("Q", 0, r"\mathbb{Q}"),
    ("C", 0, r"\mathbb{C}"),
    ("reals", 0, r"\mathbb{R}"),
    ("Reals", 0, r"\mathbb{R}"),
    ("natnums", 0, r"\mathbb{N}"),
    ("cnums", 0, r"\mathbb{C}"),
    ("Complex", 0, r"\mathbb{C}"),
    // Physics.
    ("abs", 1, r"\left|#1\right|"),
    ("norm", 1, r"\left\|#1\right\|"),
    ("bra", 1, r"\langle #1|"),
    ("ket", 1, r"|#1\rangle"),
    ("braket", 1, r"\langle #1\rangle"),
    ("Bra", 1, r"\left\langle #1\right|"),
    ("Ket", 1, r"\left|#1\right\rangle"),
    ("dv", 2, r"\frac{\mathrm{d}#1}{\mathrm{d}#2}"),
    ("pdv", 2, r"\frac{\partial #1}{\partial #2}"),
    ("dd", 1, r"\mathrm{d}#1"),
    ("vb", 1, r"\mathbf{#1}"),
    // Symbols: other names, and signs the font has no glyph for.
    ("surd", 0, "√"),
    ("bigstar", 0, "★"),
    ("blacklozenge", 0, "⧫"),
    ("diagup", 0, "╱"),
    ("diagdown", 0, "╲"),
    ("doublecup", 0, "⋓"),
    ("doublecap", 0, "⋒"),
    ("Finv", 0, "Ⅎ"),
    ("backepsilon", 0, "϶"),
    ("circledS", 0, "Ⓢ"),
    ("dashleftarrow", 0, "⇠"),
    ("dashrightarrow", 0, "⇢"),
    ("digamma", 0, "ϝ"),
    ("doublebarwedge", 0, "⩞"),
    ("lmoustache", 0, "⎰"),
    ("rmoustache", 0, "⎱"),
    ("pitchfork", 0, "⋔"),
    ("precapprox", 0, "⪷"),
    ("precnapprox", 0, "⪹"),
    ("precneqq", 0, "⪵"),
    ("subseteqq", 0, "⫅"),
    ("subsetneqq", 0, "⫋"),
    ("succapprox", 0, "⪸"),
    ("succnapprox", 0, "⪺"),
    ("succneqq", 0, "⪶"),
    ("supseteqq", 0, "⫆"),
    ("supsetneqq", 0, "⫌"),
    ("triangleleft", 0, "◃"),
    ("triangleright", 0, "▹"),
    ("Coloneqq", 0, "⩴"),
    ("llbracket", 0, "⟦"),
    ("rrbracket", 0, "⟧"),
    ("varvdots", 0, r"\vdots"),
    ("aa", 0, r"\text{å}"),
    ("AA", 0, r"\text{Å}"),
    ("bull", 0, r"\bullet"),
    ("infin", 0, r"\infty"),
    ("empty", 0, r"\emptyset"),
    ("exist", 0, r"\exists"),
    ("sub", 0, r"\subset"),
    ("sube", 0, r"\subseteq"),
    ("supe", 0, r"\supseteq"),
    ("larr", 0, r"\leftarrow"),
    ("rarr", 0, r"\rightarrow"),
    ("lArr", 0, r"\Leftarrow"),
    ("rArr", 0, r"\Rightarrow"),
    ("Larr", 0, r"\Leftarrow"),
    ("Rarr", 0, r"\Rightarrow"),
    ("harr", 0, r"\leftrightarrow"),
    ("hArr", 0, r"\Leftrightarrow"),
    ("Harr", 0, r"\Leftrightarrow"),
    ("lrarr", 0, r"\leftrightarrow"),
    ("Lrarr", 0, r"\Leftrightarrow"),
    ("uarr", 0, r"\uparrow"),
    ("darr", 0, r"\downarrow"),
    ("lang", 0, r"\langle"),
    ("rang", 0, r"\rangle"),
    ("Dagger", 0, r"\ddagger"),
    ("image", 0, r"\Im"),
    ("real", 0, r"\Re"),
    ("weierp", 0, r"\wp"),
    ("alef", 0, r"\aleph"),
    ("thetasym", 0, r"\vartheta"),
    ("plusmn", 0, r"\pm"),
    ("sdot", 0, r"\cdot"),
    ("sect", 0, "§"),
];

/// Commands that mark up a formula without drawing anything.
const SILENT: &[&str] = &[
    "nonumber",
    "notag",
    "limits",
    "nolimits",
    "allowbreak",
    "nobreak",
    "relax",
    "hfill",
    "null",
    "tiny",
    "scriptsize",
    "footnotesize",
    "small",
    "normalsize",
    "large",
    "Large",
    "LARGE",
    "huge",
    "Huge",
    "centering",
];

/// Commands that set their argument as text, and the font around it.
const TEXT: &[(&str, &str)] = &[
    ("text", ""),
    ("textrm", ""),
    ("textnormal", ""),
    ("textup", ""),
    ("textmd", ""),
    ("mbox", ""),
    ("hbox", ""),
    ("fbox", ""),
    ("rlap", ""),
    ("llap", ""),
    ("clap", ""),
    ("url", ""),
    ("textbf", "mathbf"),
    ("textit", "mathit"),
    ("emph", "mathit"),
    ("textsf", "mathsf"),
    ("texttt", "mathtt"),
];

/// Commands whose argument picks its own letters: a font, a color name.
const LETTERS_AS_WRITTEN: &[&str] = &[
    "mathrm",
    "mathbf",
    "mathit",
    "mathsf",
    "mathtt",
    "mathbb",
    "mathcal",
    "mathfrak",
    "mathscr",
    "mathnormal",
    "mathbfit",
    "mathsfit",
    "boldsymbol",
    "bm",
    "bold",
    "pmb",
    "vb",
    "Bbb",
    "frak",
    "mathbbm",
    "mathds",
    "color",
    "textcolor",
    "colorbox",
];

/// Glyphs about one em wide that stand in for a character the math font
/// lacks. No command produces them, so each is found again in the SVG.
const STAND_INS: &str = "𝕭𝕯𝕹𝕺𝕻𝕼𝕽𝕾𝖁𝖄𝛁𝛡𝜟𝜵𝝕𝝡𝞏𝞛𝟉⟚⟛⟝⟞⤆⤇⬄⬅⬌⬚⬱➡⇦⇨⇶";

const CJK_FONTS: &str =
    "Noto Sans TC, PingFang TC, PingFang SC, Noto Sans CJK TC, Noto Sans SC, Microsoft JhengHei, Microsoft YaHei, sans-serif";

/// A formula ready to render.
#[derive(Debug)]
pub struct Prepared {
    pub tex: String,
    /// Stand-in glyph and the character it stands for.
    stand_ins: Vec<(char, char)>,
}

/// The relation `\not` makes of `relation`, given as its character.
pub(crate) fn negated(relation: &str) -> Option<char> {
    const PAIRS: &[(&str, char)] = &[
        ("=", '≠'),
        ("<", '≮'),
        (">", '≯'),
        ("∈", '∉'),
        ("∋", '∌'),
        ("⊂", '⊄'),
        ("⊃", '⊅'),
        ("⊆", '⊈'),
        ("⊇", '⊉'),
        ("≡", '≢'),
        ("∼", '≁'),
        ("≃", '≄'),
        ("≅", '≇'),
        ("≈", '≉'),
        ("≤", '≰'),
        ("≥", '≱'),
        ("∣", '∤'),
        ("∥", '∦'),
        ("∃", '∄'),
        ("→", '↛'),
        ("←", '↚'),
        ("⇒", '⇏'),
        ("⇐", '⇍'),
        ("⇔", '⇎'),
    ];
    PAIRS.iter().find(|(r, _)| *r == relation).map(|(_, n)| *n)
}

/// Rewrite `src` for the renderer.
pub fn prepare(src: &str) -> Prepared {
    let chars: Vec<char> = src.trim().chars().collect();
    let mut w = Rewriter {
        s: &chars,
        i: 0,
        used: Vec::new(),
        own: Vec::new(),
        prelude: String::new(),
        tag: None,
        italic: true,
    };
    let mut body = w.run();
    if needs_aligned(&body) {
        body = format!(r"\begin{{aligned}}{body}\end{{aligned}}");
    }
    if let Some(tag) = w.tag.take() {
        body.push_str(&format!("\\text{{\u{2003}\u{2003}{tag}}}"));
    }
    let mut prelude = String::new();
    let mut pending = std::mem::take(&mut w.used);
    let mut defined: Vec<String> = Vec::new();
    while let Some(name) = pending.pop() {
        if defined.contains(&name) || w.own.contains(&name) {
            continue;
        }
        if let Some((_, args, to)) = MACROS.iter().find(|(n, _, _)| *n == name) {
            let params: String = (1..=*args).map(|n| format!("#{n}")).collect();
            prelude.push_str(&format!("\\def\\{name}{params}{{{to} }}"));
        }
        defined.push(name);
    }
    let mut p = Prepared {
        tex: format!("{prelude}{}{body}", w.prelude),
        stand_ins: Vec::new(),
    };
    let foreign: Vec<char> = p.tex.chars().filter(|c| is_cjk(*c)).collect();
    for c in foreign {
        p.stand_in(c);
    }
    p
}

impl Prepared {
    /// Put a stand-in glyph where `c` is. False when it already has one, is
    /// not in the formula, or none is left.
    pub fn stand_in(&mut self, c: char) -> bool {
        if c.is_ascii() || !self.tex.contains(c) {
            return false;
        }
        let free = STAND_INS.chars().find(|g| !self.tex.contains(*g));
        let Some(g) = free else {
            return false;
        };
        self.tex = self.tex.replace(c, &g.to_string());
        self.stand_ins.push((g, c));
        true
    }

    /// Replace each stand-in glyph's outline in `svg` by the character it
    /// stands for, set as text. `outline` gives a stand-in's path data.
    pub fn finish(&self, svg: String, outline: impl Fn(char) -> Option<Outline>) -> String {
        let mut svg = svg;
        for &(glyph, c) in &self.stand_ins {
            let Some(o) = outline(glyph) else { continue };
            let end = format!(" d=\"{}\"/>", o.path);
            const START: &str = "<path transform=\"matrix(";
            while let Some(at) = svg.find(&end) {
                let Some(start) = svg[..at].rfind(START) else {
                    break;
                };
                let nums: Vec<f32> = svg[start + START.len()..at]
                    .trim_end_matches([')', '"'])
                    .split(' ')
                    .filter_map(|n| n.parse().ok())
                    .collect();
                let [scale, _, _, _, x, y] = nums[..] else {
                    break;
                };
                // Font units are 1000 to the em.
                let em = scale * 1000.0;
                let text = format!(
                    "<text x=\"{}\" y=\"{y}\" font-size=\"{}\" text-anchor=\"middle\" font-family=\"{CJK_FONTS}\">{}</text>",
                    x + em * o.width / 2.0,
                    em * 0.94,
                    escape(c),
                );
                svg.replace_range(start..at + end.len(), &text);
            }
        }
        svg
    }
}

/// A stand-in glyph as the renderer draws it: its path and its width in em.
#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    pub path: String,
    pub width: f32,
}

/// [`Outline`] of `glyph`, from `render`, which draws one formula as SVG.
pub fn outline_of(
    glyph: char,
    px: f32,
    render: impl Fn(&str) -> Option<String>,
) -> Option<Outline> {
    static SEEN: LazyLock<Mutex<HashMap<char, Outline>>> = LazyLock::new(Mutex::default);
    if let Some(o) = SEEN.lock().ok()?.get(&glyph) {
        return Some(o.clone());
    }
    let svg = render(&format!("\\text{{{glyph}}}"))?;
    let between = |open: &str| {
        let from = svg.find(open)? + open.len();
        Some(&svg[from..from + svg[from..].find('"')?])
    };
    let path = between(" d=\"")?.to_string();
    let width = (between("width=\"")?.parse::<f32>().ok()? - 2.0) / px;
    let o = Outline { path, width };
    SEEN.lock().ok()?.insert(glyph, o.clone());
    Some(o)
}

fn escape(c: char) -> Cow<'static, str> {
    match c {
        '<' => "&lt;".into(),
        '>' => "&gt;".into(),
        '&' => "&amp;".into(),
        c => c.to_string().into(),
    }
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF | 0x20000..=0x2FA1F)
}

/// Spacing commands as the space characters the renderer keeps; it drops
/// the commands themselves.
fn space(name: &str) -> Option<&'static str> {
    Some(match name {
        "," | "thinspace" => "\u{2009}",
        ":" | ">" | "medspace" => "\u{2005}",
        ";" | "thickspace" => "\u{2004}",
        " " | "space" | "nobreakspace" => "\u{2005}",
        "enspace" | "enskip" => "\u{2002}",
        "quad" => "\u{2003}",
        "qquad" => "\u{2003}\u{2003}",
        "phantom" | "hphantom" => "\u{2002}",
        _ => return None,
    })
}

/// `&` or `\\` outside every environment: rows with nothing to hold them,
/// which other renderers align on their own.
fn needs_aligned(tex: &str) -> bool {
    let (mut env, mut group) = (0i32, 0i32);
    let mut rest = tex;
    while let Some(c) = rest.chars().next() {
        if let Some(r) = rest.strip_prefix(r"\begin") {
            env += 1;
            rest = r;
        } else if let Some(r) = rest.strip_prefix(r"\end") {
            env -= 1;
            rest = r;
        } else if let Some(r) = rest.strip_prefix(r"\\") {
            if env == 0 && group == 0 {
                return true;
            }
            rest = r;
        } else if c == '\\' {
            let skip = rest[1..].chars().next().map_or(0, char::len_utf8);
            rest = &rest[1 + skip..];
        } else {
            match c {
                '{' => group += 1,
                '}' => group -= 1,
                '&' if env == 0 && group == 0 => return true,
                _ => {}
            }
            rest = &rest[c.len_utf8()..];
        }
    }
    false
}

struct Rewriter<'a> {
    s: &'a [char],
    i: usize,
    /// Commands seen, to define the ones in [`MACROS`].
    used: Vec<String>,
    /// Commands the formula defines itself.
    own: Vec<String>,
    /// The formula's own definitions, moved to its start.
    prelude: String,
    tag: Option<String>,
    /// Letters are variables, set in math italic.
    italic: bool,
}

impl Rewriter<'_> {
    fn run(&mut self) -> String {
        let mut out = String::with_capacity(self.s.len());
        while let Some(&c) = self.s.get(self.i) {
            self.i += 1;
            match c {
                '\\' => self.command(&mut out),
                // A comment runs to the end of its line.
                '%' => {
                    while self.s.get(self.i).is_some_and(|&c| c != '\n') {
                        self.i += 1;
                    }
                }
                '~' => out.push_str("\\text{\u{2005}}"),
                c if self.italic => out.push(crate::tex_unicode::italic(c)),
                c => out.push(c),
            }
        }
        out
    }

    fn command(&mut self, out: &mut String) {
        let start = self.i;
        while self.s.get(self.i).is_some_and(char::is_ascii_alphabetic) {
            self.i += 1;
        }
        if self.i == start {
            self.i = (self.i + 1).min(self.s.len());
        }
        let name: String = self.s[start..self.i].iter().collect();
        match name.as_str() {
            "operatorname" => {
                self.i += usize::from(self.s.get(self.i) == Some(&'*'));
                let arg = self.group().unwrap_or_default();
                let mut upright = arg;
                for cmd in [r"\,", r"\;", r"\:", r"\!", r"\ "] {
                    upright = upright.replace(cmd, "");
                }
                out.push_str(&format!(r"\operatorname{{{upright}}}"));
            }
            n if TEXT.iter().any(|(t, _)| *t == n) => {
                let font = TEXT.iter().find(|(t, _)| *t == n).map_or("", |t| t.1);
                let arg = self.group().unwrap_or_default();
                if font.is_empty() {
                    out.push_str(&format!(r"\text{{{arg}}}"));
                } else {
                    out.push_str(&format!(r"\{font}{{\text{{{arg}}}}}"));
                }
            }
            n if LETTERS_AS_WRITTEN.contains(&n) => {
                out.push_str(&format!("\\{name}"));
                let italic = std::mem::replace(&mut self.italic, false);
                if let Some(arg) = self.group() {
                    let arg = self.nested(&arg);
                    out.push_str(&format!("{{{arg}}}"));
                } else {
                    self.skip_spaces();
                    if let Some(&c) = self.s.get(self.i).filter(|c| c.is_alphanumeric()) {
                        self.i += 1;
                        out.push_str(&format!("{{{c}}}"));
                    }
                }
                self.italic = italic;
                self.used.push(name);
            }
            "not" => {
                self.skip_spaces();
                let command = self.peek_command();
                let (next, len) = match &command {
                    Some(c) => (
                        crate::tex_unicode::to_unicode(&format!("\\{c}")),
                        c.len() + 1,
                    ),
                    None => (
                        self.s.get(self.i).map(char::to_string).unwrap_or_default(),
                        1,
                    ),
                };
                // The renderer drops the stroke of a `\not` it is given,
                // which would turn "not equal" into "equal".
                match negated(&next) {
                    Some(c) => {
                        self.i += len;
                        out.push(c);
                    }
                    None => out.push_str(r"\not@"),
                }
            }
            // Old font switches hold to the end of their group.
            "rm" | "bf" | "it" | "sf" | "tt" | "cal" => {
                self.italic = false;
                out.push_str(&format!("\\{name}"));
            }
            "phantom" | "hphantom" => {
                self.group();
                out.push_str(&format!("\\text{{{}}}", space(&name).unwrap_or(" ")));
            }
            "vphantom" | "label" | "require" => {
                self.group();
            }
            "rule" => {
                self.group();
                self.group();
            }
            "hspace" | "hskip" | "kern" | "mkern" | "mskip" => self.length(out),
            "tag" => {
                let starred = self.s.get(self.i) == Some(&'*');
                self.i += usize::from(starred);
                if let Some(t) = self.group() {
                    self.tag = Some(if starred { t } else { format!("({t})") });
                }
            }
            "substack" => {
                if let Some(arg) = self.group() {
                    let arg = self.nested(&arg);
                    out.push_str(&format!(r"\begin{{subarray}}{{c}}{arg}\end{{subarray}}"));
                }
            }
            "ce" => {
                if let Some(arg) = self.group() {
                    out.push_str(&chemistry(&arg));
                }
            }
            "newcommand" | "renewcommand" | "providecommand" | "DeclareMathOperator" => {
                self.definition(&name)
            }
            "begin" | "end" => {
                let env = self.group().unwrap_or_default();
                self.environment(&name, &env, out);
            }
            n if SILENT.contains(&n) => {}
            n if space(n).is_some() => {
                out.push_str(&format!("\\text{{{}}}", space(n).unwrap_or_default()));
            }
            "!" => {}
            // The extra room of `\\[4pt]` is not drawn.
            "\\" => {
                out.push_str(r"\\");
                let rest = &self.s[self.i..];
                if rest.first() == Some(&'[')
                    && rest
                        .get(1)
                        .is_some_and(|c| c.is_ascii_digit() || "-.".contains(*c))
                {
                    if let Some(end) = rest.iter().position(|&c| c == ']') {
                        self.i += end + 1;
                    }
                }
            }
            "genfrac" => {
                let open = self.group().unwrap_or_default();
                for _ in 0..3 {
                    self.group();
                }
                let like = if open.trim() == "(" { "binom" } else { "frac" };
                out.push_str(&format!("\\{like}"));
            }
            _ => {
                if name == "def" {
                    if let Some(own) = self.peek_command() {
                        self.own.push(own);
                    }
                }
                if self.italic {
                    if let Some(greek) = crate::tex_unicode::italic_greek(&name) {
                        out.push(greek);
                        return;
                    }
                }
                out.push('\\');
                out.push_str(&name);
                self.used.push(name);
            }
        }
    }

    fn environment(&mut self, which: &str, env: &str, out: &mut String) {
        let begin = which == "begin";
        match env {
            // One formula, numbered or not.
            "equation" | "equation*" | "subequations" | "math" | "displaymath" => {}
            "eqnarray" | "eqnarray*" => out.push_str(if begin {
                r"\begin{array}{rcl}"
            } else {
                r"\end{array}"
            }),
            _ => {
                out.push('\\');
                out.push_str(which);
                out.push_str(&format!("{{{env}}}"));
                // Column letters are not variables.
                if begin && matches!(env, "array" | "subarray" | "alignedat" | "alignat") {
                    if let Some(columns) = self.group() {
                        out.push_str(&format!("{{{columns}}}"));
                    }
                }
            }
        }
    }

    /// `\newcommand{\X}[2]{body}` as `\def\X#1#2{body}`.
    fn definition(&mut self, kind: &str) {
        let name = match self.group() {
            Some(n) => n.trim().trim_start_matches('\\').to_string(),
            None => {
                self.skip_spaces();
                self.i += 1;
                let start = self.i.min(self.s.len());
                while self.s.get(self.i).is_some_and(char::is_ascii_alphabetic) {
                    self.i += 1;
                }
                self.s[start..self.i.min(self.s.len())].iter().collect()
            }
        };
        let mut args = 0u8;
        if self.s.get(self.i) == Some(&'[') {
            args = self
                .s
                .get(self.i + 1)
                .and_then(|c| c.to_digit(10))
                .map_or(0, |d| d as u8);
            while self.s.get(self.i).is_some_and(|&c| c != ']') {
                self.i += 1;
            }
            self.i += 1;
        }
        let Some(body) = self.group() else { return };
        let body = if kind == "DeclareMathOperator" {
            format!(r"\operatorname{{{}}}", body.replace(r"\,", ""))
        } else {
            self.nested(&body)
        };
        let params: String = (1..=args).map(|n| format!("#{n}")).collect();
        self.prelude
            .push_str(&format!("\\def\\{name}{params}{{{body}}}"));
        self.own.push(name);
    }

    /// `{1em}` or `1em` as a space of about that width.
    fn length(&mut self, out: &mut String) {
        let len = match self.group() {
            Some(l) => l,
            None => {
                let start = self.i;
                while self
                    .s
                    .get(self.i)
                    .is_some_and(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | ' '))
                {
                    self.i += 1;
                }
                self.i = (self.i + 2).min(self.s.len());
                self.s[start..self.i].iter().collect()
            }
        };
        let len = len.trim();
        let digits = len.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        let n: f32 = digits.trim().parse().unwrap_or(0.0);
        let em = match &len[digits.len()..] {
            "em" => n,
            "ex" => n * 0.45,
            "mu" => n / 18.0,
            "cm" => n * 2.8,
            "mm" => n * 0.28,
            _ => n / 10.0,
        };
        let sixths = (em.clamp(0.0, 8.0) * 6.0).round() as usize;
        if sixths > 0 {
            out.push_str(&format!("\\text{{{}}}", "\u{2006}".repeat(sixths)));
        }
    }

    /// Rewrite an argument taken out with [`Self::group`].
    fn nested(&mut self, tex: &str) -> String {
        let chars: Vec<char> = tex.chars().collect();
        let mut w = Rewriter {
            s: &chars,
            i: 0,
            used: Vec::new(),
            own: Vec::new(),
            prelude: String::new(),
            tag: None,
            italic: self.italic,
        };
        let out = w.run();
        self.used.append(&mut w.used);
        out
    }

    fn skip_spaces(&mut self) {
        while self.s.get(self.i).is_some_and(|c| c.is_whitespace()) {
            self.i += 1;
        }
    }

    /// The `{group}` that comes next, without its braces.
    fn group(&mut self) -> Option<String> {
        let back = self.i;
        self.skip_spaces();
        if self.s.get(self.i) != Some(&'{') {
            self.i = back;
            return None;
        }
        let start = self.i + 1;
        let mut depth = 0;
        let mut j = self.i;
        while let Some(c) = self.s.get(j) {
            match c {
                '\\' => j += 1,
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                self.i = j + 1;
                return Some(self.s[start..j].iter().collect());
            }
            j += 1;
        }
        self.i = back;
        None
    }

    fn peek_command(&self) -> Option<String> {
        let rest = &self.s[self.i.min(self.s.len())..];
        let at = rest.iter().position(|c| !c.is_whitespace())?;
        if rest[at] != '\\' {
            return None;
        }
        Some(
            rest[at + 1..]
                .iter()
                .take_while(|c| c.is_ascii_alphabetic())
                .collect(),
        )
    }
}

/// The common part of mhchem's `\ce{…}`: digits after an element are
/// subscripts, `^…` and a trailing sign are charges, `->` is an arrow.
fn chemistry(src: &str) -> String {
    let mut out = String::from(r"\mathrm{");
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let prev = i.checked_sub(1).map(|p| chars[p]);
        let rest: String = chars[i..].iter().take(3).collect();
        if rest.starts_with("<=>") {
            out.push_str(r"\rightleftharpoons ");
            i += 3;
        } else if rest.starts_with("->") {
            out.push_str(r"\rightarrow ");
            i += 2;
        } else if rest.starts_with("<-") {
            out.push_str(r"\leftarrow ");
            i += 2;
        } else if c.is_ascii_digit() && prev.is_some_and(|p| p.is_alphabetic() || ")]".contains(p))
        {
            let end = (i..chars.len())
                .find(|&j| !chars[j].is_ascii_digit())
                .unwrap_or(chars.len());
            out.push_str(&format!(
                "_{{{}}}",
                chars[i..end].iter().collect::<String>()
            ));
            i = end;
        } else if c == '^' && chars.get(i + 1) != Some(&'{') {
            let end = (i + 1..chars.len())
                .find(|&j| !(chars[j].is_ascii_digit() || "+-".contains(chars[j])))
                .unwrap_or(chars.len());
            out.push_str(&format!(
                "^{{{}}}",
                chars[i + 1..end].iter().collect::<String>()
            ));
            i = end;
        } else if "+-".contains(c)
            && prev.is_some_and(|p| !p.is_whitespace())
            && chars.get(i + 1).is_none_or(|n| n.is_whitespace())
        {
            out.push_str(&format!("^{{{c}}}"));
            i += 1;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out.push('}');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tex(src: &str) -> String {
        prepare(src).tex
    }

    #[test]
    fn a_negated_relation_keeps_its_meaning() {
        for (src, want) in [(r"a \not= b", '≠'), (r"a \not\in b", '∉')] {
            let out = tex(src);
            assert!(
                out.contains(want) || out.contains(r"\ne") || out.contains(r"\notin"),
                "{src} -> {out}"
            );
        }
        assert_eq!(negated("="), Some('≠'));
        assert_eq!(negated("x"), None);
    }

    #[test]
    fn lines_without_an_environment_get_one() {
        assert!(needs_aligned(r"a &= b \\ c &= d"));
        assert!(!needs_aligned(r"\begin{aligned} a &= b \end{aligned}"));
        assert!(!needs_aligned(r"50\% \& more"));
        assert!(tex(r"a &= b \\ &= c").contains(r"\begin{aligned}"));
    }

    #[test]
    fn a_note_can_define_its_own_macros() {
        let out = tex(r"\newcommand{\R}{\mathbb{R}} x \in \R");
        assert!(out.contains(r"\def"), "{out}");
        assert!(!out.contains("newcommand"), "{out}");
    }

    #[test]
    fn a_character_the_font_lacks_goes_in_once() {
        let mut math = prepare("中 = x");
        // CJK is taken care of up front; another try cannot help.
        assert!(!math.stand_in('中'));
        assert!(!math.tex.contains('中'), "{}", math.tex);
    }

    #[test]
    fn broken_tex_does_not_hang() {
        for src in [
            r"\newcommand",
            r"\begin{pmatrix",
            r"\frac{",
            r"\not",
            r"\def\a{\a}\a",
            r"\\[",
            r"\substack{",
            "{{{{",
            "\\",
            "%",
        ] {
            tex(src);
        }
    }
}
