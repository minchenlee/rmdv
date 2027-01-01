//! Diagram rendering core — Mermaid + Graphviz/DOT pipelines.
//!
//! Pure-Rust, blocking renderer plus an LRU cache. Higher layers (T3 render path,
//! T4 app integration) wrap the blocking call in `iced::Task::perform` and feed
//! the resulting SVG into `iced::widget::svg::Handle`.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::num::NonZeroUsize;
use std::sync::{Arc, LazyLock};

pub use crate::ast::DiagramKind;
use crate::theme::Palette;

use iced::widget::image;
use iced::Color;
use resvg::usvg::fontdb::{Database, Family, Query, Source};
use tokio::sync::Semaphore;

/// Font database used by `usvg` when rasterizing diagram SVGs.
/// Lazy because `load_system_fonts()` takes ~200-300ms on macOS and we
/// don't want to pay it until the first diagram renders. Shared via Arc
/// so each `usvg::Options` clones a cheap handle.
static SYSTEM_FONTDB: LazyLock<Database> = LazyLock::new(|| {
    let mut db = Database::new();
    db.load_system_fonts();
    db
});
static TRADITIONAL_FONTDB: LazyLock<Arc<Database>> =
    LazyLock::new(|| Arc::new(with_bundled_fonts(&SYSTEM_FONTDB, false)));
static SIMPLIFIED_FONTDB: LazyLock<Arc<Database>> =
    LazyLock::new(|| Arc::new(with_bundled_fonts(&SYSTEM_FONTDB, true)));

/// The faces of `system` and the bundled ones, with the generic families
/// pointed at faces that are there. usvg drops text whose families are all
/// missing, and serif is its last resort for every text, so serif in
/// particular must resolve. `simplified`: hanzi take their Simplified shapes.
fn with_bundled_fonts(system: &Database, simplified: bool) -> Database {
    let [traditional, simple, ui, mono] = crate::fonts::DRAWING;
    let hanzi = if simplified {
        [simple, traditional]
    } else {
        [traditional, simple]
    };
    let mut db = Database::new();
    // The first face that has a character draws it, so the system's fonts
    // come after these or they would choose the shapes of hanzi.
    for face in hanzi {
        db.load_font_source(Source::Binary(Arc::new(face)));
    }
    for face in system.faces() {
        db.push_face_info(face.clone());
    }
    for face in [ui, mono] {
        db.load_font_source(Source::Binary(Arc::new(face)));
    }
    let first_of = |names: &[&'static str], bundled: &'static str| {
        let held = |name: &&str| {
            db.query(&Query {
                families: &[Family::Name(name)],
                ..Query::default()
            })
            .is_some()
        };
        names.iter().copied().find(held).unwrap_or(bundled)
    };
    // The macOS name first, then the Windows one.
    let serif = first_of(&["Times", "Times New Roman"], crate::fonts::UI_FAMILY);
    let sans = first_of(&["Helvetica", "Arial"], crate::fonts::UI_FAMILY);
    let mono = first_of(&["Menlo"], crate::fonts::MONO_FAMILY);
    db.set_serif_family(serif);
    db.set_sans_serif_family(sans);
    db.set_monospace_family(mono);
    db
}

/// Cap on concurrent diagram renders. Each render acquires one permit before
/// dispatching to `spawn_blocking`. Prevents many simultaneous renders from
/// saturating the blocking thread pool while the UI thread tries to redraw.
static RENDER_LIMIT: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(3));

/// Maximum accepted source size (bytes). Anything larger is rejected before
/// the parser/renderer runs.
pub const MAX_SOURCE_BYTES: usize = 64 * 1024;

/// Maximum accepted rendered SVG size (bytes).
pub const MAX_SVG_BYTES: usize = 4 * 1024 * 1024;

/// Default LRU cache capacity.
pub const DEFAULT_CACHE_CAP: usize = 64;

/// Soft byte budget for the diagram cache. Entry heights are uncapped
/// (MAX_WIDTH only bounds width), so 64 tall retina pixmaps can reach
/// hundreds of MB; this bounds retained RGBA + SVG bytes. Generous enough
/// that a realistic single document never evicts.
pub const DEFAULT_CACHE_BYTE_BUDGET: usize = 256 * 1024 * 1024;

/// Retina supersample factor for inline rasterization. The pixmap is rendered
/// at this multiple of the SVG's intrinsic size for crispness; consumers that
/// want intrinsic logical size (math display) divide pixel dims by this.
pub const RASTER_SCALE: f32 = 2.0;

/// Output of a successful diagram render. Carries the raw SVG bytes plus a
/// pre-rasterized RGBA pixmap so the UI thread never re-parses SVG at draw
/// time.
#[derive(Debug, Clone)]
pub struct RenderOutput {
    pub svg: Vec<u8>,
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

/// State of a diagram in the cache.
#[derive(Debug, Clone)]
pub enum DiagramState {
    /// A render task is in flight.
    Pending,
    /// Render completed successfully.
    ///
    /// - `inline` is a pre-rasterized image handle used for both inline view
    ///   and the zoom modal (`crate::zoom_viewer`, the same viewer as for
    ///   normal images). Bypasses iced_wgpu's per-redraw SVG parse/raster
    ///   step.
    /// - `source_bytes` is the raw SVG payload (copy/export).
    Ready {
        inline: image::Handle,
        source_bytes: Arc<Vec<u8>>,
        /// Device-pixel width of the rasterized image. Math display divides by
        /// [`RASTER_SCALE`] to recover the intended logical width (the inline
        /// raster is 2× for retina crispness; iced would otherwise draw it at
        /// 2× logical size). Diagrams ignore this — they fill the column.
        device_w: u32,
    },
    /// Render failed — held so we don't retry on every redraw.
    Err(String),
}

/// Retained heap cost of one cache entry: decoded RGBA pixels plus the raw
/// SVG payload. `Pending` costs nothing; `Err` only its message.
fn state_cost(s: &DiagramState) -> usize {
    match s {
        DiagramState::Pending => 0,
        DiagramState::Err(msg) => msg.len(),
        DiagramState::Ready {
            inline,
            source_bytes,
            ..
        } => {
            let pixels = match inline {
                image::Handle::Rgba { pixels, .. } => pixels.len(),
                _ => 0,
            };
            pixels + source_bytes.len()
        }
    }
}

/// LRU cache of rendered diagrams, keyed by `(content_hash, theme_id)`.
/// Bounded by entry count AND total byte cost: on insert, least-recently-used
/// entries are dropped until the tracked cost fits the byte budget. The entry
/// just inserted is never evicted, so the diagram being rendered right now
/// always displays.
#[derive(Debug)]
pub struct DiagramCache {
    inner: lru::LruCache<(u64, u32), DiagramState>,
    bytes: usize,
    byte_budget: usize,
}

impl DiagramCache {
    pub fn new(cap: usize) -> Self {
        Self::with_byte_budget(cap, DEFAULT_CACHE_BYTE_BUDGET)
    }

    pub fn with_byte_budget(cap: usize, byte_budget: usize) -> Self {
        let cap = NonZeroUsize::new(cap.max(1)).expect("cap >= 1");
        Self {
            inner: lru::LruCache::new(cap),
            bytes: 0,
            byte_budget,
        }
    }

    pub fn get(&mut self, key: &(u64, u32)) -> Option<&DiagramState> {
        self.inner.get(key)
    }

    /// Non-mutating lookup that does not bump LRU recency. Used by the render
    /// path, which only has a `&self` borrow of the cache.
    pub fn peek(&self, key: &(u64, u32)) -> Option<&DiagramState> {
        self.inner.peek(key)
    }

    pub fn put(&mut self, key: (u64, u32), value: DiagramState) {
        // LruCache::put drops the LRU entry silently when inserting a new key
        // at capacity; pop it ourselves first so the byte tracking stays exact.
        if !self.inner.contains(&key) && self.inner.len() == self.inner.cap().get() {
            if let Some((_, dropped)) = self.inner.pop_lru() {
                self.bytes = self.bytes.saturating_sub(state_cost(&dropped));
            }
        }
        self.bytes += state_cost(&value);
        if let Some(replaced) = self.inner.put(key, value) {
            self.bytes = self.bytes.saturating_sub(state_cost(&replaced));
        }
        while self.bytes > self.byte_budget && self.inner.len() > 1 {
            // A Pending entry at the LRU end costs 0 bytes — evicting it can't
            // reach the budget and would orphan its in-flight render task
            // (prime_diagram_cache would re-dispatch on the next pass). Stop
            // and accept the overshoot; the budget re-converges once the
            // pending renders complete and re-bump their keys.
            if matches!(self.inner.peek_lru(), Some((_, DiagramState::Pending))) {
                break;
            }
            if let Some((_, dropped)) = self.inner.pop_lru() {
                self.bytes = self.bytes.saturating_sub(state_cost(&dropped));
            } else {
                break;
            }
        }
    }

    pub fn remove(&mut self, key: &(u64, u32)) -> Option<DiagramState> {
        let removed = self.inner.pop(key);
        if let Some(state) = removed.as_ref() {
            self.bytes = self.bytes.saturating_sub(state_cost(state));
        }
        removed
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// Tracked retained cost in bytes (RGBA pixels + SVG payloads).
    pub fn cost_bytes(&self) -> usize {
        self.bytes
    }
}

impl Default for DiagramCache {
    fn default() -> Self {
        Self::new(DEFAULT_CACHE_CAP)
    }
}

/// Stable `u32` digest of a palette and of the shapes of hanzi. Used as a
/// cache-bust key so a change of either invalidates cached SVGs without
/// explicit pruning.
pub fn theme_id(palette: &Palette, simplified: bool) -> u32 {
    let mut h = DefaultHasher::new();
    simplified.hash(&mut h);
    // Hash every color-bearing field. We only need monotonic determinism — the
    // exact mixing isn't load-bearing.
    for c in [
        palette.bg,
        palette.surface,
        palette.surface_alt,
        palette.sidebar,
        palette.fg,
        palette.muted,
        palette.subtle,
        palette.accent,
        palette.accent_fg,
        palette.code_bg,
        palette.code_border,
        palette.rule,
        palette.selection,
        palette.match_bg,
        palette.match_current_bg,
        palette.scroller,
        palette.scroller_hover,
        palette.indent_guide,
        palette.tree_selected_bg,
        palette.tree_selected_border,
    ] {
        hash_color(&c, &mut h);
    }
    let full = h.finish();
    (full ^ (full >> 32)) as u32
}

fn hash_color<H: Hasher>(c: &Color, h: &mut H) {
    // Color isn't Hash; fold bytes manually.
    c.r.to_bits().hash(h);
    c.g.to_bits().hash(h);
    c.b.to_bits().hash(h);
    c.a.to_bits().hash(h);
}

fn color_to_hex(c: Color) -> String {
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", r, g, b)
}

/// Flatten an sRGB overlay onto its opaque backdrop before encoding RGB.
/// Mermaid derives other theme colors from these hex values, so preserving
/// the visible blend is more portable than passing alpha through its themes.
fn color_over(c: Color, backdrop: Color) -> Color {
    let alpha = c.a.clamp(0.0, 1.0);
    Color::from_rgb(
        c.r * alpha + backdrop.r * (1.0 - alpha),
        c.g * alpha + backdrop.g * (1.0 - alpha),
        c.b * alpha + backdrop.b * (1.0 - alpha),
    )
}

/// Build the mermaid `%%{init}%%` directive that carries our palette.
///
/// Spec maps:
///   background         <- palette.bg
///   primaryColor       <- palette.surface
///   primaryTextColor   <- palette.fg          (Palette has `fg`, not `text`)
///   primaryBorderColor <- palette.code_border (closest analogue to `border`)
///   lineColor          <- palette.muted
///   secondaryColor     <- palette.surface_alt
///   tertiaryColor      <- palette.accent
///   fontFamily         <- caller-supplied font family
fn mermaid_init_block(palette: &Palette, font_family: &str) -> String {
    // Node strokes and labels sit over the node fill, while fills and edges
    // sit over the document background. Do not turn a faint white/black
    // hairline into an opaque white/black stroke by discarding its alpha.
    let surface = color_over(palette.surface, palette.bg);
    format!(
        "%%{{init: {{ 'theme': 'base', 'themeVariables': {{ \
         'background': '{bg}', \
         'primaryColor': '{primary}', \
         'primaryTextColor': '{text}', \
         'primaryBorderColor': '{border}', \
         'lineColor': '{line}', \
         'secondaryColor': '{secondary}', \
         'tertiaryColor': '{tertiary}', \
         'fontFamily': '{font}' \
         }} }}}}%%\n",
        bg = color_to_hex(palette.bg),
        primary = color_to_hex(surface),
        text = color_to_hex(color_over(palette.fg, surface)),
        border = color_to_hex(color_over(palette.code_border, surface)),
        line = color_to_hex(color_over(palette.muted, palette.bg)),
        secondary = color_to_hex(color_over(palette.surface_alt, palette.bg)),
        tertiary = color_to_hex(color_over(palette.accent, palette.bg)),
        font = font_family,
    )
}

/// True if `source` already opens with a `%%{init` directive — caller wins.
pub(crate) fn has_user_init(source: &str) -> bool {
    source.trim_start().starts_with("%%{init")
}

/// Build the DOT preamble that injects our palette as default graph/node/edge
/// attributes. Inserted immediately after the user's opening `{`.
fn dot_preamble(palette: &Palette, font_family: &str) -> String {
    format!(
        "  graph [bgcolor=\"transparent\" fontname=\"{font}\"];\n  \
         node  [fontcolor=\"{text}\" color=\"{border}\" fillcolor=\"{fill}\" fontname=\"{font}\"];\n  \
         edge  [color=\"{edge}\" fontname=\"{font}\"];\n",
        font = font_family,
        text = color_to_hex(palette.fg),
        border = color_to_hex(palette.code_border),
        fill = color_to_hex(palette.surface),
        edge = color_to_hex(palette.muted),
    )
}

/// Insert `preamble` immediately after the first `{` in `source`. If no `{`
/// is found, returns `source` unchanged (the parser will error out anyway,
/// and we don't want to mangle malformed input).
fn inject_dot_preamble(source: &str, preamble: &str) -> String {
    if let Some(idx) = source.find('{') {
        let (head, tail) = source.split_at(idx + 1);
        let mut out = String::with_capacity(source.len() + preamble.len() + 1);
        out.push_str(head);
        out.push('\n');
        out.push_str(preamble);
        out.push_str(tail);
        out
    } else {
        source.to_string()
    }
}

/// Async wrapper around [`render_blocking`] for `iced::Task::perform`. Owns
/// its inputs and offloads to `tokio::task::spawn_blocking`, so the blocking
/// renderer never stalls the runtime executor.
///
/// After producing the SVG string, this also rasterizes it to RGBA on the
/// same blocking thread so the UI never re-parses SVG at draw time. A global
/// [`RENDER_LIMIT`] semaphore caps how many of these run concurrently.
/// `simplified` is the one that the result's [`theme_id`] was made with.
pub async fn render_blocking_async(
    kind: DiagramKind,
    source: String,
    palette: Palette,
    font_family: String,
    simplified: bool,
) -> Result<RenderOutput, String> {
    // Acquire a permit before spawning the blocking job. The permit drops at
    // the end of this future, which is also after the blocking task has been
    // awaited — so the cap really gates blocking-pool occupancy.
    let _permit = RENDER_LIMIT
        .acquire()
        .await
        .map_err(|_| "render limit closed".to_string())?;
    tokio::task::spawn_blocking(move || -> Result<RenderOutput, String> {
        let svg_string = render_blocking(kind, &source, &palette, &font_family)?;
        let svg_bytes = svg_string.into_bytes();
        let (rgba, w, h) = rasterize_for_inline(&svg_bytes, drawing_fonts(simplified))?;
        Ok(RenderOutput {
            svg: svg_bytes,
            rgba,
            w,
            h,
        })
    })
    .await
    .unwrap_or_else(|_| Err("render task panicked".to_string()))
}

/// The largest side of a sharper raster made for the zoomed viewer.
pub const ZOOM_RASTER_MAX_DIM: u32 = 8192;
/// The most bytes one sharper zoom raster may hold (also limited by what
/// is left of the diagram cache's byte budget).
pub const ZOOM_RASTER_MAX_BYTES: usize = 64 * 1024 * 1024;

/// The size of a sharper raster for a diagram whose inline raster is
/// `base` pixels, when the viewer wants `tier` raster pixels per base
/// pixel. Capped at [`ZOOM_RASTER_MAX_DIM`] a side and `budget_bytes` of
/// RGBA. `None` when it would be no sharper than `base`.
pub fn zoom_raster_size(base: (u32, u32), tier: u32, budget_bytes: usize) -> Option<(u32, u32)> {
    let (bw, bh) = (base.0 as f64, base.1 as f64);
    if bw < 1.0 || bh < 1.0 || tier <= 1 {
        return None;
    }
    let max_dim = f64::from(ZOOM_RASTER_MAX_DIM);
    let by_bytes = (budget_bytes as f64 / (4.0 * bw * bh)).sqrt();
    let factor = f64::from(tier)
        .min(max_dim / bw)
        .min(max_dim / bh)
        .min(by_bytes);
    let (w, h) = ((bw * factor).floor(), (bh * factor).floor());
    // Less than 5% wider is not worth a raster.
    if w <= bw * 1.05 {
        return None;
    }
    Some((w as u32, h as u32))
}

/// Rasterize a diagram's SVG `width` pixels wide for the zoomed viewer,
/// off the UI thread and under the same concurrency cap as diagram renders.
pub async fn rasterize_zoom(svg: Arc<Vec<u8>>, width: u32) -> Result<image::Handle, String> {
    let _permit = RENDER_LIMIT
        .acquire()
        .await
        .map_err(|_| "render limit closed".to_string())?;
    tokio::task::spawn_blocking(move || {
        let (rgba, w, h) = rasterize_scaled(
            &svg,
            drawing_fonts(crate::fonts::simplified_shapes()),
            |_| width as f32,
        )?;
        Ok(image::Handle::from_rgba(w, h, rgba))
    })
    .await
    .unwrap_or_else(|_| Err("zoom raster task panicked".to_string()))
}

/// Rasterize a diagram SVG to RGBA at a size suitable for the inline view.
///
/// The rasterization target is `min(viewbox_width * 2.0, 1600.0)` px wide,
/// preserving aspect. This gives a crisp display up to ~800px wide UI
/// without ballooning memory on absurdly wide diagrams.
fn rasterize_for_inline(
    svg_bytes: &[u8],
    fonts: Arc<Database>,
) -> Result<(Vec<u8>, u32, u32), String> {
    const MAX_WIDTH: f32 = 1600.0;
    rasterize_scaled(svg_bytes, fonts, |w| (w * RASTER_SCALE).min(MAX_WIDTH))
}

/// Rasterize an SVG `target(intrinsic width)` pixels wide, keeping its
/// aspect.
fn rasterize_scaled(
    svg_bytes: &[u8],
    fonts: Arc<Database>,
    target: impl FnOnce(f32) -> f32,
) -> Result<(Vec<u8>, u32, u32), String> {
    use resvg::tiny_skia;
    use resvg::usvg;

    let mut opt = usvg::Options::default();
    opt.fontdb = fonts;
    let tree = usvg::Tree::from_data(svg_bytes, &opt).map_err(|e| e.to_string())?;
    let sz = tree.size();
    let (w, h) = (sz.width(), sz.height());
    if w <= 0.0 || h <= 0.0 {
        return Err("svg has zero size".into());
    }
    let target = target(w);
    let scale = (target / w).max(0.01);
    let pw = (w * scale).round().max(1.0) as u32;
    let ph = (h * scale).round().max(1.0) as u32;
    let mut pixmap = tiny_skia::Pixmap::new(pw, ph).ok_or("pixmap alloc failed")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Ok((pixmap.take(), pw, ph))
}

/// The fonts that drawings are painted with, for other SVGs that rmdv
/// rasterizes. The first call scans the system's fonts: not on the UI thread.
pub(crate) fn drawing_fonts(simplified: bool) -> Arc<Database> {
    if simplified {
        SIMPLIFIED_FONTDB.clone()
    } else {
        TRADITIONAL_FONTDB.clone()
    }
}

/// The renderers recurse into brackets; deeper than this they would run out of
/// stack, which no `catch_unwind` can stop.
const MAX_SOURCE_NESTING: usize = 100;

/// How deep `source` nests its brackets at most.
fn nesting(source: &str) -> usize {
    let (mut depth, mut deepest) = (0usize, 0);
    for byte in source.bytes() {
        match byte {
            b'{' | b'[' | b'(' => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            b'}' | b']' | b')' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    deepest
}

/// Blocking renderer. Wraps the inner work in `catch_unwind` so a panic in a
/// third-party crate doesn't take down the UI thread.
pub fn render_blocking(
    kind: DiagramKind,
    source: &str,
    palette: &Palette,
    font_family: &str,
) -> Result<String, String> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err("diagram too large".to_string());
    }

    if nesting(source) > MAX_SOURCE_NESTING {
        return Err("diagram nested too deeply".to_string());
    }

    // Clone inputs we need inside the unwind boundary.
    let source = source.to_string();
    let palette = *palette;
    let font_family = font_family.to_string();

    let result = std::panic::catch_unwind(move || -> Result<String, String> {
        match kind {
            DiagramKind::Mermaid => render_mermaid(&source, &palette, &font_family),
            DiagramKind::Dot => render_dot(&source, &palette, &font_family),
            DiagramKind::Math => render_math(&source, &palette),
        }
    });

    let svg = match result {
        Ok(Ok(svg)) => svg,
        Ok(Err(msg)) => return Err(msg),
        Err(_) => return Err("internal renderer error".to_string()),
    };

    if svg.len() > MAX_SVG_BYTES {
        return Err("rendered diagram too large".to_string());
    }

    Ok(svg)
}

fn render_mermaid(source: &str, palette: &Palette, font_family: &str) -> Result<String, String> {
    let prepared = if has_user_init(source) {
        source.to_string()
    } else {
        let (front, body) = source.split_at(mermaid_front_matter(source));
        let mut s = front.trim_start().to_string();
        s.push_str(&mermaid_init_block(palette, font_family));
        s.push_str(body);
        s
    };

    // The default output may contain HTML labels, which resvg cannot paint.
    // Ask Merman to lower them to SVG text before using our existing raster path.
    let request = merman::SvgRequest {
        pipeline: Some(merman::svg::SvgPipeline::resvg_safe()),
        ..Default::default()
    };
    let control = merman::OperationControl::new().with_deadline(std::time::Duration::from_secs(10));
    let output = merman::Renderer::new()
        .render(merman::RenderRequest::svg(&prepared, control, request))
        .map_err(|e| e.to_string())?;
    match output {
        merman::RenderOutput::Svg(Some(svg)) => Ok(svg.svg().to_owned()),
        _ => Err("no Mermaid diagram detected".to_string()),
    }
}

fn render_dot(source: &str, palette: &Palette, font_family: &str) -> Result<String, String> {
    let preamble = dot_preamble(palette, font_family);
    let prepared = inject_dot_preamble(source, &preamble);

    use layout::backends::svg::SVGWriter;
    use layout::gv::{DotParser, GraphBuilder};

    let mut parser = DotParser::new(&prepared);
    let graph = parser.process().map_err(|e| e.to_string())?;

    let mut builder = GraphBuilder::new();
    builder.visit_graph(&graph);
    let mut vg = builder.get();

    let mut svg = SVGWriter::new();
    vg.do_it(false, false, false, &mut svg);
    Ok(svg.finalize())
}

/// Render `$$…$$` display math to SVG via `iced_math`. Glyphs are filled with
/// the theme foreground so block math matches body-text color; the SVG is then
/// rasterized through the same resvg path as other diagrams (iced_math emits
/// pure `<path>`/`<rect>` — no fonts needed at raster time).
/// Display-math glyph size in px. Tuned against the 15.5px body text so the
/// fraction body reads at roughly body weight rather than dominating the
/// column (see the 15.5/16/17/18 comparison — 16 matched best).
const MATH_DISPLAY_PX: f32 = 18.0;

fn render_math(source: &str, palette: &Palette) -> Result<String, String> {
    let fill = iced_math::Color::rgb(
        (palette.fg.r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (palette.fg.g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (palette.fg.b.clamp(0.0, 1.0) * 255.0).round() as u8,
    );
    let render = |tex: &str| {
        let bytes = iced_math::MathRenderer::new()
            .font_size(MATH_DISPLAY_PX)
            .display_style(true)
            .color(fill)
            .to_svg(tex)
            .map_err(|e| e.to_string())?;
        String::from_utf8(bytes).map_err(|e| e.to_string())
    };
    let mut math = crate::tex_compat::prepare(source);
    let svg = loop {
        match render(&math.tex) {
            Ok(svg) => break svg,
            // One more character the math font lacks: it goes in as text.
            Err(e) => match missing_glyph(&e) {
                Some(c) if math.stand_in(c) => {}
                _ => return Err(e),
            },
        }
    };
    Ok(math.finish(svg, |glyph| {
        crate::tex_compat::outline_of(glyph, MATH_DISPLAY_PX, |tex| render(tex).ok())
    }))
}

/// The character in `iced_math`'s "no glyph for '中' (U+4E2D)".
fn missing_glyph(error: &str) -> Option<char> {
    let hex = error.split_once("no glyph for")?.1.split_once("(U+")?.1;
    char::from_u32(u32::from_str_radix(hex.split(')').next()?, 16).ok()?)
}

/// Bytes of the YAML front matter (`---` … `---`) a Mermaid source opens
/// with. Mermaid reads it only at the very start.
fn mermaid_front_matter(source: &str) -> usize {
    let lead = source.len() - source.trim_start().len();
    let mut at = lead;
    for (n, line) in source[lead..].split_inclusive('\n').enumerate() {
        let fence = line.trim_end() == "---";
        if n == 0 && !fence {
            return 0;
        }
        at += line.len();
        if n > 0 && fence {
            return at;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Palette;

    fn palette() -> Palette {
        Palette::ONE_DARK
    }

    #[test]
    fn theme_colors_composite_alpha_before_rgb_encoding() {
        let white = Color::WHITE;
        assert_eq!(
            color_to_hex(color_over(Color::from_rgba(0.0, 0.0, 0.0, 0.0), white)),
            "#ffffff"
        );
        assert_eq!(
            color_to_hex(color_over(Color::from_rgba(0.0, 0.0, 0.0, 0.5), white)),
            "#808080"
        );
        assert_eq!(color_to_hex(color_over(Color::BLACK, white)), "#000000");
    }

    #[test]
    fn zoom_raster_size_scales_by_tier_within_the_caps() {
        let big = usize::MAX;
        // Tier 1 is the inline raster itself: nothing sharper to make.
        assert_eq!(zoom_raster_size((800, 400), 1, big), None);
        assert_eq!(zoom_raster_size((800, 400), 0, big), None);
        assert_eq!(zoom_raster_size((800, 400), 2, big), Some((1600, 800)));
        assert_eq!(zoom_raster_size((800, 400), 4, big), Some((3200, 1600)));
        // A side never passes the dimension cap; the aspect holds.
        assert_eq!(zoom_raster_size((1600, 400), 16, big), Some((8192, 2048)));
        // The byte budget caps the pixel count: 4 bytes a pixel.
        let (w, h) = zoom_raster_size((800, 400), 8, 4 * 1600 * 800).unwrap();
        assert!(w <= 1600 && h <= 800 && w > 800, "{w}x{h}");
        assert!((w as usize) * (h as usize) * 4 <= 4 * 1600 * 800);
        // No room left in the budget: keep the inline raster.
        assert_eq!(zoom_raster_size((800, 400), 8, 4 * 800 * 400), None);
        assert_eq!(zoom_raster_size((800, 400), 8, 0), None);
        assert_eq!(zoom_raster_size((0, 400), 8, big), None);
    }

    #[test]
    fn zoom_raster_is_made_at_the_requested_width() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"><rect width="100" height="50" fill="red"/></svg>"#;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let handle = runtime
            .block_on(rasterize_zoom(Arc::new(svg.as_bytes().to_vec()), 640))
            .expect("raster");
        match handle {
            image::Handle::Rgba { width, height, .. } => assert_eq!((width, height), (640, 320)),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn init_skipped_when_user_provides_it() {
        assert!(has_user_init(
            "%%{init: { 'theme': 'dark' }}%%\ngraph LR\nA-->B"
        ));
        assert!(!has_user_init("graph LR\nA-->B"));
    }

    #[test]
    fn math_renders_all_constructs_to_rasterizable_svg() {
        // Each goes through the full render_blocking + rasterize path the app
        // uses, proving fractions/matrices/\mathbb/\binom/sums all produce a
        // non-empty pixmap rather than an error or zero-size SVG.
        for src in [
            r"\frac{-b \pm \sqrt{b^2 - 4ac}}{2a}",
            r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}",
            r"\mathbb{E}[X] \in \mathbb{R}^n \quad \binom{n}{k}",
            r"\sum_{i=1}^{n} i = \frac{n(n+1)}{2}",
        ] {
            let svg = render_blocking(DiagramKind::Math, src, &palette(), "")
                .unwrap_or_else(|e| panic!("render failed for {src:?}: {e}"));
            assert!(svg.contains("<path"), "no glyph paths for {src:?}");
            let (rgba, w, h) = rasterize_for_inline(svg.as_bytes(), drawing_fonts(false))
                .unwrap_or_else(|e| panic!("raster failed for {src:?}: {e}"));
            assert!(
                w > 0 && h > 0 && !rgba.is_empty(),
                "empty raster for {src:?}"
            );
        }
    }

    #[test]
    fn chinese_in_display_math_is_drawn_without_system_fonts() {
        let ink = |tex: &str| {
            let svg = render_math(tex, &Palette::ONE_LIGHT).unwrap();
            let map = raster_without_system_fonts(&svg);
            map.pixels().iter().filter(|p| p.alpha() > 0).count()
        };
        assert!(ink(r"\text{面積} = x") > ink("= x") * 2);
    }

    /// `svg` painted when the system has no fonts at all.
    fn raster_without_system_fonts(svg: &str) -> resvg::tiny_skia::Pixmap {
        let opt = resvg::usvg::Options {
            fontdb: Arc::new(with_bundled_fonts(&Database::new(), false)),
            ..Default::default()
        };
        let tree = resvg::usvg::Tree::from_data(svg.as_bytes(), &opt).unwrap();
        let size = tree.size().to_int_size();
        let mut map = resvg::tiny_skia::Pixmap::new(size.width(), size.height()).unwrap();
        resvg::render(&tree, Default::default(), &mut map.as_mut());
        map
    }

    #[test]
    fn diagram_labels_are_drawn_without_system_fonts() {
        for (kind, source, family) in [
            (
                DiagramKind::Dot,
                "digraph { A [label=\"First step\"]; A -> B [label=\"then\"] }",
                "JetBrains Mono",
            ),
            (
                DiagramKind::Mermaid,
                "flowchart LR\n  A[First step] -->|then| B[Second]",
                "JetBrains Mono",
            ),
            // A family no one has: the last resort is serif.
            (
                DiagramKind::Mermaid,
                "flowchart LR\n  A[First step] -->|then| B[Second]",
                "No Such Family",
            ),
        ] {
            let svg = render_blocking(kind, source, &Palette::ONE_LIGHT, family).unwrap();
            // The same drawing with its labels left out.
            let mut bare = svg.clone();
            while let Some(start) = bare.find("<text") {
                let end = start + bare[start..].find("</text>").unwrap() + "</text>".len();
                bare.replace_range(start..end, "");
            }
            assert_ne!(svg, bare, "{family}: the drawing holds labels");
            assert_ne!(
                raster_without_system_fonts(&svg),
                raster_without_system_fonts(&bare),
                "{family}: labels are painted"
            );
        }
    }

    /// Issue #177: the setting decides, not the order of the system's fonts.
    #[test]
    fn hanzi_in_drawings_take_the_chosen_shapes() {
        let svg = |text: &str| {
            format!(
                "<svg xmlns='http://www.w3.org/2000/svg' width='80' height='40'>\
                 <text x='4' y='30' font-family='JetBrains Mono' font-size='24'>{text}</text></svg>"
            )
        };
        let paint = |text: &str, db: Arc<Database>| {
            rasterize_scaled(svg(text).as_bytes(), db, |w| w).unwrap().0
        };
        // A system whose only font with hanzi is the Traditional one.
        let mut system = Database::new();
        system.load_font_source(Source::Binary(Arc::new(crate::fonts::DRAWING[0])));
        let traditional = Arc::new(with_bundled_fonts(&system, false));
        let simplified = Arc::new(with_bundled_fonts(&system, true));
        assert_ne!(
            paint("芯片", traditional.clone()),
            paint("芯片", simplified.clone())
        );
        assert_eq!(paint("abc", traditional), paint("abc", simplified));
        assert_ne!(
            paint("芯片", drawing_fonts(false)),
            paint("芯片", drawing_fonts(true))
        );
    }

    #[test]
    fn generic_families_always_name_a_face_that_is_there() {
        let db = with_bundled_fonts(&Database::new(), false);
        for family in [Family::Serif, Family::SansSerif, Family::Monospace] {
            let found = db.query(&Query {
                families: &[family],
                ..Query::default()
            });
            assert!(found.is_some(), "{family:?}");
        }
    }

    #[test]
    fn mermaid_front_matter_stays_first() {
        let len = |s: &str| mermaid_front_matter(s);
        assert_eq!(len("---\ntitle: T\n---\ngraph TD; A-->B"), 17);
        assert_eq!(len("graph TD\nA --- B\n---\n"), 0);
        assert_eq!(len("---\nnever closed\n"), 0);
        let svg = render_mermaid(
            "---\ntitle: Flow\n---\ngraph TD; A-->B",
            &Palette::ONE_LIGHT,
            "Inter",
        );
        assert!(svg.is_ok(), "{svg:?}");
    }

    #[test]
    fn math_glyph_fill_follows_palette_fg() {
        let svg = render_blocking(DiagramKind::Math, "x", &Palette::ONE_LIGHT, "").unwrap();
        let fg = Palette::ONE_LIGHT.fg;
        let hex = color_to_hex(fg);
        assert!(svg.contains(&hex), "expected fill {hex} in svg, got: {svg}");
    }

    #[test]
    fn dot_preamble_inserted_after_brace() {
        let injected = inject_dot_preamble("digraph G { a -> b }", "PREAMBLE\n");
        assert!(injected.starts_with("digraph G {"));
        assert!(injected.contains("PREAMBLE"));
        // Preamble appears before the edge.
        let pre = injected.find("PREAMBLE").unwrap();
        let edge = injected.find("a -> b").unwrap();
        assert!(pre < edge);
    }

    #[test]
    fn theme_id_changes_with_palette() {
        let a = theme_id(&Palette::ONE_DARK, false);
        let b = theme_id(&Palette::ONE_LIGHT, false);
        assert_ne!(a, b);
        assert_ne!(a, theme_id(&Palette::ONE_DARK, true));
    }

    #[test]
    fn cache_basic() {
        let mut cache = DiagramCache::new(2);
        cache.put((1, 0), DiagramState::Pending);
        cache.put((2, 0), DiagramState::Err("boom".into()));
        assert_eq!(cache.len(), 2);
        assert!(matches!(cache.get(&(1, 0)), Some(DiagramState::Pending)));
    }

    fn ready_state(pixel_bytes: usize) -> DiagramState {
        let px = pixel_bytes / 4;
        DiagramState::Ready {
            inline: image::Handle::from_rgba(px as u32, 1, vec![0u8; pixel_bytes]),
            source_bytes: Arc::new(Vec::new()),
            device_w: px as u32,
        }
    }

    #[test]
    fn cache_tracks_byte_cost() {
        let mut cache = DiagramCache::with_byte_budget(8, 1024);
        cache.put((1, 0), ready_state(400));
        cache.put((2, 0), ready_state(400));
        assert_eq!(cache.cost_bytes(), 800);
        // Replacing a key swaps its cost instead of double-counting.
        cache.put((1, 0), ready_state(200));
        assert_eq!(cache.cost_bytes(), 600);
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn cache_remove_tracks_byte_cost() {
        let mut cache = DiagramCache::with_byte_budget(8, usize::MAX);
        cache.put((1, 0), ready_state(400));
        cache.put((2, 0), ready_state(200));
        assert_eq!(cache.cost_bytes(), 600);
        assert!(cache.remove(&(1, 0)).is_some());
        assert_eq!(cache.cost_bytes(), 200);
        assert!(cache.remove(&(1, 0)).is_none());
        assert_eq!(cache.cost_bytes(), 200);
    }

    #[test]
    fn cache_evicts_lru_when_over_byte_budget() {
        let mut cache = DiagramCache::with_byte_budget(8, 1000);
        cache.put((1, 0), ready_state(400));
        cache.put((2, 0), ready_state(400));
        // Third insert exceeds the budget: (1,0) is least recently used, drops.
        cache.put((3, 0), ready_state(400));
        assert!(cache.peek(&(1, 0)).is_none());
        assert!(cache.peek(&(2, 0)).is_some());
        assert!(cache.peek(&(3, 0)).is_some());
        assert_eq!(cache.cost_bytes(), 800);
    }

    #[test]
    fn cache_never_evicts_just_inserted_entry() {
        // Single oversized entry stays even though it busts the budget.
        let mut cache = DiagramCache::with_byte_budget(8, 100);
        cache.put((1, 0), ready_state(4000));
        assert!(cache.peek(&(1, 0)).is_some());
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn cache_budget_eviction_spares_pending_sentinels() {
        let mut cache = DiagramCache::with_byte_budget(8, 1000);
        cache.put((1, 0), DiagramState::Pending);
        // Busts the budget with the Pending entry at the LRU end: the loop
        // must stop rather than orphan the in-flight render.
        cache.put((2, 0), ready_state(2000));
        assert!(cache.peek(&(1, 0)).is_some(), "in-flight Pending survives");
        assert!(cache.peek(&(2, 0)).is_some());
    }

    #[test]
    fn cache_count_cap_eviction_keeps_byte_tracking_exact() {
        let mut cache = DiagramCache::with_byte_budget(2, usize::MAX);
        cache.put((1, 0), ready_state(400));
        cache.put((2, 0), ready_state(400));
        cache.put((3, 0), ready_state(400)); // count cap evicts (1,0)
        assert_eq!(cache.len(), 2);
        assert_eq!(cache.cost_bytes(), 800);
    }

    #[test]
    fn oversized_source_rejected() {
        let big = "x".repeat(MAX_SOURCE_BYTES + 1);
        let err = render_blocking(DiagramKind::Mermaid, &big, &palette(), "system-ui").unwrap_err();
        assert!(err.contains("too large"), "got: {err}");
    }
}
