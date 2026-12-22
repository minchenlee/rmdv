//! Inline math (`$…$`) as Unicode text: `$\alpha_i^2 \le \frac{1}{n}$`
//! reads `αᵢ² ≤ 1/n`. It flows inside a paragraph like any other text,
//! wraps, and selects; display math (`$$…$$`) is typeset by `iced_math`
//! instead. What has no Unicode form keeps a readable spelling
//! (`x^(a+b)`, `\unknown` → `unknown`).

/// The Unicode reading of the TeX math `tex`.
pub fn to_unicode(tex: &str) -> String {
    tidy(&convert(tex, 0, false))
}

/// The reading set as math: variables in Unicode math italic (`𝑥`, `𝛼`),
/// digits, operators and function names upright, as TeX sets them. Meant
/// for a math font; [`to_unicode`] stays the plain text for search and
/// copying.
pub fn to_math_text(tex: &str) -> String {
    tidy(&convert(tex, 0, true))
}

/// Deepest nesting (groups, commands' arguments) read as math; past it
/// the rest stays as written, so no input can exhaust the stack.
const MAX_DEPTH: usize = 64;

fn convert(tex: &str, depth: usize, italic: bool) -> String {
    let chars: Vec<char> = tex.chars().collect();
    let mut p = Parser {
        s: &chars,
        i: 0,
        depth,
        compound: false,
        open: false,
        italic,
    };
    p.seq(None)
}

struct Parser<'a> {
    s: &'a [char],
    i: usize,
    depth: usize,
    /// The atom just read is more than one symbol (a fraction, a root,
    /// a `{group}`): a script after it needs parentheses around it.
    compound: bool,
    /// The atom just read is a fraction or a root, which runs into
    /// whatever follows: `\frac{1}{2}3` must not read 1/23.
    open: bool,
    /// Letters are variables, set in math italic.
    italic: bool,
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    /// Items until `end` (a closing `}`) or the end of the input.
    fn seq(&mut self, end: Option<char>) -> String {
        let mut out = String::new();
        // Where the last atom starts in `out`, whether it is compound,
        // and whether it is open (a fraction or a root).
        let mut last = (0, false, false);
        while let Some(c) = self.peek() {
            if Some(c) == end {
                self.i += 1;
                return out;
            }
            match c {
                '^' | '_' => {
                    self.i += 1;
                    // `\frac{2}{3}^2` is (2/3)², not 2/3².
                    if last.1 {
                        let base = out.split_off(last.0);
                        out.push('(');
                        out.push_str(base.trim());
                        out.push(')');
                        last.1 = false;
                    }
                    last.2 = false;
                    let arg = self.arg();
                    // `\log_2 x` reads log₂ x: the space after a function
                    // name moves past its scripts.
                    let spaced = out.ends_with(' ');
                    if spaced {
                        out.pop();
                    }
                    out.push_str(&script(&arg, c == '^'));
                    if spaced {
                        out.push(' ');
                    }
                }
                _ => {
                    let start = out.len();
                    self.compound = false;
                    self.open = false;
                    let atom = self.atom();
                    let (compound, open) = (self.compound, self.open);
                    let mut start = start;
                    if last.2 && atom.trim_start().chars().next().is_some_and(binds) {
                        // `\frac{1}{2}3` is (1/2)3, not 1/23.
                        let prev = out.split_off(last.0);
                        out.push('(');
                        out.push_str(prev.trim());
                        out.push(')');
                        start = out.len();
                        last.2 = false;
                    }
                    if !atom.trim().is_empty() {
                        last = (start, compound, open);
                    }
                    out.push_str(&atom);
                }
            }
        }
        out
    }

    /// One argument: a `{group}`, a command, or one character.
    fn arg(&mut self) -> String {
        self.skip_spaces();
        match self.peek() {
            Some(_) => self.atom(),
            None => String::new(),
        }
    }

    /// `[optional]` after a command, if there.
    fn optional(&mut self) -> Option<String> {
        if self.peek() != Some('[') {
            return None;
        }
        self.i += 1;
        let mut depth = 0;
        let mut inner = String::new();
        while let Some(c) = self.peek() {
            self.i += 1;
            match c {
                '[' => depth += 1,
                ']' if depth == 0 => break,
                ']' => depth -= 1,
                _ => {}
            }
            inner.push(c);
        }
        Some(tidy(&convert(&inner, self.depth + 1, self.italic)))
    }

    fn skip_spaces(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.i += 1;
        }
    }

    fn atom(&mut self) -> String {
        if self.depth >= MAX_DEPTH {
            // Too deep: the rest as written.
            let rest: String = self.s[self.i..].iter().collect();
            self.i = self.s.len();
            return rest;
        }
        self.depth += 1;
        let out = self.atom_inner();
        self.depth -= 1;
        out
    }

    fn atom_inner(&mut self) -> String {
        let Some(c) = self.peek() else {
            return String::new();
        };
        self.i += 1;
        match c {
            '{' => {
                let group = self.seq(Some('}'));
                self.compound = group.trim().chars().filter(|c| !is_combining(*c)).count() > 1;
                group
            }
            '}' => String::new(),
            '~' => " ".into(),
            '\\' => self.command(),
            '-' => "−".into(),
            '*' => "∗".into(),
            '\'' => "′".into(),
            c if c.is_whitespace() => " ".into(),
            c if self.italic && c.is_ascii_alphabetic() => italic(c).to_string(),
            c => c.to_string(),
        }
    }

    /// The next argument with letters upright (`\mathrm{d}`).
    fn upright_arg(&mut self) -> String {
        let was = std::mem::replace(&mut self.italic, false);
        let a = self.arg();
        self.italic = was;
        a
    }

    fn command(&mut self) -> String {
        let start = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            self.i += 1;
        }
        if self.i == start {
            // `\{`, `\,`, `\\` …: one symbol.
            let Some(c) = self.peek() else {
                return String::new();
            };
            self.i += 1;
            return match c {
                ',' | ':' | ';' | ' ' => " ".into(),
                '!' => String::new(),
                '\\' => " ".into(),
                '|' => "‖".into(),
                c => c.to_string(),
            };
        }
        let name: String = self.s[start..self.i].iter().collect();
        match name.as_str() {
            "frac" | "dfrac" | "tfrac" | "cfrac" => {
                let a = self.arg();
                let b = self.arg();
                self.compound = true;
                self.open = true;
                format!("{}/{}", wrap(&a), wrap(&b))
            }
            "binom" | "dbinom" | "tbinom" => {
                let a = self.arg();
                let b = self.arg();
                self.compound = true;
                format!("C({a}, {b})")
            }
            "sqrt" => {
                let n = self.optional();
                let x = self.arg();
                let root = match n.as_deref() {
                    Some("3") => "∛".to_string(),
                    Some("4") => "∜".to_string(),
                    Some(n) => format!("{}√", script(n, true)),
                    None => "√".to_string(),
                };
                self.compound = true;
                self.open = true;
                format!("{root}{}", wrap(&x))
            }
            "text" | "textrm" | "textit" | "textbf" | "textsf" | "texttt" | "textnormal"
            | "emph" | "url" | "mathrm" | "mathit" | "mathbf" | "mathsf" | "mathtt"
            | "mathfrak" | "boldsymbol" | "bm" | "operatorname" | "mbox" | "hbox" | "fbox" => {
                if name == "operatorname" && self.peek() == Some('*') {
                    self.i += 1;
                }
                self.skip_spaces();
                let words = name.starts_with("text")
                    || matches!(name.as_str(), "emph" | "url" | "mbox" | "hbox" | "fbox");
                if self.peek() == Some('{') && words {
                    // Text keeps its spaces and backslashes as written.
                    self.i += 1;
                    let mut depth = 0;
                    let mut out = String::new();
                    while let Some(c) = self.peek() {
                        self.i += 1;
                        match c {
                            '{' => depth += 1,
                            '}' if depth == 0 => break,
                            '}' => depth -= 1,
                            _ => {}
                        }
                        out.push(c);
                    }
                    return out;
                }
                if matches!(name.as_str(), "mathit" | "boldsymbol" | "bm") {
                    self.arg()
                } else {
                    self.upright_arg()
                }
            }
            "mathbb" | "mathbbm" | "mathds" => {
                self.upright_arg().chars().map(double_struck).collect()
            }
            "mathcal" | "mathscr" => self.upright_arg().chars().map(script_letter).collect(),
            "hat" | "widehat" => accent(&self.arg(), '\u{302}'),
            "bar" | "overline" => accent(&self.arg(), '\u{305}'),
            "tilde" | "widetilde" => accent(&self.arg(), '\u{303}'),
            "vec" | "overrightarrow" => accent(&self.arg(), '\u{20d7}'),
            "dot" => accent(&self.arg(), '\u{307}'),
            "ddot" => accent(&self.arg(), '\u{308}'),
            "underline" => accent(&self.arg(), '\u{332}'),
            "check" => accent(&self.arg(), '\u{30c}'),
            "breve" => accent(&self.arg(), '\u{306}'),
            "acute" => accent(&self.arg(), '\u{301}'),
            "grave" => accent(&self.arg(), '\u{300}'),
            "mathring" => accent(&self.arg(), '\u{30a}'),
            // The words over and under a brace follow it as scripts.
            "overbrace" | "underbrace" | "boxed" | "mathop" | "mathrel" | "mathbin" | "mathord"
            | "smash" | "ensuremath" => self.arg(),
            "overset" | "stackrel" | "underset" => {
                let mark = self.arg();
                let base = self.arg();
                format!("{base}{}", script(&mark, name != "underset"))
            }
            "xrightarrow" | "xleftarrow" => {
                self.optional();
                let over = self.arg();
                let arrow = if name == "xrightarrow" { '→' } else { '←' };
                if over.trim().is_empty() {
                    return format!(" {arrow} ");
                }
                format!(" {arrow}{} ", script(&over, true))
            }
            "textcolor" | "href" => {
                self.upright_arg();
                self.arg()
            }
            "color" | "label" | "vphantom" | "require" | "hspace" => {
                self.upright_arg();
                " ".into()
            }
            "phantom" | "hphantom" => {
                self.arg();
                " ".into()
            }
            "tag" => format!("  ({})", self.upright_arg()),
            "ce" => chemistry(&self.upright_arg()),
            "abs" => format!("|{}|", self.arg()),
            "norm" => format!("‖{}‖", self.arg()),
            "bra" => format!("⟨{}|", self.arg()),
            "ket" => format!("|{}⟩", self.arg()),
            "braket" => format!("⟨{}⟩", self.arg()),
            "not" => {
                self.skip_spaces();
                let relation = self.arg();
                crate::tex_compat::negated(relation.trim())
                    .map_or_else(|| format!("{relation}\u{338}"), String::from)
            }
            "begin" => self.environment(),
            "end" => {
                self.upright_arg();
                String::new()
            }
            "hline" | "nonumber" | "notag" | "middle" | "Biggl" | "Biggr" | "biggl" | "biggr"
            | "scriptstyle" | "scriptscriptstyle" | "rm" | "bf" | "it" => String::new(),
            "left" | "right" | "big" | "Big" | "bigg" | "Bigg" | "bigl" | "bigr" | "Bigl"
            | "Bigr" | "displaystyle" | "textstyle" | "limits" | "nolimits" => {
                // `\left.` is an invisible delimiter.
                if matches!(name.as_str(), "left" | "right") && self.peek() == Some('.') {
                    self.i += 1;
                }
                String::new()
            }
            "quad" => "  ".into(),
            "qquad" => "    ".into(),
            "pmod" => format!(" (mod {})", self.arg()),
            "bmod" | "mod" => " mod ".into(),
            _ => match symbol(&name) {
                Some(s) if self.italic => s.chars().map(italic).collect(),
                Some(s) => s.to_string(),
                None if is_function(&name) => format!("{name} "),
                None => name,
            },
        }
    }
}

impl Parser<'_> {
    /// `{name}…\end{name}` after `\begin`: rows on one line, `(a b; c d)`.
    fn environment(&mut self) -> String {
        let name = self.upright_arg();
        let env = name.trim_end_matches(['*', '∗']);
        if matches!(env, "array" | "alignedat" | "alignat") {
            // The column letters.
            self.upright_arg();
        }
        let start = self.i;
        let (mut depth, mut end) = (0, self.s.len());
        let mut j = start;
        while j < self.s.len() {
            if self.s[j] == '\\' {
                let rest = &self.s[j + 1..];
                let is =
                    |w: &str| w.chars().zip(rest).all(|(a, b)| a == *b) && rest.len() >= w.len();
                if is("begin") {
                    depth += 1;
                } else if is("end") {
                    if depth == 0 {
                        end = j;
                        break;
                    }
                    depth -= 1;
                }
                j += 1;
            }
            j += 1;
        }
        let rows = split_rows(&self.s[start..end]);
        self.i = end;
        if self.i < self.s.len() {
            // `\end{name}`.
            self.i += 4;
            self.upright_arg();
        }
        let rows: Vec<String> = rows
            .iter()
            .map(|cells| {
                let cells: Vec<String> = cells
                    .iter()
                    .map(|c| tidy(convert(c, self.depth + 1, self.italic).trim()))
                    .collect();
                tidy(cells.join(" ").trim())
            })
            .filter(|r| !r.is_empty())
            .collect();
        let body = rows.join("; ");
        self.compound = true;
        let (open, close) = match env {
            "pmatrix" => ("(", ")"),
            "bmatrix" => ("[", "]"),
            "Bmatrix" => ("{", "}"),
            "vmatrix" => ("|", "|"),
            "Vmatrix" => ("‖", "‖"),
            "cases" | "dcases" => ("{", ""),
            "rcases" => ("", "}"),
            _ => ("", ""),
        };
        format!("{open}{body}{close}")
    }
}

/// The cells of each row, split at `&` and `\\` outside groups and inner
/// environments.
fn split_rows(tex: &[char]) -> Vec<Vec<String>> {
    let mut rows = vec![vec![String::new()]];
    let mut depth = 0i32;
    let mut i = 0;
    while i < tex.len() {
        let c = tex[i];
        let rest = &tex[i..];
        let is = |w: &str| rest.len() >= w.len() && w.chars().zip(rest).all(|(a, b)| a == *b);
        if is("\\begin") {
            depth += 1;
        } else if is("\\end") {
            depth -= 1;
        }
        let row = rows.last_mut().expect("one row is always open");
        let cell = row.last_mut().expect("one cell is always open");
        match c {
            '\\' if depth == 0 && is("\\\\") => {
                i += 2;
                // `\\[4pt]`.
                if tex.get(i) == Some(&'[') && tex.get(i + 1).is_some_and(char::is_ascii_digit) {
                    i += tex[i..].iter().position(|&c| c == ']').map_or(0, |p| p + 1);
                }
                rows.push(vec![String::new()]);
                continue;
            }
            '\\' => {
                cell.push(c);
                if let Some(&next) = tex.get(i + 1) {
                    cell.push(next);
                }
                i += 2;
                continue;
            }
            '{' => depth += 1,
            '}' => depth -= 1,
            '&' if depth == 0 => {
                row.push(String::new());
                i += 1;
                continue;
            }
            _ => {}
        }
        cell.push(c);
        i += 1;
    }
    rows
}

/// `H2O` as H₂O: digits after an element or a bracket are subscripts.
fn chemistry(src: &str) -> String {
    let mut out = String::new();
    let mut prev = ' ';
    for c in src.replace("->", " → ").chars() {
        match to_sub(c) {
            Some(sub)
                if c.is_ascii_digit()
                    && (prev.is_alphabetic() || ")]₀₁₂₃₄₅₆₇₈₉".contains(prev)) =>
            {
                out.push(sub);
                prev = sub;
            }
            _ => {
                out.push(c);
                prev = c;
            }
        }
    }
    out
}

/// A character that would run into an open atom before it.
fn binds(c: char) -> bool {
    c.is_alphanumeric()
        || is_script(c)
        || matches!(c, '(' | '[' | '|' | '√' | '∛' | '∜' | '∞' | '∂' | '∇')
}

/// `a` as one operand of `/` or `√`: in parentheses when it has more
/// than one symbol.
fn wrap(a: &str) -> String {
    let a = a.trim();
    if a.chars().count() <= 1
        || a.chars()
            .all(|c| c.is_alphanumeric() || is_combining(c) || is_script(c))
            && !a.contains(char::is_whitespace)
            && a.chars().filter(|c| c.is_alphabetic()).count() <= 1
    {
        a.to_string()
    } else {
        format!("({a})")
    }
}

fn is_combining(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{20d0}'..='\u{20ff}')
}

fn is_script(c: char) -> bool {
    to_sup(c) == Some(c) || to_sub(c) == Some(c) || "⁰¹²³⁴⁵⁶⁷⁸⁹₀₁₂₃₄₅₆₇₈₉".contains(c)
}

fn accent(x: &str, mark: char) -> String {
    let mut out = String::new();
    let mut chars = x.chars();
    if let Some(first) = chars.next() {
        out.push(first);
        out.push(mark);
    }
    out.extend(chars);
    out
}

/// `x` as a superscript (`up`) or subscript: Unicode script characters
/// when every character has one, else `^(x)` / `_(x)`.
fn script(x: &str, up: bool) -> String {
    let x = x.trim();
    let map = if up { to_sup } else { to_sub };
    // An argument with scripts of its own (`2^3`) keeps its nesting:
    // `x^(2³)`, never `x²³`.
    let nested = x.chars().any(|c| SCRIPT_CHARS.contains(c));
    if let Some(s) = (!nested)
        .then(|| x.chars().map(|c| map(plain(c))).collect::<Option<String>>())
        .flatten()
    {
        if !s.is_empty() {
            return s;
        }
    }
    if up && x == "∘" {
        return "°".into();
    }
    let mark = if up { '^' } else { '_' };
    if x.chars().count() <= 1 {
        format!("{mark}{x}")
    } else {
        format!("{mark}({x})")
    }
}

/// `x` in Unicode's superscript (`up`) or subscript characters, if it has
/// one for each of its own.
pub(crate) fn script_text(x: &str, up: bool) -> Option<String> {
    let map = if up { to_sup } else { to_sub };
    let mapped = |c: char| if c == ' ' { Some(c) } else { map(c) };
    x.chars().map(mapped).collect()
}

/// Every superscript and subscript character `to_sup`/`to_sub` produce.
const SCRIPT_CHARS: &str =
    "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ᵃᵇᶜᵈᵉᶠᵍʰⁱʲᵏˡᵐⁿᵒᵖʳˢᵗᵘᵛʷˣʸᶻᵀ₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎ₐₑₕᵢⱼₖₗₘₙₒₚᵣₛₜᵤᵥₓ";

fn to_sup(c: char) -> Option<char> {
    Some(match c {
        '0' => '⁰',
        '1' => '¹',
        '2' => '²',
        '3' => '³',
        '4' => '⁴',
        '5' => '⁵',
        '6' => '⁶',
        '7' => '⁷',
        '8' => '⁸',
        '9' => '⁹',
        '+' => '⁺',
        '−' | '-' => '⁻',
        '=' => '⁼',
        '(' => '⁽',
        ')' => '⁾',
        'a' => 'ᵃ',
        'b' => 'ᵇ',
        'c' => 'ᶜ',
        'd' => 'ᵈ',
        'e' => 'ᵉ',
        'f' => 'ᶠ',
        'g' => 'ᵍ',
        'h' => 'ʰ',
        'i' => 'ⁱ',
        'j' => 'ʲ',
        'k' => 'ᵏ',
        'l' => 'ˡ',
        'm' => 'ᵐ',
        'n' => 'ⁿ',
        'o' => 'ᵒ',
        'p' => 'ᵖ',
        'r' => 'ʳ',
        's' => 'ˢ',
        't' => 'ᵗ',
        'u' => 'ᵘ',
        'v' => 'ᵛ',
        'w' => 'ʷ',
        'x' => 'ˣ',
        'y' => 'ʸ',
        'z' => 'ᶻ',
        'T' => 'ᵀ',
        '′' => '′',
        '∗' => '*',
        ' ' => ' ',
        c @ ('⁰' | '¹' | '²' | '³' | '⁴' | '⁵' | '⁶' | '⁷' | '⁸' | '⁹') => c,
        _ => return None,
    })
}

fn to_sub(c: char) -> Option<char> {
    Some(match c {
        '0' => '₀',
        '1' => '₁',
        '2' => '₂',
        '3' => '₃',
        '4' => '₄',
        '5' => '₅',
        '6' => '₆',
        '7' => '₇',
        '8' => '₈',
        '9' => '₉',
        '+' => '₊',
        '−' | '-' => '₋',
        '=' => '₌',
        '(' => '₍',
        ')' => '₎',
        'a' => 'ₐ',
        'e' => 'ₑ',
        'h' => 'ₕ',
        'i' => 'ᵢ',
        'j' => 'ⱼ',
        'k' => 'ₖ',
        'l' => 'ₗ',
        'm' => 'ₘ',
        'n' => 'ₙ',
        'o' => 'ₒ',
        'p' => 'ₚ',
        'r' => 'ᵣ',
        's' => 'ₛ',
        't' => 'ₜ',
        'u' => 'ᵤ',
        'v' => 'ᵥ',
        'x' => 'ₓ',
        ' ' => ' ',
        c @ ('₀' | '₁' | '₂' | '₃' | '₄' | '₅' | '₆' | '₇' | '₈' | '₉') => c,
        _ => return None,
    })
}

/// A Latin letter or lowercase Greek letter in Unicode math italic.
pub(crate) fn italic(c: char) -> char {
    let shifted = |base: u32, from: char| char::from_u32(base + (c as u32 - from as u32));
    match c {
        'h' => Some('ℎ'),
        'a'..='z' => shifted(0x1D44E, 'a'),
        'A'..='Z' => shifted(0x1D434, 'A'),
        'α'..='ω' => shifted(0x1D6FC, 'α'),
        _ => None,
    }
    .unwrap_or(c)
}

/// The math italic letter of a lowercase Greek command (`alpha` → `𝛼`).
pub(crate) fn italic_greek(name: &str) -> Option<char> {
    let c = symbol(name)?.chars().next()?;
    matches!(c, 'α'..='ω').then(|| italic(c))
}

/// [`italic`] undone.
fn plain(c: char) -> char {
    let back = |from: u32, base: char| char::from_u32(base as u32 + (c as u32 - from));
    match c as u32 {
        0x210E => Some('h'),
        0x1D44E..=0x1D467 => back(0x1D44E, 'a'),
        0x1D434..=0x1D44D => back(0x1D434, 'A'),
        0x1D6FC..=0x1D714 => back(0x1D6FC, 'α'),
        _ => None,
    }
    .unwrap_or(c)
}

fn double_struck(c: char) -> char {
    let c = plain(c);
    match c {
        'C' => 'ℂ',
        'H' => 'ℍ',
        'N' => 'ℕ',
        'P' => 'ℙ',
        'Q' => 'ℚ',
        'R' => 'ℝ',
        'Z' => 'ℤ',
        'A'..='Z' => char::from_u32(0x1D538 + (c as u32 - 'A' as u32)).unwrap_or(c),
        '1' => '𝟙',
        c => c,
    }
}

fn script_letter(c: char) -> char {
    let c = plain(c);
    match c {
        'B' => 'ℬ',
        'E' => 'ℰ',
        'F' => 'ℱ',
        'H' => 'ℋ',
        'I' => 'ℐ',
        'L' => 'ℒ',
        'M' => 'ℳ',
        'R' => 'ℛ',
        'A'..='Z' => char::from_u32(0x1D49C + (c as u32 - 'A' as u32)).unwrap_or(c),
        c => c,
    }
}

fn is_function(name: &str) -> bool {
    matches!(
        name,
        "sin"
            | "cos"
            | "tan"
            | "cot"
            | "sec"
            | "csc"
            | "arcsin"
            | "arccos"
            | "arctan"
            | "sinh"
            | "cosh"
            | "tanh"
            | "log"
            | "ln"
            | "lg"
            | "exp"
            | "lim"
            | "liminf"
            | "limsup"
            | "max"
            | "min"
            | "sup"
            | "inf"
            | "det"
            | "dim"
            | "ker"
            | "deg"
            | "gcd"
            | "arg"
            | "Pr"
            | "hom"
    )
}

fn symbol(name: &str) -> Option<&'static str> {
    Some(match name {
        // Greek.
        "alpha" => "α",
        "beta" => "β",
        "gamma" => "γ",
        "delta" => "δ",
        "epsilon" => "ϵ",
        "varepsilon" => "ε",
        "zeta" => "ζ",
        "eta" => "η",
        "theta" => "θ",
        "vartheta" => "ϑ",
        "iota" => "ι",
        "kappa" => "κ",
        "lambda" => "λ",
        "mu" => "μ",
        "nu" => "ν",
        "xi" => "ξ",
        "omicron" => "ο",
        "pi" => "π",
        "varpi" => "ϖ",
        "rho" => "ρ",
        "varrho" => "ϱ",
        "sigma" => "σ",
        "varsigma" => "ς",
        "tau" => "τ",
        "upsilon" => "υ",
        "phi" => "ϕ",
        "varphi" => "φ",
        "chi" => "χ",
        "psi" => "ψ",
        "omega" => "ω",
        "Gamma" => "Γ",
        "Delta" => "Δ",
        "Theta" => "Θ",
        "Lambda" => "Λ",
        "Xi" => "Ξ",
        "Pi" => "Π",
        "Sigma" => "Σ",
        "Upsilon" => "Υ",
        "Phi" => "Φ",
        "Psi" => "Ψ",
        "Omega" => "Ω",
        // Big operators.
        "sum" => "∑",
        "prod" => "∏",
        "coprod" => "∐",
        "int" => "∫",
        "iint" => "∬",
        "iiint" => "∭",
        "oint" => "∮",
        "bigcup" => "⋃",
        "bigcap" => "⋂",
        "bigoplus" => "⨁",
        "bigotimes" => "⨂",
        // Relations.
        "le" | "leq" => "≤",
        "ge" | "geq" => "≥",
        "ne" | "neq" => "≠",
        "approx" => "≈",
        "equiv" => "≡",
        "sim" => "∼",
        "simeq" => "≃",
        "cong" => "≅",
        "propto" => "∝",
        "ll" => "≪",
        "gg" => "≫",
        "prec" => "≺",
        "succ" => "≻",
        "preceq" => "⪯",
        "succeq" => "⪰",
        "in" => "∈",
        "notin" => "∉",
        "ni" => "∋",
        "subset" => "⊂",
        "supset" => "⊃",
        "subseteq" => "⊆",
        "supseteq" => "⊇",
        "subsetneq" => "⊊",
        "mid" => "∣",
        "nmid" => "∤",
        "parallel" => "∥",
        "perp" => "⊥",
        "models" => "⊨",
        "vdash" => "⊢",
        "coloneqq" => "≔",
        "doteq" => "≐",
        // Binary operators.
        "pm" => "±",
        "mp" => "∓",
        "times" => "×",
        "div" => "÷",
        "cdot" => "·",
        "ast" => "∗",
        "star" => "⋆",
        "circ" => "∘",
        "bullet" => "∙",
        "oplus" => "⊕",
        "ominus" => "⊖",
        "otimes" => "⊗",
        "odot" => "⊙",
        "cup" => "∪",
        "cap" => "∩",
        "setminus" => "∖",
        "wedge" | "land" => "∧",
        "vee" | "lor" => "∨",
        "neg" | "lnot" => "¬",
        // Arrows.
        "to" | "rightarrow" => "→",
        "leftarrow" | "gets" => "←",
        "leftrightarrow" => "↔",
        "Rightarrow" | "implies" => "⇒",
        "Leftarrow" => "⇐",
        "Leftrightarrow" | "iff" => "⇔",
        "mapsto" => "↦",
        "longrightarrow" => "⟶",
        "longleftarrow" => "⟵",
        "Longrightarrow" => "⟹",
        "uparrow" => "↑",
        "downarrow" => "↓",
        "hookrightarrow" => "↪",
        // Misc.
        "infty" => "∞",
        "partial" => "∂",
        "nabla" => "∇",
        "forall" => "∀",
        "exists" => "∃",
        "nexists" => "∄",
        "emptyset" | "varnothing" => "∅",
        "angle" => "∠",
        "triangle" => "△",
        "hbar" => "ℏ",
        "ell" => "ℓ",
        "Re" => "ℜ",
        "Im" => "ℑ",
        "aleph" => "ℵ",
        "prime" => "′",
        "dagger" => "†",
        "deg" => "°",
        "ldots" | "dots" | "dotsc" | "dotsb" => "…",
        "cdots" => "⋯",
        "vdots" => "⋮",
        "ddots" => "⋱",
        "therefore" => "∴",
        "because" => "∵",
        "top" => "⊤",
        "bot" => "⊥",
        // Delimiters.
        "langle" => "⟨",
        "rangle" => "⟩",
        "lceil" => "⌈",
        "rceil" => "⌉",
        "lfloor" => "⌊",
        "rfloor" => "⌋",
        "lvert" | "rvert" | "vert" => "|",
        "lVert" | "rVert" | "Vert" => "‖",
        "lbrace" => "{",
        "rbrace" => "}",
        "backslash" => "\\",
        // The rest of the AMS symbols.
        "allowbreak" | "nobreak" => "",
        "nobreakspace" | "space" => " ",
        "And" => "&",
        "lparen" => "(",
        "rparen" => ")",
        "ldotp" => ".",
        "colon" => ":",
        "lt" => "<",
        "gt" => ">",
        "lbrack" => "[",
        "rbrack" => "]",
        "mathsterling" | "pounds" => "£",
        "yen" => "¥",
        "S" => "§",
        "circledR" => "®",
        "degree" => "°",
        "P" => "¶",
        "AA" => "Å",
        "aa" => "å",
        "eth" => "ð",
        "digamma" => "ϝ",
        "varkappa" => "ϰ",
        "lq" => "‘",
        "rq" => "’",
        "dag" => "†",
        "ddag" | "ddagger" => "‡",
        "dotso" | "mathellipsis" => "…",
        "backprime" => "‵",
        "C" => "ℂ",
        "hslash" => "ℏ",
        "N" => "ℕ",
        "wp" => "℘",
        "Q" => "ℚ",
        "R" => "ℝ",
        "Z" => "ℤ",
        "mho" => "℧",
        "Finv" => "Ⅎ",
        "beth" => "ℶ",
        "gimel" => "ℷ",
        "daleth" => "ℸ",
        "Game" => "⅁",
        "updownarrow" => "↕",
        "nwarrow" => "↖",
        "nearrow" => "↗",
        "searrow" => "↘",
        "swarrow" => "↙",
        "nleftarrow" => "↚",
        "nrightarrow" => "↛",
        "twoheadleftarrow" => "↞",
        "twoheadrightarrow" => "↠",
        "leftarrowtail" => "↢",
        "rightarrowtail" => "↣",
        "hookleftarrow" => "↩",
        "looparrowleft" => "↫",
        "looparrowright" => "↬",
        "leftrightsquigarrow" => "↭",
        "nleftrightarrow" => "↮",
        "Lsh" => "↰",
        "Rsh" => "↱",
        "curvearrowleft" => "↶",
        "curvearrowright" => "↷",
        "circlearrowleft" => "↺",
        "circlearrowright" => "↻",
        "leftharpoonup" => "↼",
        "leftharpoondown" => "↽",
        "restriction" | "upharpoonright" => "↾",
        "upharpoonleft" => "↿",
        "rightharpoonup" => "⇀",
        "rightharpoondown" => "⇁",
        "downharpoonright" => "⇂",
        "downharpoonleft" => "⇃",
        "rightleftarrows" => "⇄",
        "leftrightarrows" => "⇆",
        "leftleftarrows" => "⇇",
        "upuparrows" => "⇈",
        "rightrightarrows" => "⇉",
        "downdownarrows" => "⇊",
        "leftrightharpoons" => "⇋",
        "rightleftharpoons" => "⇌",
        "nLeftarrow" => "⇍",
        "nLeftrightarrow" => "⇎",
        "nRightarrow" => "⇏",
        "impliedby" => "⇐",
        "Uparrow" => "⇑",
        "Downarrow" => "⇓",
        "Updownarrow" => "⇕",
        "Lleftarrow" => "⇚",
        "Rrightarrow" => "⇛",
        "leadsto" | "rightsquigarrow" => "⇝",
        "dashleftarrow" => "⇠",
        "dashrightarrow" => "⇢",
        "complement" => "∁",
        "owns" => "∋",
        "backepsilon" => "∍",
        "dotplus" => "∔",
        "smallsetminus" => "∖",
        "surd" => "√",
        "varpropto" => "∝",
        "measuredangle" => "∡",
        "sphericalangle" => "∢",
        "shortmid" => "∣",
        "nshortmid" => "∤",
        "shortparallel" => "∥",
        "nparallel" | "nshortparallel" => "∦",
        "intop" | "smallint" => "∫",
        "oiint" => "∯",
        "oiiint" => "∰",
        "thicksim" => "∼",
        "backsim" => "∽",
        "wr" => "≀",
        "nsim" => "≁",
        "eqsim" => "≂",
        "ncong" => "≆",
        "thickapprox" => "≈",
        "approxeq" => "≊",
        "asymp" => "≍",
        "Bumpeq" => "≎",
        "bumpeq" => "≏",
        "Doteq" | "doteqdot" => "≑",
        "fallingdotseq" => "≒",
        "risingdotseq" => "≓",
        "eqqcolon" => "≕",
        "eqcirc" => "≖",
        "circeq" => "≗",
        "triangleq" => "≜",
        "leqq" => "≦",
        "geqq" => "≧",
        "lneqq" | "lvertneqq" => "≨",
        "gneqq" | "gvertneqq" => "≩",
        "between" => "≬",
        "nless" => "≮",
        "ngtr" => "≯",
        "nleq" | "nleqq" | "nleqslant" => "≰",
        "ngeq" | "ngeqslant" => "≱",
        "lesssim" => "≲",
        "gtrsim" => "≳",
        "lessgtr" => "≶",
        "gtrless" => "≷",
        "preccurlyeq" => "≼",
        "succcurlyeq" => "≽",
        "precsim" => "≾",
        "succsim" => "≿",
        "nprec" => "⊀",
        "nsucc" => "⊁",
        "nsubseteq" | "nsubseteqq" => "⊈",
        "nsupseteq" | "nsupseteqq" => "⊉",
        "varsubsetneq" => "⊊",
        "supsetneq" | "varsupsetneq" => "⊋",
        "uplus" => "⊎",
        "sqsubset" => "⊏",
        "sqsupset" => "⊐",
        "sqsubseteq" => "⊑",
        "sqsupseteq" => "⊒",
        "sqcap" => "⊓",
        "sqcup" => "⊔",
        "oslash" => "⊘",
        "circledcirc" => "⊚",
        "circledast" => "⊛",
        "circleddash" => "⊝",
        "boxplus" => "⊞",
        "boxminus" => "⊟",
        "boxtimes" => "⊠",
        "boxdot" => "⊡",
        "dashv" => "⊣",
        "vDash" => "⊨",
        "Vdash" => "⊩",
        "Vvdash" => "⊪",
        "nvdash" => "⊬",
        "nvDash" => "⊭",
        "nVdash" => "⊮",
        "nVDash" => "⊯",
        "lhd" | "vartriangleleft" => "⊲",
        "rhd" | "vartriangleright" => "⊳",
        "trianglelefteq" | "unlhd" => "⊴",
        "trianglerighteq" | "unrhd" => "⊵",
        "origof" => "⊶",
        "imageof" => "⊷",
        "multimap" => "⊸",
        "intercal" => "⊺",
        "veebar" => "⊻",
        "barwedge" => "⊼",
        "bigwedge" => "⋀",
        "bigvee" => "⋁",
        "diamond" => "⋄",
        "cdotp" | "centerdot" => "⋅",
        "divideontimes" => "⋇",
        "Join" | "bowtie" => "⋈",
        "ltimes" => "⋉",
        "rtimes" => "⋊",
        "leftthreetimes" => "⋋",
        "rightthreetimes" => "⋌",
        "backsimeq" => "⋍",
        "curlyvee" => "⋎",
        "curlywedge" => "⋏",
        "Subset" => "⋐",
        "Supset" => "⋑",
        "Cap" | "doublecap" => "⋒",
        "Cup" | "doublecup" => "⋓",
        "pitchfork" => "⋔",
        "lessdot" => "⋖",
        "gtrdot" => "⋗",
        "lll" | "llless" => "⋘",
        "ggg" | "gggtr" => "⋙",
        "lesseqgtr" => "⋚",
        "gtreqless" => "⋛",
        "curlyeqprec" => "⋞",
        "curlyeqsucc" => "⋟",
        "npreceq" => "⋠",
        "nsucceq" => "⋡",
        "lnsim" => "⋦",
        "gnsim" => "⋧",
        "precnsim" => "⋨",
        "succnsim" => "⋩",
        "ntriangleleft" => "⋪",
        "ntriangleright" => "⋫",
        "ntrianglelefteq" => "⋬",
        "ntrianglerighteq" => "⋭",
        "varvdots" => "⋮",
        "dotsi" | "dotsm" => "⋯",
        "iddots" => "⋰",
        "frown" | "smallfrown" => "⌢",
        "smallsmile" | "smile" => "⌣",
        "lmoustache" => "⎰",
        "rmoustache" => "⎱",
        "circledS" => "Ⓢ",
        "diagup" => "╱",
        "diagdown" => "╲",
        "blacksquare" => "■",
        "Box" | "square" => "□",
        "blacktriangle" => "▲",
        "bigtriangleup" | "vartriangle" => "△",
        "blacktriangleright" => "▶",
        "triangleright" => "▹",
        "blacktriangledown" => "▼",
        "bigtriangledown" | "triangledown" => "▽",
        "blacktriangleleft" => "◀",
        "triangleleft" => "◃",
        "Diamond" | "lozenge" => "◊",
        "bigcirc" => "◯",
        "bigstar" => "★",
        "spadesuit" => "♠",
        "heartsuit" => "♡",
        "diamondsuit" => "♢",
        "clubsuit" => "♣",
        "flat" => "♭",
        "natural" => "♮",
        "sharp" => "♯",
        "checkmark" => "✓",
        "maltese" => "✠",
        "llbracket" => "⟦",
        "rrbracket" => "⟧",
        "lgroup" => "⟮",
        "rgroup" => "⟯",
        "longleftrightarrow" => "⟷",
        "Longleftarrow" => "⟸",
        "Longleftrightarrow" => "⟺",
        "longmapsto" => "⟼",
        "blacklozenge" => "⧫",
        "bigodot" => "⨀",
        "biguplus" => "⨄",
        "bigsqcup" => "⨆",
        "amalg" => "⨿",
        "doublebarwedge" => "⩞",
        "Coloneqq" => "⩴",
        "leqslant" => "⩽",
        "geqslant" => "⩾",
        "lessapprox" => "⪅",
        "gtrapprox" => "⪆",
        "lneq" => "⪇",
        "gneq" => "⪈",
        "lnapprox" => "⪉",
        "gnapprox" => "⪊",
        "lesseqqgtr" => "⪋",
        "gtreqqless" => "⪌",
        "eqslantless" => "⪕",
        "eqslantgtr" => "⪖",
        "precneqq" => "⪵",
        "succneqq" => "⪶",
        "precapprox" => "⪷",
        "succapprox" => "⪸",
        "precnapprox" => "⪹",
        "succnapprox" => "⪺",
        "subseteqq" => "⫅",
        "supseteqq" => "⫆",
        "subsetneqq" => "⫋",
        "supsetneqq" => "⫌",
        _ => return None,
    })
}

/// Spaces around relations and arrows, none doubled or at the ends.
fn tidy(s: &str) -> String {
    const SPACED: &str = "=≤≥≠≈≡∼≃≅∝≪≫∈∉⊂⊃⊆⊇→←↔⇒⇐⇔↦⟶⟹<>±×÷";
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        if SPACED.contains(c) {
            // A leading `−`/`±` stays tight (`−x`, `±1`).
            if !out.trim_end().is_empty() {
                if !out.ends_with(' ') {
                    out.push(' ');
                }
                out.push(c);
                out.push(' ');
            } else {
                out.push(c);
            }
            continue;
        }
        if c == ' ' && (out.ends_with([' ', '(', '[', '{', '⟨']) || out.is_empty()) {
            continue;
        }
        if matches!(c, ')' | ']' | '}' | '⟩' | ',') && out.ends_with(' ') {
            out.pop();
        }
        out.push(c);
    }
    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::to_unicode as u;

    #[test]
    fn environments_read_on_one_line() {
        assert_eq!(
            u(r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}"),
            "(a b; c d)"
        );
        assert_eq!(
            u(r"\begin{aligned} a &= b \\ c &= d \end{aligned}"),
            "a = b; c = d"
        );
        assert_eq!(
            u(r"\begin{cases} x & x > 0 \\ 0 & \text{else} \end{cases}"),
            "{x x > 0; 0 else"
        );
        assert_eq!(
            u(r"\begin{array}{c|c} 1 & 2 \end{array}"),
            "1 2",
            "the column letters are not content"
        );
    }

    #[test]
    fn more_commands_read_as_their_symbols() {
        assert_eq!(u(r"a \not= b"), "a ≠ b");
        assert_eq!(u(r"\ce{H2O}"), "H₂O");
        assert_eq!(u(r"90^\circ"), "90°");
        assert_eq!(u(r"\mathbbm{1}"), "𝟙");
        assert_eq!(u(r"\norm{x}"), "‖x‖");
        assert_eq!(u(r"a \xrightarrow{} b"), "a → b");
    }

    #[test]
    fn common_inline_math_reads_naturally() {
        assert_eq!(u("x^2"), "x²");
        assert_eq!(u("a_i"), "aᵢ");
        assert_eq!(u("x_{n+1}"), "xₙ₊₁");
        assert_eq!(u(r"\alpha + \beta"), "α + β");
        assert_eq!(u(r"a \le b"), "a ≤ b");
        assert_eq!(u(r"\frac{1}{2}"), "1/2");
        assert_eq!(u(r"\frac{a+b}{c}"), "(a+b)/c");
        assert_eq!(u(r"\sqrt{x}"), "√x");
        assert_eq!(u(r"\sqrt{x+1}"), "√(x+1)");
        assert_eq!(u(r"\sqrt[3]{x}"), "∛x");
        assert_eq!(u(r"x \in \mathbb{R}"), "x ∈ ℝ");
        assert_eq!(u(r"\sum_{i=1}^{n} i"), "∑ᵢ₌₁ⁿ i");
        assert_eq!(u(r"E = mc^2"), "E = mc²");
        assert_eq!(u(r"\sin x"), "sin x");
        assert_eq!(u(r"f(x) \to \infty"), "f(x) → ∞");
        assert_eq!(u(r"\hat{x}"), "x\u{302}");
        assert_eq!(u(r"-1"), "−1");
        // A script on a compound base keeps its reach.
        assert_eq!(u(r"\frac{2}{3}^2"), "(2/3)²");
        assert_eq!(u(r"\sqrt{x}^2"), "(√x)²");
        // A fraction or root keeps its edge before the next factor.
        assert_eq!(u(r"\frac{1}{2}3"), "(1/2)3");
        assert_eq!(u(r"\sqrt{1}2"), "(√1)2");
        assert_eq!(u(r"\frac{1}{2} x"), "(1/2)x");
        assert_eq!(u(r"\frac12\frac34"), "(1/2)3/4");
        assert_eq!(u(r"\frac{1}{2} + x"), "1/2 + x");
        assert_eq!(u(r"\sqrt{2}/2"), "√2/2");
        assert_eq!(u(r"{a+b}^2"), "(a+b)²");
        assert_eq!(u(r"{x}^2"), "x²");
        assert_eq!(u(r"x^{2^3}"), "x^(2³)");
    }

    #[test]
    fn what_has_no_unicode_form_stays_readable() {
        assert_eq!(u("x^{q}"), "x^q");
        assert_eq!(u("e^{i\\pi}"), "e^(iπ)");
        assert_eq!(u(r"\text{if } x"), "if x");
        assert_eq!(u(r"\unknowncmd"), "unknowncmd");
        assert_eq!(u(r"\left( x \right)"), "(x)");
        assert_eq!(u(""), "");
        // Unbalanced input does not panic.
        assert_eq!(u(r"\frac{1"), "1/");
        assert_eq!(u("x^"), "x^");
    }

    #[test]
    fn math_text_sets_variables_in_italic_and_the_rest_upright() {
        let m = super::to_math_text;
        assert_eq!(m(r"E=mc^2"), "𝐸 = 𝑚𝑐²");
        assert_eq!(m(r"\alpha_i^2 \le \frac{1}{n}"), "𝛼ᵢ² ≤ 1/𝑛");
        assert_eq!(m(r"\sin\theta + h"), "sin 𝜃 + ℎ");
        assert_eq!(m(r"\mathrm{d}x"), "d𝑥");
        assert_eq!(m(r"\mathbb{R}^n"), "ℝⁿ");
        assert_eq!(m(r"\text{if } x"), "if 𝑥");
        assert_eq!(m(r"\Delta t"), "Δ 𝑡");
        // The plain reading is unchanged, for search and copying.
        assert_eq!(u(r"\sin\theta + h"), "sin θ + h");
    }

    #[test]
    fn a_function_name_keeps_its_scripts_close() {
        assert_eq!(u(r"\log_2 x"), "log₂ x");
        assert_eq!(u(r"\sin^2 x"), "sin² x");
    }

    #[test]
    fn deep_nesting_does_not_overflow_the_stack() {
        let n = 100_000;
        let braces = format!("{}x{}", "{".repeat(n), "}".repeat(n));
        assert!(!u(&braces).is_empty());
        let fracs = r"\frac".repeat(n);
        let _ = u(&fracs);
        let roots = r"\sqrt[".repeat(n);
        let _ = u(&roots);
    }
}
