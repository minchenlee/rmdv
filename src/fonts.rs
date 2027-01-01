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
}

impl CjkFace {
    pub fn family(self) -> &'static str {
        match self {
            CjkFace::Tc => CJK_FAMILY,
            CjkFace::Sc => CJK_SC_FAMILY,
            CjkFace::Punct => PUNCT_FAMILY,
            CjkFace::PunctSc => PUNCT_SC_FAMILY,
        }
    }
}

/// Sorted code points that `font` maps to a glyph (its cmap).
fn codepoints(font: &[u8]) -> Vec<u32> {
    use iced::advanced::graphics::text::cosmic_text::skrifa::{FontRef, MetadataProvider};
    let mut out: Vec<u32> = FontRef::new(font)
        .map(|f| f.charmap().mappings().map(|(c, _)| c).collect())
        .unwrap_or_default();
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

/// Split a CJK run into segments, each with the bundled face it is set in:
/// squeezed punctuation ([`squeeze_segments`]) in [`CjkFace::Punct`],
/// the characters of [`sc_segments`] in [`CjkFace::Sc`], the rest in
/// [`CjkFace::Tc`]. The segments always concatenate to `text`.
pub fn cjk_segments(text: &str) -> Vec<(&str, CjkFace)> {
    let punct = if simplified_shapes() {
        CjkFace::PunctSc
    } else {
        CjkFace::Punct
    };
    let mut out = Vec::new();
    for (part, narrow) in squeeze_segments(text) {
        if narrow {
            out.push((part, punct));
            continue;
        }
        for (sub, sc) in sc_segments(part) {
            out.push((sub, if sc { CjkFace::Sc } else { CjkFace::Tc }));
        }
    }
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
        use super::{cjk_segments as seg, set_hanzi_shapes, CjkFace::*, HanziShapes};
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
        use super::{cjk_segments as seg, CjkFace::*};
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
}
