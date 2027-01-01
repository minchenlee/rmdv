//! Fonts bundled into the binary, registered with Iced at startup.
//!
//! cosmic-text only accepts a face whose weight equals the requested weight
//! (monospace faces excepted), and fontdb reads a variable font as a single
//! face at its default weight. So `Inter-Variable.ttf` serves weight 400 only;
//! the static instances below (cut from it at wght 500/600/700, subset to
//! Latin, Greek, Cyrillic, punctuation, arrows and math) serve the others.
//! Without them a bold or medium "Inter" run falls through to JetBrains Mono.
//! Inter is licensed under the SIL OFL 1.1; see `assets/fonts/Inter-OFL.txt`.
//!
//! `NotoSansTC-{Regular,Bold}.ttf` carry CJK text (Traditional forms), since
//! the macOS system fallback resolves to Arial Unicode MS. They are static
//! 400/700 instances of Noto Sans TC (SIL OFL 1.1, see
//! `assets/fonts/NotoSansTC-OFL.txt`) subset to Big5 common hanzi, GB2312
//! level-1 hanzi, CJK and fullwidth punctuation, kana and bopomofo, and 60
//! more hanzi that are common in Traditional Chinese web text but not among
//! Big5's common ones (`EXTRA_TC` in the tests: 饋, 裏, 啲 …). Rarer characters
//! still fall back to the system.
//!
//! Noto Sans TC lacks many common Simplified hanzi (阶, 计, 时, 这 …): 3078 of
//! the 6763 GB2312 hanzi are not in the bundled TC subset (964 of them in
//! level 1). Without a bundled face cosmic-text sends them to the system
//! fallback (Arial Unicode MS on macOS, which has no bold), so a bold
//! Simplified heading mixes weights and baselines. `NotoSansSC-{Regular,Bold}.otf`
//! are static Noto Sans SC 400/700 (SIL OFL 1.1, see
//! `assets/fonts/NotoSansSC-OFL.txt`) with the same vertical metrics as the TC
//! face, subset by `scripts/build-sc-fonts.py` to those 3078 hanzi, the 1683
//! GB2312 hanzi that the TC face has in another shape (芯, 片, 骨 …), and the
//! stops that Simplified Chinese sets in the corner, not the middle.
//! [`cjk_segments`] picks the face: with Traditional shapes a character is
//! set in [`CJK_SC_FAMILY`] only when the TC face lacks it; with Simplified
//! shapes ([`HanziShapes`]), whenever the SC face has it.
//!
//! `RmdvCJKPunct-{Regular,Bold}.ttf` hold only the fullwidth brackets and
//! stops, at their own code points, with the half-width shapes of the
//! font's `halt` feature. They are a derived subset (family renamed, since
//! the Noto Sans TC copyright names the Reserved Font Name 'Source'); text
//! that [`squeeze_segments`] marks as narrow is set in this family, so the
//! text itself never changes. cosmic-text shapes every punctuation mark as
//! its own word, so OpenType pair kerning cannot do this.
//! `RmdvCJKPunctSC-{Regular,Bold}.ttf` are the same with Simplified stops.

use iced::advanced::graphics::text::cosmic_text::{
    fontdb,
    skrifa::{raw::TableProvider, FontRef, MetadataProvider},
};

const TC_REGULAR: &[u8] = include_bytes!("assets/fonts/NotoSansTC-Regular.ttf");
const SC_REGULAR: &[u8] = include_bytes!("assets/fonts/NotoSansSC-Regular.otf");
const UI_REGULAR: &[u8] = include_bytes!("assets/fonts/Inter-Variable.ttf");
const MONO_REGULAR: &[u8] = include_bytes!("assets/fonts/JetBrainsMono-Regular.otf");
/// The regular faces, for drawings that rmdv rasterizes itself. The system's
/// fonts may hold none that a drawing asks for, nor any with hanzi.
pub const DRAWING: [&[u8]; 4] = [TC_REGULAR, SC_REGULAR, UI_REGULAR, MONO_REGULAR];

pub const BUNDLED: [&[u8]; 15] = [
    UI_REGULAR,
    include_bytes!("assets/fonts/Inter-Medium.ttf"),
    include_bytes!("assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("assets/fonts/Inter-Bold.ttf"),
    MONO_REGULAR,
    include_bytes!("assets/fonts/lucide.ttf"),
    TC_REGULAR,
    include_bytes!("assets/fonts/NotoSansTC-Bold.ttf"),
    SC_REGULAR,
    include_bytes!("assets/fonts/NotoSansSC-Bold.otf"),
    include_bytes!("assets/fonts/RmdvCJKPunct-Regular.ttf"),
    include_bytes!("assets/fonts/RmdvCJKPunct-Bold.ttf"),
    include_bytes!("assets/fonts/RmdvCJKPunctSC-Regular.ttf"),
    include_bytes!("assets/fonts/RmdvCJKPunctSC-Bold.ttf"),
    // Inline math (`$…$`) is set in it: real math italic, upright digits
    // and operators that match display math, which iced_math draws in it.
    include_bytes!("assets/fonts/LatinModernMath.otf"),
];

/// Which shapes hanzi take that Simplified and Traditional Chinese share but
/// draw differently (Settings → Chinese characters).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HanziShapes {
    /// As the system's preferred languages ask.
    #[default]
    Auto,
    Simplified,
    Traditional,
}

impl HanziShapes {
    pub const ALL: [HanziShapes; 3] = [
        HanziShapes::Auto,
        HanziShapes::Simplified,
        HanziShapes::Traditional,
    ];

    pub fn label(self) -> &'static str {
        match self {
            HanziShapes::Auto => "Auto",
            HanziShapes::Simplified => "Simplified",
            HanziShapes::Traditional => "Traditional",
        }
    }

    /// The next choice in the direction of `dir`, without wrapping.
    pub fn step(self, dir: i32) -> HanziShapes {
        let i = Self::ALL.iter().position(|s| *s == self).unwrap_or(0) as i32;
        Self::ALL[(i + dir.signum()).clamp(0, 2) as usize]
    }

    fn simplified(self) -> bool {
        match self {
            HanziShapes::Auto => {
                static SYSTEM: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                *SYSTEM.get_or_init(|| prefers_simplified(sys_locale::get_locales()))
            }
            HanziShapes::Simplified => true,
            HanziShapes::Traditional => false,
        }
    }
}

/// Whether the first Chinese language in `locales`, the system's languages in
/// order of preference, is written in Simplified characters. False without
/// one.
fn prefers_simplified(locales: impl Iterator<Item = String>) -> bool {
    for locale in locales {
        let locale = locale.to_ascii_lowercase();
        let mut parts = locale.split(['-', '_', '.', '@']);
        if parts.next() != Some("zh") {
            continue;
        }
        let parts: Vec<&str> = parts.collect();
        // The script wins over the region: zh-Hans-TW, zh-Hant-CN.
        if parts.contains(&"hans") {
            return true;
        }
        return !["hant", "tw", "hk", "mo"].iter().any(|p| parts.contains(p));
    }
    false
}

#[cfg(not(test))]
static SIMPLIFIED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
// Tests run side by side, each on its own thread.
#[cfg(test)]
thread_local! {
    static SIMPLIFIED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Sets the shapes that text laid out from now on takes.
pub fn set_hanzi_shapes(shapes: HanziShapes) {
    let on = shapes.simplified();
    #[cfg(not(test))]
    SIMPLIFIED.store(on, std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    SIMPLIFIED.with(|s| s.set(on));
    faces_changed();
}

#[cfg(not(test))]
static FACES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
#[cfg(test)]
thread_local! {
    static FACES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Goes up when the faces of documents change, so that text laid out before
/// is known to be old.
pub fn faces_version() -> u32 {
    #[cfg(not(test))]
    return FACES.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    return FACES.with(std::cell::Cell::get);
}

fn faces_changed() {
    #[cfg(not(test))]
    FACES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    FACES.with(|f| f.set(f.get() + 1));
}

/// Whether hanzi take their Simplified shapes now.
pub fn simplified_shapes() -> bool {
    #[cfg(not(test))]
    return SIMPLIFIED.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    return SIMPLIFIED.with(std::cell::Cell::get);
}

/// Adds the bundled faces to the app's fonts. The first use of the font
/// system scans the system's fonts too, a good part of a cold start, so
/// `main` calls this on a thread of its own before it does anything else. A
/// second call returns once the first is done: call it before any text is
/// laid out.
pub fn load() {
    static LOADED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    LOADED.get_or_init(|| {
        use iced::advanced::graphics::text::{cosmic_text::fontdb::Source, font_system};
        let mut fonts = font_system().write().unwrap_or_else(|e| e.into_inner());
        let db = fonts.raw().db_mut();
        for face in BUNDLED {
            // Not `iced::Settings::fonts`: iced copies those to the heap.
            db.load_font_source(Source::Binary(std::sync::Arc::new(face)));
        }
    });
}

/// Forgets text shaped so far. Call it after adding fonts: a run shaped
/// before could keep a fallback glyph.
pub fn forget_shaped_runs() {
    use iced::advanced::graphics::text;
    if let Ok(mut fonts) = text::font_system().write() {
        fonts.raw().shape_run_cache = text::cosmic_text::ShapeRunCache::default();
    }
}

/// Drops shaped runs that nothing asked for since the call before last, so
/// the cache holds what was read lately, not every document of the session.
pub fn trim_shaped_runs() {
    if let Ok(mut fonts) = iced::advanced::graphics::text::font_system().write() {
        fonts.raw().shape_run_cache.trim(2);
    }
}

/// The family inline math is set in.
pub const MATH_FAMILY: &str = iced_selection::selection::MATH_FAMILY;

/// The family the interface and documents are set in.
pub const UI_FAMILY: &str = "Inter";

/// The face code is set in, everywhere: the bundled JetBrains Mono. The
/// generic monospace family differs on every system (Menlo, DejaVu, Courier).
pub const MONO: iced::Font = iced::Font::with_name(MONO_FAMILY);
pub const MONO_FAMILY: &str = "JetBrains Mono";

/// Brackets and stops that the half-width face covers: opening brackets
/// first (the first `OPENING` characters), then closing brackets and stops.
const SQUEEZABLE: &str = "「『（【〔〈《［｛」』）】〕〉》］｝，。、．";
const OPENING: usize = 9;

fn is_squeezable(c: char) -> bool {
    SQUEEZABLE.contains(c)
}

fn is_opening(c: char) -> bool {
    SQUEEZABLE.chars().take(OPENING).any(|o| o == c)
}

/// Split `text` into consecutive segments, each flagged "narrow" or not
/// (CSS `text-spacing-trim: normal`). A closing bracket or stop followed by
/// another bracket or stop, and an opening bracket followed by an opening
/// bracket, are narrow: the caller sets them in [`PUNCT_FAMILY`]. The
/// segments always concatenate to `text`.
pub fn squeeze_segments(text: &str) -> Vec<(&str, bool)> {
    let mut out: Vec<(&str, bool)> = Vec::new();
    let mut chars = text.char_indices().peekable();
    let mut start = 0usize;
    let mut current: Option<bool> = None;
    while let Some((i, c)) = chars.next() {
        let narrow = match chars.peek() {
            Some(&(_, n)) if is_squeezable(n) && is_squeezable(c) => {
                !is_opening(c) || is_opening(n)
            }
            _ => false,
        };
        match current {
            Some(flag) if flag != narrow => {
                out.push((&text[start..i], flag));
                start = i;
                current = Some(narrow);
            }
            None => current = Some(narrow),
            _ => {}
        }
    }
    if let Some(flag) = current {
        out.push((&text[start..], flag));
    }
    out
}

/// Family name of the bundled CJK face (Noto Sans TC, Traditional forms).
pub const CJK_FAMILY: &str = "Noto Sans TC";

/// Family name of the half-width punctuation face (same code points).
pub const PUNCT_FAMILY: &str = "rmdv CJK Punct";

/// Family name of [`PUNCT_FAMILY`] with the stops of Simplified Chinese.
pub const PUNCT_SC_FAMILY: &str = "rmdv CJK Punct SC";

/// Family name of the bundled Simplified face (Noto Sans SC). It holds the
/// GB2312 hanzi that the [`CJK_FAMILY`] face lacks or draws differently.
pub const CJK_SC_FAMILY: &str = "Noto Sans SC";

/// The bundled face a CJK segment is set in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CjkFace {
    /// [`CJK_FAMILY`]: Noto Sans TC, the default CJK face.
    Tc,
    /// [`CJK_SC_FAMILY`]: Simplified hanzi.
    Sc,
    /// [`PUNCT_FAMILY`]: squeezed (half-width) brackets and stops.
    Punct,
    /// [`PUNCT_SC_FAMILY`]: the same beside Simplified shapes.
    PunctSc,
    /// The font picked in Settings → Chinese font, at the weight it has.
    Picked(&'static str, u16),
}

impl CjkFace {
    pub fn family(self) -> &'static str {
        match self {
            CjkFace::Tc => CJK_FAMILY,
            CjkFace::Sc => CJK_SC_FAMILY,
            CjkFace::Punct => PUNCT_FAMILY,
            CjkFace::PunctSc => PUNCT_SC_FAMILY,
            CjkFace::Picked(family, _) => family,
        }
    }

    /// The weight to ask for: the bundled faces have regular and bold.
    pub fn weight(self, bold: bool) -> u16 {
        match self {
            CjkFace::Picked(_, weight) => weight,
            _ if bold => BOLD,
            _ => REGULAR,
        }
    }

    /// The Iced font of this face.
    pub fn font(self, bold: bool) -> iced::Font {
        font(self.family(), self.weight(bold))
    }
}

/// Sorted code points that `font` maps to a glyph (its cmap).
fn codepoints(font: &[u8]) -> Vec<u32> {
    FontRef::new(font)
        .map(|f| codepoints_of(&f))
        .unwrap_or_default()
}

fn codepoints_of(font: &FontRef<'_>) -> Vec<u32> {
    let mut out: Vec<u32> = font.charmap().mappings().map(|(c, _)| c).collect();
    out.sort_unstable();
    out
}

/// True when `c` is set in the bundled Simplified face: with Simplified
/// shapes, each character that face has; otherwise only those the TC face
/// lacks. The cmaps are read once, on first use.
fn in_sc_face(c: char, simplified: bool) -> bool {
    static SC: std::sync::OnceLock<[Vec<u32>; 2]> = std::sync::OnceLock::new();
    let [all, only] = SC.get_or_init(|| {
        let (all, tc) = (codepoints(SC_REGULAR), codepoints(TC_REGULAR));
        let only = all.iter().copied();
        let only = only.filter(|c| tc.binary_search(c).is_err()).collect();
        [all, only]
    });
    let held = if simplified { all } else { only };
    held.binary_search(&(c as u32)).is_ok()
}

/// Split `text` into consecutive segments: `true` for characters that the
/// Simplified face sets ([`in_sc_face`]). The segments always
/// concatenate to `text`.
pub fn sc_segments(text: &str) -> Vec<(&str, bool)> {
    let simplified = simplified_shapes();
    let mut out: Vec<(&str, bool)> = Vec::new();
    let mut start = 0usize;
    let mut current: Option<bool> = None;
    for (i, c) in text.char_indices() {
        let sc = in_sc_face(c, simplified);
        match current {
            Some(flag) if flag != sc => {
                out.push((&text[start..i], flag));
                start = i;
                current = Some(sc);
            }
            None => current = Some(sc),
            _ => {}
        }
    }
    if let Some(flag) = current {
        out.push((&text[start..], flag));
    }
    out
}

/// Split a CJK run into segments, each with the face it is set in: the
/// picked Chinese font for what it has ([`set_picked`]); else squeezed
/// punctuation ([`squeeze_segments`]) in [`CjkFace::Punct`], the characters
/// of [`sc_segments`] in [`CjkFace::Sc`], the rest in [`CjkFace::Tc`]. The
/// segments always concatenate to `text`.
pub fn cjk_segments(text: &str, bold: bool) -> Vec<(&str, CjkFace)> {
    let punct = if simplified_shapes() {
        CjkFace::PunctSc
    } else {
        CjkFace::Punct
    };
    let bundled = |text, out: &mut Vec<_>| {
        for (part, narrow) in squeeze_segments(text) {
            if narrow {
                out.push((part, punct));
            } else {
                push_shapes(part, out);
            }
        }
    };
    in_picked(text, bold, bundled)
}

/// [`cjk_segments`] for code, which keeps its fullwidth punctuation.
pub fn code_cjk_segments(text: &str) -> Vec<(&str, CjkFace)> {
    in_picked(text, false, push_shapes)
}

fn push_shapes<'a>(text: &'a str, out: &mut Vec<(&'a str, CjkFace)>) {
    for (part, sc) in sc_segments(text) {
        out.push((part, if sc { CjkFace::Sc } else { CjkFace::Tc }));
    }
}

/// `text` in the picked Chinese font, and what that lacks as `bundled` says.
fn in_picked<'a>(
    text: &'a str,
    bold: bool,
    bundled: impl Fn(&'a str, &mut Vec<(&'a str, CjkFace)>),
) -> Vec<(&'a str, CjkFace)> {
    let mut out = Vec::new();
    let picked = picked_fonts();
    let weight = if bold { BOLD } else { REGULAR };
    match picked.chinese.at(weight) {
        Some((face, weight)) => {
            for (part, has) in face.covered(text) {
                if has {
                    out.push((part, CjkFace::Picked(face.family, weight)));
                } else {
                    bundled(part, &mut out);
                }
            }
        }
        None => bundled(text, &mut out),
    }
    out
}

/// Split a run without CJK characters into segments, each with the family
/// and weight it is set in: the picked text font for what it has, else
/// [`UI_FAMILY`] at `weight`.
pub fn text_segments(text: &str, weight: u16) -> Vec<(&str, &'static str, u16)> {
    let picked = picked_fonts();
    let Some((face, at)) = picked.text.at(weight) else {
        return vec![(text, UI_FAMILY, weight)];
    };
    face.covered(text)
        .into_iter()
        .map(|(part, has)| {
            if has {
                (part, face.family, at)
            } else {
                (part, UI_FAMILY, weight)
            }
        })
        .collect()
}

/// The font for `text` as a whole in a document's words: the picked text font
/// when it has every character.
pub fn text_font(text: &str, weight: u16) -> iced::Font {
    match text_segments(text, weight)[..] {
        [(_, family, weight)] => font(family, weight),
        _ => font(UI_FAMILY, weight),
    }
}

/// An Iced font at the nearest of its weights, which are hundreds.
pub fn font(family: &'static str, weight: u16) -> iced::Font {
    use iced::font::Weight::*;
    let weights = [
        Thin, ExtraLight, Light, Normal, Medium, Semibold, Bold, ExtraBold, Black,
    ];
    iced::Font {
        weight: weights[usize::from(weight / 100).clamp(1, 9) - 1],
        ..iced::Font::with_name(family)
    }
}

pub const REGULAR: u16 = 400;
pub const SEMIBOLD: u16 = 600;
pub const BOLD: u16 = 700;

/// What a font is picked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontSlot {
    /// Latin, Greek and Cyrillic words.
    Text,
    /// Chinese characters, kana and their punctuation.
    Chinese,
}

/// A font family of the system, for the font list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Family {
    /// The name that picks it.
    pub name: String,
    /// Its name in its own language, when that is another one.
    pub local: Option<String>,
    /// Has the letters of Latin text.
    pub text: bool,
    /// Has common hanzi.
    pub chinese: bool,
}

/// A family that Settings picked, as the system has it.
#[derive(Debug)]
struct Picked {
    family: &'static str,
    /// The weights of its upright faces, sorted.
    weights: Vec<u16>,
    /// The sorted code points of its regular face.
    chars: Vec<u32>,
}

impl Picked {
    fn find(name: &str) -> Option<Picked> {
        load();
        let mut fonts = iced::advanced::graphics::text::font_system()
            .write()
            .unwrap_or_else(|e| e.into_inner());
        Self::find_in(fonts.raw().db_mut(), name)
    }

    fn find_in(db: &mut fontdb::Database, name: &str) -> Option<Picked> {
        let has_name = |f: &&fontdb::FaceInfo| f.families.iter().any(|(n, _)| n == name);
        let faces: Vec<(fontdb::ID, u16)> = db
            .faces()
            .filter(|f| is_upright(f))
            .filter(has_name)
            .map(|f| (f.id, f.weight.0))
            .collect();
        let (regular, _) = *faces.iter().min_by_key(|(_, w)| w.abs_diff(REGULAR))?;
        let (chars, range) = db.with_face_data(regular, |data, index| {
            let font = FontRef::from_index(data, index).ok()?;
            let range = font.fvar().ok().and_then(|fvar| {
                let axes = fvar.axes().ok()?;
                let axis = axes
                    .iter()
                    .find(|a| a.axis_tag().to_be_bytes() == *b"wght")?;
                let whole = |v: f64| v.clamp(0.0, 1000.0) as u16;
                Some((
                    whole(axis.min_value().to_f64()),
                    whole(axis.max_value().to_f64()),
                ))
            });
            Some((codepoints_of(&font), range))
        })??;
        let mut weights: Vec<u16> = faces.iter().map(|(_, w)| *w).collect();
        // A variable font is in the database once, at its default weight, and
        // cosmic-text takes only a face of the exact weight. It draws a face
        // at the weight asked for, so an entry for each weight is enough.
        if let Some((min, max)) = range {
            for weight in [REGULAR, SEMIBOLD, BOLD] {
                if (min..=max).contains(&weight) && !weights.contains(&weight) {
                    let mut face = db.face(regular)?.clone();
                    face.weight = fontdb::Weight(weight);
                    db.push_face_info(face);
                    weights.push(weight);
                }
            }
        }
        // `iced::Font` only names the hundreds.
        weights.retain(|w| w % 100 == 0 && (100..=900).contains(w));
        weights.sort_unstable();
        weights.dedup();
        (!weights.is_empty()).then(|| Picked {
            family: interned(name),
            weights,
            chars,
        })
    }

    /// The weight to set `want` in. `None` for bold when the family has none:
    /// the bundled bold shows the emphasis that this family would lose.
    fn weight(&self, want: u16) -> Option<u16> {
        let nearest = |w: &&u16| w.abs_diff(want);
        if want >= SEMIBOLD {
            return self
                .weights
                .iter()
                .filter(|w| **w >= SEMIBOLD)
                .min_by_key(nearest)
                .copied();
        }
        self.weights.iter().min_by_key(nearest).copied()
    }

    /// Split `text` into consecutive segments: `true` for what this family
    /// draws. Marks and joiners stay with the character before them.
    fn covered<'a>(&self, text: &'a str) -> Vec<(&'a str, bool)> {
        let joins = |c: char| matches!(c, '\u{300}'..='\u{36f}' | '\u{200c}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}');
        let mut out: Vec<(&str, bool)> = Vec::new();
        let (mut start, mut current) = (0, None);
        for (i, c) in text.char_indices() {
            let has = match current {
                Some(flag) if joins(c) || c == '\n' => flag,
                _ => self.chars.binary_search(&(c as u32)).is_ok(),
            };
            if current.is_some_and(|flag| flag != has) {
                out.push((&text[start..i], !has));
                start = i;
            }
            current = Some(has);
        }
        if let Some(flag) = current {
            out.push((&text[start..], flag));
        }
        out
    }
}

fn is_upright(face: &fontdb::FaceInfo) -> bool {
    face.style == fontdb::Style::Normal && face.stretch == fontdb::Stretch::Normal
}

/// `iced::Font` holds a name for as long as the app runs. Each name that was
/// picked is kept once.
fn interned(name: &str) -> &'static str {
    static NAMES: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let mut names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(known) = names.iter().find(|n| **n == name) {
        return known;
    }
    let name: &'static str = Box::leak(name.to_owned().into_boxed_str());
    names.push(name);
    name
}

/// A picked name, and its family when the system has it.
#[derive(Debug, Default)]
struct Pick {
    name: Option<String>,
    face: Option<Picked>,
}

impl Pick {
    fn new(name: Option<&str>) -> Pick {
        Pick {
            name: name.map(str::to_owned),
            face: None,
        }
    }

    fn find(name: Option<&str>) -> Pick {
        Pick {
            face: name.and_then(Picked::find),
            ..Pick::new(name)
        }
    }

    /// The family and the weight it sets `want` in.
    fn at(&self, want: u16) -> Option<(&Picked, u16)> {
        let face = self.face.as_ref()?;
        Some((face, face.weight(want)?))
    }
}

#[derive(Debug, Default)]
struct PickedFonts {
    text: Pick,
    chinese: Pick,
}

type Shared = std::sync::Arc<PickedFonts>;
#[cfg(not(test))]
static PICKED: std::sync::LazyLock<std::sync::RwLock<Shared>> =
    std::sync::LazyLock::new(Default::default);
#[cfg(test)]
thread_local! {
    static PICKED: std::cell::RefCell<Shared> = std::cell::RefCell::default();
}

fn picked_fonts() -> Shared {
    #[cfg(not(test))]
    return PICKED.read().unwrap_or_else(|e| e.into_inner()).clone();
    #[cfg(test)]
    return PICKED.with(|p| p.borrow().clone());
}

/// Sets the families that text laid out from now on takes; `None` is the
/// bundled one. A family that the system lacks counts as `None`. Looks the
/// families up at once, which locks the font system: layout holds that lock
/// when it asks for them.
pub fn set_picked(text: Option<&str>, chinese: Option<&str>) {
    store_picked(PickedFonts {
        text: Pick::find(text),
        chinese: Pick::find(chinese),
    });
}

/// [`set_picked`] for an export, which names the families and sets no text:
/// it does not wait for the scan of the system's fonts.
pub fn set_picked_names(text: Option<&str>, chinese: Option<&str>) {
    store_picked(PickedFonts {
        text: Pick::new(text),
        chinese: Pick::new(chinese),
    });
}

fn store_picked(picked: PickedFonts) {
    let picked = Shared::new(picked);
    #[cfg(not(test))]
    {
        *PICKED.write().unwrap_or_else(|e| e.into_inner()) = picked;
    }
    #[cfg(test)]
    PICKED.with(|p| *p.borrow_mut() = picked);
    faces_changed();
}

/// Whether the system has the family that is picked for `slot`.
pub fn is_installed(slot: FontSlot) -> bool {
    let picked = picked_fonts();
    let pick = match slot {
        FontSlot::Text => &picked.text,
        FontSlot::Chinese => &picked.chinese,
    };
    pick.face.is_some()
}

/// The picked names, text first.
pub fn picked_names() -> [Option<String>; 2] {
    let picked = picked_fonts();
    [picked.text.name.clone(), picked.chinese.name.clone()]
}

/// The system's families that can set text or Chinese, by name. Reads every
/// font file: not on the UI thread.
pub fn installed_families() -> Vec<Family> {
    use iced::advanced::graphics::text::font_system;
    load();
    let db = {
        let mut fonts = font_system().write().unwrap_or_else(|e| e.into_inner());
        fonts.raw().db_mut().clone()
    };
    families_in(&db)
}

fn families_in(db: &fontdb::Database) -> Vec<Family> {
    let bundled: Vec<&str> = db
        .faces()
        .filter(|f| matches!(f.source, fontdb::Source::Binary(_)))
        .filter_map(|f| f.families.first().map(|(n, _)| n.as_str()))
        .collect();
    let mut out: std::collections::BTreeMap<String, Family> = Default::default();
    for face in db.faces().filter(|f| is_upright(f)) {
        let Some((name, _)) = face.families.first() else {
            continue;
        };
        // A dot marks a font that macOS keeps to itself.
        if name.starts_with('.') || bundled.contains(&name.as_str()) || out.contains_key(name) {
            continue;
        }
        let has = db.with_face_data(face.id, |data, index| {
            let map = FontRef::from_index(data, index).ok()?;
            let map = map.charmap();
            Some(["AZaz09.", "的一人"].map(|all| all.chars().all(|c| map.map(c).is_some())))
        });
        if let Some(Some([text, chinese])) = has {
            if text || chinese {
                let local = face.families.iter().map(|(n, _)| n).find(|n| !n.is_ascii());
                let family = Family {
                    name: name.clone(),
                    local: local.filter(|n| *n != name).cloned(),
                    text,
                    chinese,
                };
                out.insert(name.clone(), family);
            }
        }
    }
    let mut out: Vec<Family> = out.into_values().collect();
    out.sort_by_cached_key(|f| f.name.to_lowercase());
    out
}

#[cfg(test)]
mod tests {
    use super::BUNDLED;
    use iced::advanced::graphics::text::cosmic_text::{
        fontdb, Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Weight,
    };
    use std::sync::Arc;

    /// Shape `text` the way Iced does (family "Inter" at `weight`, only the
    /// bundled fonts loaded) and return the family of each glyph's face.
    fn shaped_families(text: &str, weight: Weight) -> Vec<String> {
        shaped_families_in("Inter", text, weight)
    }

    fn shaped_families_in(family: &'static str, text: &str, weight: Weight) -> Vec<String> {
        let sources = BUNDLED
            .iter()
            .map(|bytes| fontdb::Source::Binary(Arc::new(*bytes)));
        let mut fonts = FontSystem::new_with_fonts(sources);
        let mut buffer = Buffer::new(&mut fonts, Metrics::new(16.0, 20.0));
        buffer.set_text(
            &mut fonts,
            text,
            &Attrs::new().family(Family::Name(family)).weight(weight),
            Shaping::Advanced,
            None,
        );
        buffer.shape_until_scroll(&mut fonts, false);
        let mut out = Vec::new();
        for run in buffer.layout_runs() {
            for glyph in run.glyphs {
                let face = fonts.db().face(glyph.font_id).expect("face");
                out.push(face.families[0].0.clone());
            }
        }
        out
    }

    #[test]
    fn inter_weights_resolve_to_inter_not_the_monospace_fallback() {
        for weight in [
            Weight::NORMAL,
            Weight::MEDIUM,
            Weight::SEMIBOLD,
            Weight::BOLD,
        ] {
            let families = shaped_families("Plain bold words", weight);
            assert!(!families.is_empty());
            assert!(
                families.iter().all(|f| f == "Inter"),
                "weight {weight:?} shaped with {families:?}"
            );
        }
    }

    /// Sum of glyph advances (px at 16 px) for `text`, each squeeze segment
    /// shaped in its own family as the renderer does.
    fn cjk_advance(text: &str) -> f32 {
        let sources = BUNDLED
            .iter()
            .map(|bytes| fontdb::Source::Binary(Arc::new(*bytes)));
        let mut fonts = FontSystem::new_with_fonts(sources);
        let mut total = 0.0;
        for (segment, narrow) in super::squeeze_segments(text) {
            let family = if narrow {
                super::PUNCT_FAMILY
            } else {
                super::CJK_FAMILY
            };
            let mut buffer = Buffer::new(&mut fonts, Metrics::new(16.0, 24.0));
            buffer.set_size(&mut fonts, Some(100_000.0), None);
            buffer.set_text(
                &mut fonts,
                segment,
                &Attrs::new()
                    .family(Family::Name(family))
                    .weight(Weight::NORMAL),
                Shaping::Advanced,
                None,
            );
            buffer.shape_until_scroll(&mut fonts, false);
            total += buffer
                .layout_runs()
                .flat_map(|run| run.glyphs.iter().map(|g| g.w).collect::<Vec<_>>())
                .sum::<f32>();
        }
        total
    }

    #[test]
    fn cjk_text_resolves_to_the_bundled_noto_sans_tc() {
        for weight in [Weight::NORMAL, Weight::BOLD] {
            let families = shaped_families_in(super::CJK_FAMILY, "閱讀體驗，中文。", weight);
            assert!(!families.is_empty());
            assert!(
                families.iter().all(|f| f == "Noto Sans TC"),
                "weight {weight:?} shaped with {families:?}"
            );
        }
    }

    /// Shape `text` in `family` at `weight` with only the bundled fonts in
    /// the database (no system fonts), and return each glyph's face family
    /// and weight.
    fn shaped_bundled_faces(
        family: &'static str,
        text: &str,
        weight: Weight,
    ) -> Vec<(String, u16)> {
        let mut db = fontdb::Database::new();
        for bytes in BUNDLED {
            db.load_font_source(fontdb::Source::Binary(Arc::new(bytes)));
        }
        let mut fonts = FontSystem::new_with_locale_and_db("en-US".to_string(), db);
        let mut buffer = Buffer::new(&mut fonts, Metrics::new(16.0, 20.0));
        buffer.set_text(
            &mut fonts,
            text,
            &Attrs::new().family(Family::Name(family)).weight(weight),
            Shaping::Advanced,
            None,
        );
        buffer.shape_until_scroll(&mut fonts, false);
        let mut out = Vec::new();
        for run in buffer.layout_runs() {
            for glyph in run.glyphs {
                let face = fonts.db().face(glyph.font_id).expect("face");
                out.push((face.families[0].0.clone(), face.weight.0));
            }
        }
        out
    }

    #[test]
    fn simplified_hanzi_missing_from_tc_resolve_to_the_bundled_noto_sans_sc() {
        for weight in [Weight::NORMAL, Weight::BOLD] {
            let faces = shaped_bundled_faces(super::CJK_SC_FAMILY, "阶计时这们说还没", weight);
            assert_eq!(faces.len(), 8, "{faces:?}");
            assert!(
                faces
                    .iter()
                    .all(|(f, w)| f == "Noto Sans SC" && *w == weight.0),
                "weight {weight:?} shaped with {faces:?}"
            );
        }
    }

    /// The bundled faces, each with its cmap.
    fn bundled_cmaps() -> Vec<(String, u16, Vec<u32>)> {
        let sources = BUNDLED
            .iter()
            .map(|bytes| fontdb::Source::Binary(Arc::new(*bytes)));
        let mut db = fontdb::Database::new();
        for source in sources {
            db.load_font_source(source);
        }
        db.faces()
            .map(|face| {
                let cmap = db
                    .with_face_data(face.id, |data, _| super::codepoints(data))
                    .expect("bundled face data");
                (face.families[0].0.clone(), face.weight.0, cmap)
            })
            .collect()
    }

    #[test]
    fn every_gb2312_hanzi_is_in_a_bundled_cjk_face_at_both_weights() {
        let gb2312: Vec<char> = include_str!("../tests/fixtures/gb2312-hanzi.txt")
            .trim_end()
            .chars()
            .collect();
        assert_eq!(gb2312.len(), 6763);
        let faces = bundled_cmaps();
        for weight in [400u16, 700] {
            let covered = |family: &str, c: char| {
                faces.iter().any(|(f, w, cmap)| {
                    f == family && *w == weight && cmap.binary_search(&(c as u32)).is_ok()
                })
            };
            let missing: String = gb2312
                .iter()
                .copied()
                .filter(|&c| !covered(super::CJK_FAMILY, c) && !covered(super::CJK_SC_FAMILY, c))
                .collect();
            assert!(
                missing.is_empty(),
                "weight {weight}: {} missing: {missing}",
                missing.chars().count()
            );
        }
    }

    /// Outside Big5's common hanzi, yet in everyday text.
    const EXTRA_TC: &str = "丼佢冇凈咁咗咲哋啱啲喎喺嗰嘅嘢噁噠嚟囍囧埗孖屌峇峯崐巿搵攞旻欸滙焗瑄瑋癇碁磡粧糬紓綫緋舖菓蔘蔦薈裏説諗謾遶邨鈦鈺銹靚飆饋";

    #[test]
    fn everyday_hanzi_outside_big5s_common_ones_are_in_the_tc_face() {
        assert_eq!(EXTRA_TC.chars().count(), 60);
        for weight in [Weight::NORMAL, Weight::BOLD] {
            let faces = shaped_bundled_faces(super::CJK_FAMILY, EXTRA_TC, weight);
            assert_eq!(faces.len(), 60);
            assert!(
                faces
                    .iter()
                    .all(|(f, w)| f == "Noto Sans TC" && *w == weight.0),
                "weight {weight:?} shaped with {faces:?}"
            );
        }
    }

    #[test]
    fn sc_face_holds_what_the_tc_face_lacks_or_draws_differently() {
        let faces = bundled_cmaps();
        let cmap = |family: &str, weight: u16| {
            faces
                .iter()
                .find(|(f, w, _)| f == family && *w == weight)
                .map(|(_, _, c)| c.clone())
                .unwrap_or_else(|| panic!("no bundled {family} at {weight}"))
        };
        let tc = cmap(super::CJK_FAMILY, 400);
        let sc = cmap(super::CJK_SC_FAMILY, 400);
        assert_eq!(cmap(super::CJK_FAMILY, 700), tc);
        assert_eq!(cmap(super::CJK_SC_FAMILY, 700), sc);
        // 3078 missing hanzi, 1683 with another shape, 8 stops.
        assert_eq!(sc.len(), 3078 + 1683 + 8);
        let lacks = sc.iter().filter(|c| tc.binary_search(c).is_err());
        assert_eq!(lacks.count(), 3078);
        for c in sc.iter().map(|&c| char::from_u32(c).unwrap()) {
            assert!(super::in_sc_face(c, true));
            let in_tc = tc.binary_search(&(c as u32)).is_ok();
            assert_eq!(super::in_sc_face(c, false), !in_tc, "{c}");
        }
        // The same shape in both: always the TC face.
        assert!(!super::in_sc_face('中', true));
    }

    #[test]
    fn simplified_shapes_set_shared_hanzi_and_stops_in_the_sc_faces() {
        use super::{set_hanzi_shapes, CjkFace::*, HanziShapes};
        let seg = |t| super::cjk_segments(t, false);
        assert_eq!(seg("芯片。"), vec![("芯片。", Tc)]);
        set_hanzi_shapes(HanziShapes::Simplified);
        assert_eq!(seg("中芯片。"), vec![("中", Tc), ("芯片。", Sc)]);
        assert_eq!(seg("。「中"), vec![("。", PunctSc), ("「中", Tc)]);
        set_hanzi_shapes(HanziShapes::Traditional);
        assert_eq!(seg("中芯片。"), vec![("中芯片。", Tc)]);
        for weight in [Weight::NORMAL, Weight::BOLD] {
            for (family, text) in [
                (super::CJK_SC_FAMILY, "芯片，。、．；：？！"),
                (super::PUNCT_SC_FAMILY, "」「，。、．"),
            ] {
                let faces = shaped_bundled_faces(family, text, weight);
                assert!(
                    faces.iter().all(|(f, w)| f == family && *w == weight.0),
                    "{faces:?}"
                );
            }
        }
    }

    #[test]
    fn the_first_chinese_language_of_the_system_decides_the_shapes() {
        let simplified =
            |list: &[&str]| super::prefers_simplified(list.iter().map(|s| s.to_string()));
        for yes in [
            &["zh-Hans-CN"][..],
            &["zh_CN.UTF-8"],
            &["zh-SG"],
            &["zh-Hans-TW"],
            &["zh"],
            &["en-US", "zh-Hans-US", "zh-Hant-TW"],
        ] {
            assert!(simplified(yes), "{yes:?}");
        }
        for no in [
            &[][..],
            &["en-US", "ja-JP"],
            &["zh-Hant-TW"],
            &["zh-TW"],
            &["zh_HK.UTF-8"],
            &["zh-Hant-CN"],
            &["zh-Hant-TW", "zh-Hans-CN"],
        ] {
            assert!(!simplified(no), "{no:?}");
        }
    }

    #[test]
    fn cjk_segments_send_simplified_hanzi_missing_from_tc_to_the_sc_face() {
        use super::CjkFace::*;
        let seg = |t| super::cjk_segments(t, false);
        assert_eq!(
            seg("阶段累计耗时"),
            vec![("阶", Sc), ("段累", Tc), ("计", Sc), ("耗", Tc), ("时", Sc)]
        );
        assert_eq!(seg("閱讀體驗"), vec![("閱讀體驗", Tc)]);
        // Squeezed punctuation keeps its own face next to SC hanzi.
        assert_eq!(
            seg("（计）。"),
            vec![("（", Tc), ("计", Sc), ("）", Punct), ("。", Tc)]
        );
        assert_eq!(seg(""), vec![]);
        for s in [
            "阶段累计耗时",
            "他说：「这们」。",
            "繁體与简体混排",
            "（计）。",
        ] {
            let joined: String = seg(s).iter().map(|(p, _)| *p).collect();
            assert_eq!(joined, s);
        }
    }

    #[test]
    fn adjacent_fullwidth_brackets_and_stops_are_squeezed_to_half() {
        let eps = 0.01;
        // Closing + opening, closing + closing, opening + opening: first glyph halves.
        assert!(
            (cjk_advance("」「") - 24.0).abs() < eps,
            "{}",
            cjk_advance("」「")
        );
        assert!(
            (cjk_advance("）」") - 24.0).abs() < eps,
            "{}",
            cjk_advance("）」")
        );
        assert!(
            (cjk_advance("（「") - 24.0).abs() < eps,
            "{}",
            cjk_advance("（「")
        );
        assert!(
            (cjk_advance("。「") - 24.0).abs() < eps,
            "{}",
            cjk_advance("。「")
        );
        // Not adjacent to other punctuation: stay full width.
        assert!(
            (cjk_advance("「這」") - 48.0).abs() < eps,
            "{}",
            cjk_advance("「這」")
        );
        assert!(
            (cjk_advance("這。這") - 48.0).abs() < eps,
            "{}",
            cjk_advance("這。這")
        );
        assert!((cjk_advance("。") - 16.0).abs() < eps);
    }

    #[test]
    fn squeeze_segments_cover_the_text_exactly_and_mark_only_adjacent_punctuation() {
        use super::squeeze_segments as seg;
        let joined = |t: &str| seg(t).iter().map(|(s, _)| *s).collect::<String>();
        for s in [
            "」「",
            "他說（好",
            "是）。",
            "他說：「好」。「對」",
            "沒有標點",
            "",
        ] {
            assert_eq!(joined(s), s);
        }
        assert_eq!(seg("「這」"), vec![("「這」", false)]);
        assert_eq!(seg("沒有標點"), vec![("沒有標點", false)]);
        assert_eq!(seg("」「"), vec![("」", true), ("「", false)]);
        assert_eq!(
            seg("是）。"),
            vec![("是", false), ("）", true), ("。", false)]
        );
        assert_eq!(seg("（「"), vec![("（", true), ("「", false)]);
        // Opening followed by closing is left alone; colon is not squeezed.
        assert_eq!(seg("「」"), vec![("「」", false)]);
        assert_eq!(seg("：「"), vec![("：「", false)]);
    }

    #[test]
    fn punct_face_keeps_original_code_points_in_its_own_family() {
        for weight in [Weight::NORMAL, Weight::BOLD] {
            let families = shaped_families_in(super::PUNCT_FAMILY, "」「，。", weight);
            assert!(
                families.iter().all(|f| f == "rmdv CJK Punct"),
                "{families:?}"
            );
        }
    }

    fn picked(db: &mut fontdb::Database, name: &str) -> super::Picked {
        super::Picked::find_in(db, name).expect(name)
    }

    #[test]
    fn a_variable_font_is_picked_with_its_bold() {
        let mut db = fontdb::Database::new();
        db.load_font_source(fontdb::Source::Binary(Arc::new(super::UI_REGULAR)));
        let name = db.faces().next().unwrap().families[0].0.clone();
        let face = picked(&mut db, &name);
        assert_eq!(face.weights, [400, 600, 700]);
        // Picked again, it adds nothing.
        let faces = db.len();
        assert_eq!(picked(&mut db, &name).weights, [400, 600, 700]);
        assert_eq!(db.len(), faces);
        // And cosmic-text draws the added weight.
        let mut fonts = FontSystem::new_with_locale_and_db("en-US".into(), db);
        let mut width = |weight| {
            let mut buffer = Buffer::new(&mut fonts, Metrics::new(16.0, 20.0));
            let attrs = Attrs::new().family(Family::Name(&name)).weight(weight);
            buffer.set_text(&mut fonts, "Plain words", &attrs, Shaping::Advanced, None);
            buffer.shape_until_scroll(&mut fonts, false);
            let run = buffer.layout_runs().next().unwrap();
            run.line_w
        };
        assert!(width(Weight::BOLD) > width(Weight::NORMAL) + 1.0);
    }

    #[test]
    fn a_family_without_bold_leaves_bold_to_the_bundled_font() {
        let mut db = fontdb::Database::new();
        db.load_font_source(fontdb::Source::Binary(Arc::new(super::MONO_REGULAR)));
        let face = picked(&mut db, super::MONO_FAMILY);
        assert_eq!(face.weight(400), Some(400));
        assert_eq!(face.weight(600), None);
        let light_and_bold = super::Picked {
            weights: vec![300, 700],
            ..face
        };
        assert_eq!(light_and_bold.weight(400), Some(300));
        assert_eq!(light_and_bold.weight(600), Some(700));
        assert!(super::Picked::find_in(&mut db, "No Such Font").is_none());
    }

    #[test]
    fn picked_fonts_set_what_they_have() {
        use super::{cjk_segments, code_cjk_segments, set_picked, text_segments, CjkFace::*};
        set_picked(Some(super::MONO_FAMILY), Some(super::PUNCT_FAMILY));
        assert_eq!(
            text_segments("ab 🙂", 400),
            [("ab ", super::MONO_FAMILY, 400), ("🙂", "Inter", 400)]
        );
        // An accent that stands alone stays with its letter.
        assert_eq!(text_segments("e\u{301}", 400).len(), 1);
        let stop = |w| Picked(super::PUNCT_FAMILY, w);
        assert_eq!(
            cjk_segments("。中", true),
            [("。", stop(700)), ("中", Tc)],
            "what the picked font lacks keeps the bundled face"
        );
        assert_eq!(code_cjk_segments("。"), [("。", stop(400))]);
        set_picked(Some("No Such Font"), None);
        assert_eq!(text_segments("ab", 400), [("ab", "Inter", 400)]);
        assert!(!super::is_installed(super::FontSlot::Text));
    }

    #[test]
    fn the_font_list_leaves_out_the_bundled_fonts() {
        let mut db = fontdb::Database::new();
        for face in BUNDLED {
            db.load_font_source(fontdb::Source::Binary(Arc::new(face)));
        }
        assert_eq!(super::families_in(&db), []);
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/assets/fonts");
        let mut db = fontdb::Database::new();
        for name in ["NotoSansTC-Regular.ttf", "Inter-Bold.ttf", "lucide.ttf"] {
            db.load_font_file(file.join(name)).unwrap();
        }
        let list = super::families_in(&db);
        let list: Vec<_> = list
            .iter()
            .map(|f| (f.name.as_str(), f.text, f.chinese))
            .collect();
        assert_eq!(
            list,
            [("Inter", true, false), ("Noto Sans TC", false, true)]
        );
    }
}
