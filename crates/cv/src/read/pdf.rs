//! PDF: glyphs at positions, put back together as lines of text.

use super::direction;
use super::docx::is_portrait;
use super::guard::{Budget, Deadline};
use super::{CvError, MAX_PAGES};
use crate::model::CvLayout;
use flate2::{Decompress, FlushDecompress, Status};
use hayro_cmap::BfString;
use hayro_interpret::font::{Glyph, GlyphRun};
use hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, TransformExt, interpret_page,
};
use hayro_syntax::content::TypedIter;
use hayro_syntax::content::ops::TypedInstruction;
use hayro_syntax::object::dict::keys::{BBOX, CONTENTS};
use hayro_syntax::object::{Array, Object, Stream};
use hayro_syntax::page::Page;
use hayro_syntax::{DecryptionError, Filter, LoadPdfError, Pdf};
use kurbo::{Affine, BezPath, Point, Rect, Shape, Vec2};

/// Most that one stream, and all streams together, may unpack to.
const MAX_STREAM_BYTES: usize = 64 * 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 256 * 1024 * 1024;
/// Most that the drawing program of one page, or of one form on it, may unpack to. The PDF reader
/// keeps what it unpacks of each form while it draws the forms inside. A page of a CV has a few
/// hundred thousand bytes.
const MAX_PROGRAM_BYTES: usize = 4 * 1024 * 1024;
/// Most for the programs of all forms together.
const MAX_FORM_BYTES: usize = 32 * 1024 * 1024;
/// Most text that one instruction may show. The PDF reader makes a glyph of each byte, at about a
/// hundred bytes each, before it hands over the first one. A line has a few hundred.
const MAX_SHOWN_AT_ONCE: usize = 20_000;
/// Most text in a program after it starts to use letters as a stencil, since the PDF reader keeps
/// their outlines.
const MAX_STENCIL_TEXT: usize = 20_000;
/// More layers of packing than this are only there to hide something.
const MAX_LAYERS: usize = 20;
/// Filters that are far rarer than deflate today, and can unpack to many times their size.
const OLD_FILTERS: &[&[u8]] = &[b"LZWDecode", b"LZW", b"RunLengthDecode", b"RL"];
/// Those too long to turn up in packed data by chance, as `RL` does in one large file in a hundred.
const LONG_OLD_FILTERS: &[&[u8]] = &[b"LZWDecode", b"LZW", b"RunLengthDecode"];
/// More glyphs than this on all pages is not a CV.
const MAX_GLYPHS: usize = 600_000;

pub(super) fn read(bytes: Vec<u8>, deadline: &Deadline) -> Result<(String, CvLayout), CvError> {
    // The PDF reader unpacks streams without a limit, so their sizes are checked first.
    // Streams in a protected file cannot be checked, which is one more reason to refuse it.
    if has_name(&bytes, &[b"Encrypt"]) {
        return Err(CvError::Protected);
    }
    check_streams(&bytes, deadline)?;
    let pdf = Pdf::new(bytes).map_err(|error| match error {
        LoadPdfError::Decryption(
            DecryptionError::PasswordProtected | DecryptionError::UnsupportedAlgorithm,
        ) => CvError::Protected,
        _ => CvError::Damaged,
    })?;
    let mut stencils = check_objects(&pdf, deadline)?;
    let count = pdf.pages().len();
    if count > MAX_PAGES {
        return Err(CvError::TooManyPages(count));
    }

    let cache = InterpreterCache::new();
    let mut layout = CvLayout {
        pages: u32::try_from(count).ok(),
        ..CvLayout::default()
    };
    // TeX splits words at line ends. In most other files a hyphen there belongs to the word.
    let programs = pdf.metadata();
    let splits_words = [&programs.producer, &programs.creator]
        .into_iter()
        .flatten()
        .any(|program| is_tex(program));
    let mut text = String::new();
    let mut glyphs_left = MAX_GLYPHS;
    let mut shown = Budget::new(MAX_TOTAL_BYTES);
    for (index, page) in pdf.pages().iter().enumerate() {
        check_contents(page, &mut shown, deadline)?;
        stencils.add(&check_program(page.typed_operations(), deadline)?, true)?;
        let (width, height) = page.render_dimensions();
        let (width, height) = (f64::from(width), f64::from(height));
        let mut context = Context::new(
            page.initial_transform(true).to_kurbo(),
            Rect::new(0.0, 0.0, width, height),
            &cache,
            page.xref(),
            InterpreterSettings::default(),
        );
        let mut collector = Collector {
            deadline: *deadline,
            glyphs_left,
            glyphs: Vec::new(),
            pictures: Vec::new(),
            dots: Vec::new(),
            unreadable: 0,
        };
        interpret_page(page, &mut context, &mut collector);
        glyphs_left = collector.glyphs_left;

        let rows = rows(collector.glyphs, deadline)?;
        let gutter = gutter(&rows, width, deadline)?;
        layout.columns |= gutter.is_some();
        layout.unreadable_characters += collector.unreadable;
        let mut texts = Vec::new();
        for mut block in blocks(rows, gutter) {
            mark_bullets(&mut block, &collector.dots, deadline)?;
            // Short lines alone do not show how wide the column is.
            let runs = || block.iter().flat_map(|row| &row.runs);
            let edges = match gutter {
                Some(gutter) if runs().all(|run| run.end <= gutter) => (gutter * 0.3, gutter * 0.9),
                Some(gutter) if runs().all(|run| run.start >= gutter) => {
                    (gutter + (width - gutter) * 0.2, width * 0.8)
                }
                _ => (width * 0.3, width * 0.7),
            };
            texts.push(to_text(&block, edges, splits_words));
        }
        let page_text = texts.join("\n\n");
        let letters = page_text.chars().filter(|c| c.is_alphanumeric()).count();
        let covered: f64 = collector.pictures.iter().map(Rect::area).sum();
        if covered > width * height * 0.4 && letters < 300 {
            layout.picture_pages += 1;
        }
        if index == 0 {
            layout.portrait = collector.pictures.iter().any(|picture| {
                picture.y0 < height * 0.45 && is_portrait(picture.width(), picture.height())
            });
        }
        text.push_str(&page_text);
        text.push_str("\n\n");
    }
    Ok((text, layout))
}

/// True when a program of the TeX family is named, such as "pdfTeX-1.40.28" or "LaTeX with
/// hyperref". `XeLaTeX` leaves it to xdvipdfmx to write the file. iText is not one of them.
fn is_tex(program: &[u8]) -> bool {
    const NAMES: &[&str] = &[
        "dvipdfm",
        "dvipdfmx",
        "dvips",
        "eptex",
        "euptex",
        "latex",
        "luahbtex",
        "lualatex",
        "luametatex",
        "luatex",
        "miktex",
        "pdfetex",
        "pdflatex",
        "pdftex",
        "ptex",
        "tectonic",
        "tex",
        "uptex",
        "xdvipdfmx",
        "xelatex",
        "xetex",
    ];
    // Some names are in UTF-16, where every other byte is zero.
    let name: String = program
        .iter()
        .filter(|byte| **byte != 0)
        .map(|byte| char::from(byte.to_ascii_lowercase()))
        .collect();
    name.split(|c: char| !c.is_alphabetic())
        .any(|word| NAMES.contains(&word))
}

/// A space, as PDF has it.
fn is_space(byte: u8) -> bool {
    byte == 0 || byte.is_ascii_whitespace()
}

fn hex_digit(byte: u8) -> Option<u8> {
    char::from(byte)
        .to_digit(16)
        .and_then(|digit| u8::try_from(digit).ok())
}

/// True when one of these names is in the raw file, however it is spelled: `/L#5AW` is `/LZW`.
fn has_name(bytes: &[u8], names: &[&[u8]]) -> bool {
    let slashes = bytes.iter().enumerate().filter(|(_, byte)| **byte == b'/');
    slashes
        .map(|(at, _)| &bytes[at + 1..])
        .any(|written| names.iter().any(|name| is_name(written, name)))
}

fn is_name(mut written: &[u8], name: &[u8]) -> bool {
    for &letter in name {
        let escaped = match written {
            [b'#', high, low, ..] => hex_digit(*high).zip(hex_digit(*low)),
            _ => None,
        };
        let (read, length) = match (escaped, written) {
            (Some((high, low)), _) => (high << 4 | low, 3),
            (None, [byte, ..]) => (*byte, 1),
            (None, []) => return false,
        };
        if read != letter {
            return false;
        }
        written = &written[length..];
    }
    written
        .first()
        .is_none_or(|&byte| is_space(byte) || b"/<>[]%".contains(&byte))
}

/// Unpacks every stream in the raw file within one budget, and keeps nothing.
fn check_streams(bytes: &[u8], deadline: &Deadline) -> Result<(), CvError> {
    refuse_names(bytes, LONG_OLD_FILTERS)?;
    let mut budget = Budget::new(MAX_TOTAL_BYTES);
    let mut at = 0;
    let mut in_data = false;
    while let Some(found) = bytes[at..]
        .windows(6)
        .position(|window| window == b"stream")
    {
        let before = &bytes[at..at + found];
        at += found + 6;
        let is_end = before.ends_with(b"end");
        if !(in_data && is_end) {
            refuse_names(before, OLD_FILTERS)?;
        }
        in_data = !is_end;
        if is_end {
            continue;
        }
        deadline.check()?;
        let mut data = &bytes[at..];
        while let [b' ' | b'\t', rest @ ..] = data {
            data = rest;
        }
        let data = data
            .strip_prefix(b"\n")
            .or_else(|| data.strip_prefix(b"\r\n"))
            .or_else(|| data.strip_prefix(b"\r"))
            .unwrap_or(data);
        unpack(data, 0, &mut budget, deadline)?;
    }
    refuse_names(&bytes[at..], OLD_FILTERS)
}

const OLD_COMPRESSION: CvError = CvError::Unsupported("PDFs with this old kind of compression");

fn refuse_names(bytes: &[u8], names: &[&[u8]]) -> Result<(), CvError> {
    if has_name(bytes, names) {
        return Err(OLD_COMPRESSION);
    }
    Ok(())
}

/// What a drawing program does with text.
#[derive(Debug, Default, PartialEq, Eq)]
struct TextUse {
    /// Bytes shown before it says whether letters are a stencil.
    before: usize,
    /// It uses letters as a stencil, and bytes shown from then on.
    stencil: Option<usize>,
}

/// Reads a drawing program without drawing it, and refuses it when one instruction shows more text
/// than any line has.
fn check_program(mut program: TypedIter<'_>, deadline: &Deadline) -> Result<TextUse, CvError> {
    let mut text_use = TextUse::default();
    for count in 0_usize.. {
        if count.is_multiple_of(1024) {
            deadline.check()?;
        }
        let Some(instruction) = program.next() else {
            break;
        };
        let bytes = match instruction {
            TypedInstruction::ShowText(text) => text.0.as_bytes().len(),
            TypedInstruction::NextLineAndShowText(text) => text.0.as_bytes().len(),
            TypedInstruction::ShowTextWithParameters(text) => text.2.as_bytes().len(),
            TypedInstruction::ShowTexts(texts) => texts
                .0
                .iter::<Object<'_>>()
                .map(|object| match object {
                    Object::String(text) => text.as_bytes().len(),
                    _ => 0,
                })
                .sum(),
            TypedInstruction::TextRenderingMode(mode) => {
                if (4..=7).contains(&mode.0.as_i64()) {
                    text_use.stencil.get_or_insert(0);
                }
                0
            }
            _ => 0,
        };
        if bytes > MAX_SHOWN_AT_ONCE {
            return Err(CvError::TooLarge);
        }
        *text_use.stencil.as_mut().unwrap_or(&mut text_use.before) += bytes;
    }
    Ok(text_use)
}

/// Letters used as a stencil, over the whole file. A form goes on with the mode of the page or
/// form that draws it, so what it shows before it sets its own can be a stencil too.
#[derive(Debug, Default)]
struct Stencils {
    used: bool,
    most_in_form: usize,
}

impl Stencils {
    fn add(&mut self, text: &TextUse, is_page: bool) -> Result<(), CvError> {
        self.used |= text.stencil.is_some();
        if !is_page {
            self.most_in_form = self.most_in_form.max(text.before);
        }
        let most = self.most_in_form.max(text.stencil.unwrap_or(0));
        if self.used && most > MAX_STENCIL_TEXT {
            return Err(CvError::TooLarge);
        }
        Ok(())
    }
}

/// Looks at every stream as the PDF reader understands it, before any page is drawn: its filters,
/// and the size of the programs that pages can call.
fn check_objects(pdf: &Pdf, deadline: &Deadline) -> Result<Stencils, CvError> {
    let mut forms = Budget::new(MAX_FORM_BYTES);
    let mut stencils = Stencils::default();
    for object in pdf.objects() {
        deadline.check()?;
        let Object::Stream(stream) = object else {
            continue;
        };
        let is_old =
            |filter: &Filter| matches!(filter, Filter::LzwDecode | Filter::RunLengthDecode);
        if stream.filters().iter().any(is_old) {
            return Err(OLD_COMPRESSION);
        }
        // Whatever it calls itself, a form or a pattern has a box, and nothing else has.
        if stream.dict().contains_key(BBOX) {
            let program = stream.decoded_data().unwrap_or_default();
            if program.len() > MAX_PROGRAM_BYTES {
                return Err(CvError::TooLarge);
            }
            forms.spend(program.len())?;
            stencils.add(&check_program(TypedIter::new(&program), deadline)?, false)?;
        }
    }
    Ok(stencils)
}

/// Takes from the budget what `data` unpacks to, through as many layers as it has. Every way the
/// PDF reader knows is tried, since a broken file can name any filter, and the reader forgives
/// much: what `data` looks like proves nothing.
fn unpack(
    data: &[u8],
    layer: usize,
    budget: &mut Budget,
    deadline: &Deadline,
) -> Result<(), CvError> {
    let limit = budget.left().min(MAX_STREAM_BYTES);
    for unpacked in [
        inflate(data, limit, deadline)?,
        from_hex(data),
        from_85(data),
    ] {
        if unpacked.is_empty() {
            continue;
        }
        if layer == MAX_LAYERS {
            return Err(CvError::TooLarge);
        }
        budget.spend(unpacked.len())?;
        // Packed objects start with their numbers, and one of them can be the name of a filter.
        let first = unpacked.iter().find(|byte| !is_space(**byte));
        if first.is_some_and(|byte| byte.is_ascii_digit() || *byte == b'%') {
            refuse_names(&unpacked, OLD_FILTERS)?;
        }
        unpack(&unpacked, layer + 1, budget, deadline)?;
    }
    Ok(())
}

/// The unpacked bytes, as far as they go: a stream that breaks off is for the PDF reader to judge.
fn inflate(data: &[u8], limit: usize, deadline: &Deadline) -> Result<Vec<u8>, CvError> {
    // The PDF reader does without the two bytes in front, and reads what would be before the
    // start as zeros. So zeros go first here, as a block that is not packed.
    const ZEROS: usize = 32 * 1024;
    let data = match data {
        [first, second, rest @ ..]
            if first & 0x0F == 8
                && second & 0x20 == 0
                && (u16::from(*first) << 8 | u16::from(*second)).is_multiple_of(31) =>
        {
            rest
        }
        _ => data,
    };
    let mut before = vec![0x00, 0x00, 0x80, 0xFF, 0x7F];
    before.resize(before.len() + ZEROS, 0);
    let mut inflater = Decompress::new(false);
    let mut out = Vec::with_capacity(64 * 1024);
    if inflater
        .decompress_vec(&before, &mut out, FlushDecompress::None)
        .is_err()
    {
        return Err(CvError::Damaged);
    }
    out.clear();
    loop {
        deadline.check()?;
        let total = usize::try_from(inflater.total_in()).map_err(|_| CvError::TooLarge)?;
        let used = total - before.len();
        let length = out.len();
        out.reserve(64 * 1024);
        let status = inflater.decompress_vec(&data[used..], &mut out, FlushDecompress::None);
        if out.len() > limit {
            return Err(CvError::TooLarge);
        }
        let stuck = out.len() == length && inflater.total_in() == total as u64;
        if stuck || !matches!(status, Ok(Status::Ok)) {
            return Ok(out);
        }
    }
}

/// Decodes hexadecimal text, as far as it goes.
fn from_hex(data: &[u8]) -> Vec<u8> {
    let digits: Vec<u8> = data
        .iter()
        .filter(|byte| !is_space(**byte))
        .map_while(|byte| hex_digit(*byte))
        .collect();
    digits
        .chunks(2)
        .map(|pair| pair[0] << 4 | pair.get(1).copied().unwrap_or(0))
        .collect()
}

/// Decodes `ASCII85` text, as far as it goes.
fn from_85(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut group = Vec::with_capacity(5);
    for &byte in data.iter().filter(|byte| !is_space(**byte)) {
        match byte {
            b'!'..=b'u' => {
                group.push(byte - b'!');
                if group.len() == 5 {
                    end_group(&mut group, &mut out);
                }
            }
            b'z' => {
                end_group(&mut group, &mut out);
                out.extend([0; 4]);
            }
            _ => break,
        }
    }
    end_group(&mut group, &mut out);
    out
}

/// Five digits are four bytes. A shorter group at the end is one byte less than its digits.
fn end_group(group: &mut Vec<u8>, out: &mut Vec<u8>) {
    let length = group.len().saturating_sub(1);
    group.resize(5, 84);
    let value = group.iter().fold(0_u32, |value, &digit| {
        value.wrapping_mul(85).wrapping_add(u32::from(digit))
    });
    out.extend(&value.to_be_bytes()[..length]);
    group.clear();
}

/// Takes from the budget what a page shows. The PDF reader joins all of it and keeps it, and a
/// page can name one stream many times.
fn check_contents(
    page: &Page<'_>,
    budget: &mut Budget,
    deadline: &Deadline,
) -> Result<(), CvError> {
    let one = page.raw().get::<Stream<'_>>(CONTENTS);
    let many = page.raw().get::<Array<'_>>(CONTENTS);
    let many = many.iter().flat_map(Array::filter_iter::<Stream<'_>>);
    let mut of_page = Budget::new(MAX_PROGRAM_BYTES);
    for stream in one.into_iter().chain(many) {
        deadline.check()?;
        let length = stream.decoded_data().map_or(0, |data| data.len());
        of_page.spend(length)?;
        budget.spend(length)?;
    }
    Ok(())
}

/// A piece of text at a position, in points from the top left of the page.
struct Piece {
    text: String,
    start: f64,
    end: f64,
    baseline: f64,
    size: f64,
}

/// Collects what a page shows.
struct Collector {
    deadline: Deadline,
    glyphs_left: usize,
    glyphs: Vec<Piece>,
    pictures: Vec<Rect>,
    /// Centres of small round or square shapes, which may be drawn bullets.
    dots: Vec<Point>,
    unreadable: u32,
}

impl Collector {
    fn check(&self) {
        if let Err(error) = self.deadline.check() {
            Deadline::stop(error);
        }
    }
}

impl Device<'_> for Collector {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'_>, _: &DrawMode) {
        self.check();
        // A dot is a square, or a circle of 4 to 16 curves.
        if path.elements().len() <= 20 {
            let area = props.transform.transform_rect_bbox(path.bounding_box());
            let (width, height) = (area.width(), area.height());
            if (1.0..=8.0).contains(&width) && (width - height).abs() < width * 0.3 {
                self.dots.push(area.center());
            }
        }
    }

    fn push_clip_path(&mut self, _: &ClipPath) {
        self.check();
    }

    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'_>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
        self.check();
    }

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, '_>, props: DrawProps<'_>, _: &DrawMode) {
        self.check();
        for glyph in run.glyphs() {
            if self.glyphs_left == 0 {
                Deadline::stop(CvError::TooLarge);
            }
            self.glyphs_left -= 1;
            let place: Affine = props.transform * glyph.transform();
            let origin = place * Point::ZERO;
            let along = |vector: Vec2| {
                let [a, b, c, d, _, _] = place.as_coeffs();
                Vec2::new(a * vector.x + c * vector.y, b * vector.x + d * vector.y)
            };
            // Glyphs are drawn at a thousand units to the font size.
            let size = along(Vec2::new(0.0, 1000.0)).hypot();
            let advance = match &**glyph {
                Glyph::Outline(glyph) => glyph.advance_width(),
                Glyph::Type3(_) => None,
            };
            let width = advance.map_or(size * 0.5, |advance| {
                along(Vec2::new(f64::from(advance), 0.0)).x.abs()
            });
            let text = match glyph.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(text)) => text,
                None => {
                    self.unreadable = self.unreadable.saturating_add(1);
                    continue;
                }
            };
            if text.contains(char::REPLACEMENT_CHARACTER) {
                self.unreadable = self.unreadable.saturating_add(1);
                continue;
            }
            if origin.is_finite() && size.is_finite() && width.is_finite() && size > 0.5 {
                self.glyphs.push(Piece {
                    text,
                    start: origin.x,
                    end: origin.x + width,
                    baseline: origin.y,
                    size,
                });
            }
        }
    }

    fn draw_image(&mut self, _: Image<'_, '_>, props: ImageDrawProps<'_>) {
        self.check();
        let area = props
            .transform
            .transform_rect_bbox(Rect::new(0.0, 0.0, 1.0, 1.0));
        if area.is_finite() {
            self.pictures.push(area);
        }
    }

    fn pop_clip(&mut self) {}

    fn pop_transparency_group(&mut self) {}
}

/// Pieces on one baseline, left to right.
struct Row {
    baseline: f64,
    size: f64,
    /// A bullet was drawn as a shape before the text.
    bullet: bool,
    /// Read from the right, as Hebrew and Arabic are. The runs stay in their order on the page.
    right_to_left: bool,
    /// Runs of text with no wide gap inside.
    runs: Vec<Piece>,
}

/// Groups glyphs by baseline, and joins neighbours into runs with their spaces.
fn rows(mut glyphs: Vec<Piece>, deadline: &Deadline) -> Result<Vec<Row>, CvError> {
    glyphs.sort_by(|a, b| a.baseline.total_cmp(&b.baseline));
    let mut lines: Vec<Vec<Piece>> = Vec::new();
    for glyph in glyphs {
        match lines.last_mut() {
            Some(line)
                if line.last().is_some_and(|last| {
                    (glyph.baseline - last.baseline).abs() < glyph.size.min(last.size) * 0.35
                }) =>
            {
                line.push(glyph);
            }
            _ => lines.push(vec![glyph]),
        }
    }
    let pieces = lines.iter().flatten().map(|glyph| glyph.text.as_str());
    let (right, left) = direction::count(pieces);
    for line in &mut lines {
        line.sort_by(|a, b| a.start.total_cmp(&b.start));
    }
    join_raised(&mut lines, deadline)?;
    let from_right = left > right;
    Ok(lines
        .into_iter()
        .filter_map(|line| row(line, from_right))
        .collect())
}

/// A run while its glyphs are put together, from left to right.
struct Run {
    pieces: Vec<String>,
    /// The last glyph, and whether it was written as a raised digit.
    last: (Piece, bool),
    start: f64,
    end: f64,
}

impl Run {
    fn new(glyph: Piece) -> Self {
        Self {
            pieces: vec![glyph.text.clone()],
            start: glyph.start,
            end: glyph.end,
            last: (glyph, false),
        }
    }

    fn is_mark(&self) -> bool {
        self.pieces.len() <= 2 && is_mark(&self.pieces.concat())
    }

    fn push(&mut self, glyph: Piece) {
        let gap = glyph.start - self.end;
        if gap > glyph.size * 0.17 {
            self.pieces.push(" ".to_owned());
        }
        // "2019" with a note 1 is not the number 20191, and 10 to the 5th is not 105.
        let (last, was_raised) = &self.last;
        let is_digit = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
        let goes_on = *was_raised && (glyph.baseline - last.baseline).abs() < last.size * 0.1;
        let starts = is_digit(&last.text)
            && glyph.size < last.size * SMALLER
            && last.baseline - glyph.baseline > last.size * 0.15;
        let raised = is_digit(&glyph.text) && gap <= glyph.size * 0.17 && (goes_on || starts);
        self.pieces.push(if raised {
            glyph.text.chars().map(raised_digit).collect()
        } else {
            glyph.text.clone()
        });
        self.end = self.end.max(glyph.end);
        self.last = (glyph, raised);
    }
}

const fn raised_digit(c: char) -> char {
    match c {
        '0' => '\u{2070}',
        '1' => '\u{b9}',
        '2' => '\u{b2}',
        '3' => '\u{b3}',
        '4' => '\u{2074}',
        '5' => '\u{2075}',
        '6' => '\u{2076}',
        '7' => '\u{2077}',
        '8' => '\u{2078}',
        '9' => '\u{2079}',
        c => c,
    }
}

/// Joins the glyphs of one line, from left to right, into runs.
fn row(line: Vec<Piece>, page_from_right: bool) -> Option<Row> {
    let largest = line.iter().max_by(|a, b| a.size.total_cmp(&b.size))?;
    let (size, baseline) = (largest.size, largest.baseline);
    let mut runs: Vec<Run> = Vec::new();
    for glyph in line {
        match runs.last_mut() {
            // Bold text is sometimes the same glyph drawn twice, almost in place.
            Some(run)
                if run.last.0.text.ends_with(&glyph.text)
                    && run.end - glyph.start > (glyph.end - glyph.start) * 0.7
                    && glyph.end > glyph.start => {}
            Some(run) if glyph.start - run.end < size || run.is_mark() => run.push(glyph),
            _ if glyph.text.trim().is_empty() => {}
            _ => runs.push(Run::new(glyph)),
        }
    }
    let pieces = runs
        .iter()
        .flat_map(|run| run.pieces.iter().map(String::as_str).chain([" "]));
    let right_to_left = direction::is_right_to_left(direction::count(pieces), page_from_right);
    let mut runs: Vec<Piece> = runs
        .into_iter()
        .map(|run| Piece {
            text: direction::join(&run.pieces, right_to_left),
            start: run.start,
            end: run.end,
            baseline,
            size,
        })
        .collect();
    // In a line read from the right, a bullet stands at its right end.
    if right_to_left
        && runs.len() > 1
        && let Some(mark) = runs.pop_if(|last| is_mark(&last.text))
        && let Some(text) = runs.last_mut()
    {
        text.text = format!("{} {}", mark.text.trim(), text.text.trim());
        text.end = mark.end;
    }
    (!runs.is_empty()).then_some(Row {
        baseline,
        size,
        bullet: false,
        right_to_left,
        runs,
    })
}

/// Raised and lowered letters are at most this much of the size of those around them.
const SMALLER: f64 = 0.85;

/// Puts raised endings, as in "18th", back into the line they belong to. They stand on a line of
/// their own, a little higher, and each one touches a larger letter.
fn join_raised(lines: &mut [Vec<Piece>], deadline: &Deadline) -> Result<(), CvError> {
    /// Lines away that are looked at. Another column can have a line in between.
    const NEAR: usize = 4;
    /// Letters in one raised piece.
    const LONGEST: usize = 4;
    for index in 0..lines.len() {
        let small = std::mem::take(&mut lines[index]);
        let mut kept = Vec::with_capacity(small.len());
        let mut moved: Vec<(usize, Piece)> = Vec::new();
        let mut cluster: Vec<Piece> = Vec::new();
        let mut glyphs = small.into_iter().peekable();
        while let Some(glyph) = glyphs.next() {
            deadline.check()?;
            let (end, size) = (glyph.end, glyph.size);
            let is_space = glyph.text.trim().is_empty();
            cluster.push(glyph);
            let ends = is_space
                || glyphs.peek().is_none_or(|next| {
                    next.text.trim().is_empty() || next.start - end > size * 0.17
                });
            if !ends {
                continue;
            }
            let from = index.saturating_sub(NEAR);
            let to = lines.len().min(index + NEAR + 1);
            let home = (!is_space && cluster.len() <= LONGEST)
                .then(|| {
                    (from..to).find(|&other| other != index && touches(&cluster, &lines[other]))
                })
                .flatten();
            match home {
                Some(other) => moved.extend(cluster.drain(..).map(|glyph| (other, glyph))),
                None => kept.append(&mut cluster),
            }
        }
        lines[index] = kept;
        for (other, glyph) in moved {
            deadline.check()?;
            let at = lines[other].partition_point(|one| one.start <= glyph.start);
            lines[other].insert(at, glyph);
        }
    }
    Ok(())
}

/// True when a small piece stands right after or before a larger letter of the line, and a little
/// above or below it.
fn touches(small: &[Piece], line: &[Piece]) -> bool {
    let (Some(first), Some(last)) = (small.first(), small.last()) else {
        return false;
    };
    let fits = |large: &Piece, gap: f64| {
        let raised = large.baseline - first.baseline;
        first.size < large.size * SMALLER
            && first.size > large.size * 0.5
            && (-large.size * 0.35..large.size * 0.55).contains(&raised)
            && (-large.size * 0.2..large.size * 0.2).contains(&gap)
            && !large.text.trim().is_empty()
    };
    let at = line.partition_point(|one| one.start < first.start);
    let before = at.checked_sub(1).and_then(|at| line.get(at));
    before.is_some_and(|large| fits(large, first.start - large.end))
        || line
            .get(at)
            .is_some_and(|large| fits(large, large.start - last.end))
}

/// True for a bullet on its own, which stands far from its text.
fn is_mark(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty() && text.chars().count() == 1 && !text.contains(char::is_alphanumeric)
}

/// Finds the empty strip between two columns of text, if the page has one.
///
/// Both sides need several lines of running text, and a fair share of the page. Dates at
/// either margin and one-word labels are a common layout that reads well, so they do not count.
fn gutter(rows: &[Row], width: f64, deadline: &Deadline) -> Result<Option<f64>, CvError> {
    const LINES: usize = 5;
    let runs: Vec<&Piece> = rows.iter().flat_map(|row| &row.runs).collect();
    let letters = |runs: &[&Piece]| {
        runs.iter()
            .map(|run| run.text.chars().count())
            .sum::<usize>()
    };
    let all = letters(&runs);
    let mut candidates: Vec<f64> = runs
        .iter()
        .map(|run| run.start)
        .filter(|start| (width * 0.2..width * 0.8).contains(start))
        .collect();
    candidates.sort_by(f64::total_cmp);
    candidates.dedup_by(|a, b| (*a - *b).abs() < 1.0);
    // The strip that fewest lines cross, and the leftmost of those.
    let mut best: Option<(usize, f64)> = None;
    for start in candidates {
        // A crafted page can have as many positions as pieces, and each looks at all pieces.
        deadline.check()?;
        let at = start - 1.0;
        let (mut left, mut right, mut across) = (Vec::new(), Vec::new(), 0);
        for run in &runs {
            if run.end <= at {
                left.push(*run);
            } else if run.start >= at {
                right.push(*run);
            } else {
                across += 1;
            }
        }
        let lines = |side: &[&Piece]| side.iter().filter(|run| is_running_text(&run.text)).count();
        let fair = |side: &[&Piece]| lines(side) >= LINES && letters(side) * 7 >= all;
        if across * 6 <= runs.len()
            && best.is_none_or(|(fewest, _)| across < fewest)
            && fair(&left)
            && fair(&right)
            && side_by_side(&left, &right)
        {
            best = Some((across, at));
        }
    }
    Ok(best.map(|(_, at)| at))
}

/// True when the two sides share at least a third of the height of the shorter one.
fn side_by_side(left: &[&Piece], right: &[&Piece]) -> bool {
    let span = |side: &[&Piece]| {
        side.iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(top, bottom), run| {
                (top.min(run.baseline), bottom.max(run.baseline))
            })
    };
    let ((left_top, left_end), (right_top, right_end)) = (span(left), span(right));
    let shared = left_end.min(right_end) - left_top.max(right_top);
    shared * 3.0 > (left_end - left_top).min(right_end - right_top)
}

/// Puts the rows in reading order: the left column, then the right one, between lines that
/// run across both. A page read from the right starts with the right column.
fn blocks(rows: Vec<Row>, gutter: Option<f64>) -> Vec<Vec<Row>> {
    let Some(gutter) = gutter else {
        return vec![rows];
    };
    let mut out = Vec::new();
    let from_right = rows.iter().filter(|row| row.right_to_left).count() * 2 > rows.len();
    let in_order = |left: &mut Vec<Row>, right: &mut Vec<Row>| {
        let (left, right) = (std::mem::take(left), std::mem::take(right));
        if from_right {
            [right, left]
        } else {
            [left, right]
        }
    };
    let (mut left, mut right, mut across) = (Vec::new(), Vec::new(), Vec::new());
    for row in rows {
        let crosses = row
            .runs
            .iter()
            .any(|run| run.start < gutter && run.end > gutter);
        if crosses {
            out.extend(in_order(&mut left, &mut right));
            across.push(row);
            continue;
        }
        out.push(std::mem::take(&mut across));
        let (left_runs, right_runs): (Vec<Piece>, Vec<Piece>) =
            row.runs.into_iter().partition(|run| run.start < gutter);
        for (side, runs) in [(&mut left, left_runs), (&mut right, right_runs)] {
            if !runs.is_empty() {
                side.push(Row { runs, ..row });
            }
        }
    }
    out.extend(in_order(&mut left, &mut right));
    out.push(across);
    out.retain(|block| !block.is_empty());
    out
}

fn is_running_text(text: &str) -> bool {
    let has_year = text
        .split(|c: char| !c.is_ascii_digit())
        .any(|digits| digits.len() == 4 && (digits.starts_with("19") || digits.starts_with("20")));
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    let shown = text.chars().filter(|c| !c.is_whitespace()).count();
    !has_year && letters * 2 > shown && text.split_whitespace().count() >= 2
}

/// Finds rows with a small shape just before the text, at the height of the letters.
fn mark_bullets(rows: &mut [Row], dots: &[Point], deadline: &Deadline) -> Result<(), CvError> {
    for row in rows {
        deadline.check()?;
        let (Some(first), Some(last)) = (row.runs.first(), row.runs.last()) else {
            continue;
        };
        row.bullet = dots.iter().any(|dot| {
            let before = if row.right_to_left {
                dot.x - last.end
            } else {
                first.start - dot.x
            };
            let above = row.baseline - dot.y;
            (2.0..row.size * 2.5).contains(&before) && (0.0..row.size).contains(&above)
        });
    }
    Ok(())
}

/// Writes the rows as text: wrapped lines are joined again, and an empty line stands where
/// the page leaves room. `edges` is how far the lines reach on both sides, at the least.
fn to_text(rows: &[Row], edges: (f64, f64), splits_words: bool) -> String {
    let mut gaps: Vec<f64> = rows
        .windows(2)
        .map(|pair| pair[1].baseline - pair[0].baseline)
        .collect();
    gaps.sort_by(f64::total_cmp);
    let usual = gaps.get(gaps.len() / 3).copied().unwrap_or(0.0);
    let right = rows
        .iter()
        .filter_map(|row| row.runs.last())
        .map(|run| run.end)
        .fold(edges.1, f64::max);
    let left = rows
        .iter()
        .filter_map(|row| row.runs.first())
        .map(|run| run.start)
        .fold(edges.0, f64::min);
    let mut out = String::new();
    let mut previous: Option<&Row> = None;
    for row in rows {
        if let Some(previous) = previous {
            let gap = row.baseline - previous.baseline;
            if gap > (usual * 1.35).clamp(row.size * 1.25, row.size * 2.5) {
                out.push_str("\n\n");
            } else if continues(previous, row, (left, right), edges.1) {
                join(&mut out, splits_words);
            } else {
                out.push('\n');
            }
        }
        if row.bullet {
            out.push_str("\u{2022} ");
        }
        let mut texts: Vec<&str> = row.runs.iter().map(|run| run.text.trim()).collect();
        if row.right_to_left {
            texts.reverse();
        }
        out.push_str(&texts.join("  "));
        previous = Some(row);
    }
    out
}

/// True when `row` only starts a new line because its first word did not fit on the last one.
fn continues(previous: &Row, row: &Row, (left, right): (f64, f64), least_right: f64) -> bool {
    let ([last], [next]) = (previous.runs.as_slice(), row.runs.as_slice()) else {
        // A gap inside a line, such as before a date at the right margin, is not running text.
        return false;
    };
    let text = next.text.trim();
    let word = text.split_whitespace().next().unwrap_or_default();
    let starts_item = row.bullet || word.chars().all(|c| !c.is_alphanumeric() && c != '&');
    if starts_item || (previous.size - row.size).abs() > 0.5 {
        return false;
    }
    let letters = |text: &str| f64::from(u32::try_from(text.chars().count()).unwrap_or(u32::MAX));
    let width = (next.end - next.start) * letters(word) / letters(text).max(1.0);
    let needed = row.size * 0.2 + width;
    if previous.right_to_left {
        last.start - needed < left && last.end > least_right
    } else {
        last.end + needed > right
    }
}

/// Joins the next line to this one, and mends a word split by a hyphen.
fn join(out: &mut String, splits_words: bool) {
    if let Some(rest) = out.strip_suffix('-')
        && rest.ends_with(char::is_lowercase)
    {
        // The hyphens of a link or a word like "day-to-day" are its own.
        let word = rest.rsplit(char::is_whitespace).next().unwrap_or_default();
        if splits_words && word.chars().all(char::is_alphabetic) {
            out.pop();
        }
    } else {
        out.push(' ');
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CvText, read};
    use flate2::{
        Compression,
        write::{DeflateEncoder, ZlibEncoder},
    };
    use std::fmt::Write as _;
    use std::io::Write as _;
    use std::time::Duration;

    const PAGE: &str = "/Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Resources<</Font<</F 3 0 R>>/XObject<</X 5 0 R>>>>";

    /// Writes a PDF with one page for each content stream; objects start with the dictionary.
    fn pdf(contents: &[&[u8]], filter: &str, object_5: &str) -> Vec<u8> {
        let first = 6;
        let kids = (0..contents.len()).fold(String::new(), |mut kids, page| {
            let _ = write!(kids, "{} 0 R ", first + page * 2);
            kids
        });
        let mut objects: Vec<Vec<u8>> = vec![
            b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
            format!("<</Type/Pages/Kids[{kids}]/Count {}>>", contents.len()).into_bytes(),
            b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".to_vec(),
            b"<<>>".to_vec(),
            object_5.as_bytes().to_vec(),
        ];
        for (page, content) in contents.iter().enumerate() {
            objects.push(format!("<<{PAGE}/Contents {} 0 R>>", first + page * 2 + 1).into_bytes());
            let mut stream = format!("<</Length {}{filter}>>stream\n", content.len()).into_bytes();
            stream.extend_from_slice(content);
            stream.extend_from_slice(b"\nendstream");
            objects.push(stream);
        }
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut offsets = Vec::new();
        for (index, object) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
            out.extend_from_slice(object);
            out.extend_from_slice(b"\nendobj\n");
        }
        let table = out.len();
        out.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
        );
        for offset in offsets {
            out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer<</Size {}/Root 1 0 R>>\nstartxref\n{table}\n%%EOF",
                objects.len() + 1
            )
            .as_bytes(),
        );
        out
    }

    fn text_at(pieces: &[(i32, i32, &str)]) -> String {
        pieces.iter().fold(String::new(), |mut out, (x, y, text)| {
            let _ = writeln!(out, "BT /F 11 Tf {x} {y} Td ({text}) Tj ET");
            out
        })
    }

    fn parse(content: &str) -> Result<CvText, CvError> {
        read(&pdf(&[content.as_bytes()], "", "<<>>"), "cv.pdf")
    }

    fn zip(data: &[u8]) -> Vec<u8> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn reads_lines_gaps_and_wrapped_text() {
        let long = "Cooked lunch for eighty guests and planned the week with the head chef and the whole team every";
        let cv = parse(&text_at(&[
            (72, 700, "Ana Ruiz"),
            (72, 660, "Experience"),
            (72, 646, long),
            (72, 632, "single day of the year."),
            (72, 618, "Cook"),
            (480, 618, "2019 - 2021"),
        ]))
        .unwrap();
        assert_eq!(
            cv.text,
            format!("Ana Ruiz\n\nExperience\n{long} single day of the year.\nCook 2019 - 2021")
        );
        assert_eq!(
            cv.layout,
            CvLayout {
                pages: Some(1),
                ..CvLayout::default()
            }
        );
    }

    /// Twelve lines on each side, at different heights, as designed CVs have.
    fn two_sides(left: &'static str, right: &'static str) -> Vec<(i32, i32, &'static str)> {
        (0..12)
            .flat_map(|row| [(72, 660 - row * 16, left), (250, 655 - row * 17, right)])
            .collect()
    }

    #[test]
    fn reads_columns_one_after_the_other() {
        let mut page = two_sides("Menu planning", "Cooked for eighty guests a night");
        page.push((
            72,
            720,
            "Ana Ruiz, cook, looking for a kitchen that cares about its food",
        ));
        let cv = parse(&text_at(&page)).unwrap();
        assert!(cv.layout.columns);
        let expected = format!(
            "Ana Ruiz, cook, looking for a kitchen that cares about its food\n\n{}\n\n{}",
            ["Menu planning"; 12].join("\n"),
            ["Cooked for eighty guests a night"; 12].join("\n")
        );
        assert_eq!(cv.text, expected);
    }

    #[test]
    fn dates_labels_and_places_at_the_side_are_not_columns() {
        for (left, right) in [
            ("2019 - 2021", "Cooked for eighty guests a night"),
            ("Skills", "Cooked for eighty guests a night"),
            ("Cooked for guests", "March 2019 - June 2021"),
        ] {
            assert!(
                !parse(&text_at(&two_sides(left, right)))
                    .unwrap()
                    .layout
                    .columns,
                "{left}, {right}"
            );
        }
        let places: Vec<(i32, i32, &str)> = (0..30)
            .map(|row| {
                (
                    72,
                    720 - row * 16,
                    "Cooked for eighty guests a night in a small kitchen",
                )
            })
            .chain((0..6).map(|row| (480, 720 - row * 80, "Leeds, UK")))
            .collect();
        assert!(!parse(&text_at(&places)).unwrap().layout.columns);
    }

    #[test]
    fn sees_drawn_bullets() {
        let content = format!(
            "76 703 3 3 re f\n{}",
            text_at(&[(90, 700, "Led a team"), (90, 660, "Plain line")])
        );
        assert_eq!(parse(&content).unwrap().text, "- Led a team\n\nPlain line");
    }

    #[test]
    fn a_picture_of_text_is_called_a_scan() {
        let image = "<</Type/XObject/Subtype/Image/Width 1/Height 1/ColorSpace/DeviceGray/BitsPerComponent 8/Length 1>>stream\nA\nendstream";
        let only_picture = pdf(&[b"q 612 0 0 792 0 0 cm /X Do Q"], "", image);
        assert_eq!(read(&only_picture, "cv.pdf"), Err(CvError::Scan));
        assert!(CvError::Scan.to_string().contains("looks like a scan"));

        let words = format!(
            "q 612 0 0 792 0 0 cm /X Do Q\n{}",
            text_at(&[(72, 700, "Page one")])
        );
        let cv = read(&pdf(&[words.as_bytes()], "", image), "cv.pdf").unwrap();
        assert_eq!(cv.layout.picture_pages, 1);
        assert!(!cv.layout.portrait);

        let photo = format!(
            "q 90 0 0 110 450 640 cm /X Do Q\n{}",
            text_at(&[(72, 700, "Ana Ruiz")])
        );
        assert!(
            read(&pdf(&[photo.as_bytes()], "", image), "cv.pdf")
                .unwrap()
                .layout
                .portrait
        );
    }

    #[test]
    fn packed_text_is_read_and_bombs_are_refused() {
        let content = text_at(&[(72, 700, "Packed words")]);
        let file = pdf(&[&zip(content.as_bytes())], "/Filter/FlateDecode", "<<>>");
        assert_eq!(read(&file, "cv.pdf").unwrap().text, "Packed words");

        let bomb = zip(&vec![b' '; MAX_STREAM_BYTES + 1]);
        let file = pdf(&[&bomb], "/Filter/FlateDecode", "<<>>");
        assert!(file.len() < 1_000_000);
        assert_eq!(read(&file, "cv.pdf"), Err(CvError::TooLarge));

        // The same bomb packed twice, and wrapped in hexadecimal.
        let twice = zip(&bomb);
        let file = pdf(&[&twice], "/Filter[/FlateDecode/FlateDecode]", "<<>>");
        assert_eq!(read(&file, "cv.pdf"), Err(CvError::TooLarge));
        let hex = twice.iter().fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        });
        let file = pdf(
            &[format!("{hex}>").as_bytes()],
            "/Filter[/ASCIIHexDecode/FlateDecode/FlateDecode]",
            "<<>>",
        );
        assert_eq!(read(&file, "cv.pdf"), Err(CvError::TooLarge));

        let large = zip(&vec![b' '; MAX_STREAM_BYTES - 1]);
        let many = [large.as_slice(); 5];
        assert_eq!(
            read(&pdf(&many, "/Filter/FlateDecode", "<<>>"), "cv.pdf"),
            Err(CvError::TooLarge)
        );
    }

    /// What the PDF reader unpacks although the standard does not allow it.
    #[test]
    fn bombs_in_loose_packing_are_refused() {
        let flate = "/Filter/FlateDecode";
        let blank = vec![b' '; MAX_STREAM_BYTES + 1];
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(&blank).unwrap();
        let no_header = encoder.finish().unwrap();
        assert_eq!(
            read(&pdf(&[&no_header], flate, "<<>>"), "cv.pdf"),
            Err(CvError::TooLarge)
        );

        // Spaces after the word `stream`, where the data seems to start with them.
        let mut file = pdf(&[&zip(&blank)], flate, "<<>>");
        let at = file
            .windows(8)
            .position(|part| part == b">>stream")
            .unwrap()
            + 8;
        file.splice(at..at, *b" \t");
        assert_eq!(read(&file, "cv.pdf"), Err(CvError::TooLarge));

        // Hexadecimal without its end mark.
        let hex = no_header.iter().fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02X}");
            hex
        });
        let filters = "/Filter[/ASCIIHexDecode/FlateDecode]";
        assert_eq!(
            read(&pdf(&[hex.as_bytes()], filters, "<<>>"), "cv.pdf"),
            Err(CvError::TooLarge)
        );
    }

    #[test]
    fn packing_that_starts_before_its_start_is_counted() {
        // By RFC 1951: one block with the fixed codes that only repeats 258 bytes from one byte
        // back, which is before the start. Each repeat is the 13 bits 11000101 00000.
        let mut bits = vec![1, 1, 0];
        for _ in 0..100 {
            bits.extend([1, 1, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0]);
        }
        bits.extend([0; 7]);
        let packed: Vec<u8> = bits
            .chunks(8)
            .map(|byte| byte.iter().rev().fold(0, |value, bit| value << 1 | bit))
            .collect();
        let deadline = Deadline::after(Duration::from_secs(5));
        let unpacked = inflate(&packed, MAX_STREAM_BYTES, &deadline).unwrap();
        assert_eq!(unpacked, vec![0; 258 * 100]);
        assert_eq!(inflate(&packed, 20_000, &deadline), Err(CvError::TooLarge));
    }

    #[test]
    fn a_page_that_repeats_one_stream_is_refused() {
        let large = zip(&vec![b' '; MAX_PROGRAM_BYTES - 1]);
        let file = pdf(&[&large], "/Filter/FlateDecode", "<<>>");
        assert_eq!(read(&file, "cv.pdf"), Err(CvError::Scan));
        let at = file
            .windows(9)
            .position(|part| part == b"/Contents")
            .unwrap()
            + 9;
        let mut repeated = file.clone();
        repeated.splice(
            at..at + 6,
            format!("[{}]", "7 0 R ".repeat(200)).into_bytes(),
        );
        assert_eq!(read(&repeated, "cv.pdf"), Err(CvError::TooLarge));
    }

    /// The PDF reader makes about a hundred bytes of each letter it is told to show. Without these
    /// limits, a file of 64 KB took 6 GB of memory. All are found before a page is drawn.
    #[test]
    fn programs_that_would_fill_the_memory_are_refused() {
        // A sign that no packing has, so that only the limits for programs can find these.
        let start = "%v\nBT /F 1 Tf 9 9 Td ";
        let letters = |count: usize| "a".repeat(count);
        let form = |program: &str| {
            format!(
                "<</Type/XObject/Subtype/Form/BBox[0 0 612 792]/Resources<</Font<</F 3 0 R>>>>/Length {}>>stream\n{program}\nendstream",
                program.len()
            )
        };
        let parse = |page: &str, form: &str| {
            let packed = zip(page.as_bytes());
            let file = pdf(&[&packed], "/Filter/FlateDecode", form);
            assert!(!form.is_empty() && file.len() < 2 * MAX_PROGRAM_BYTES);
            read(&file, "cv.pdf").map(|cv| cv.text.len())
        };
        let text = |count: usize| format!("{start}({}) Tj ET ", letters(count));
        let lines = |mode: &str, count: usize| {
            format!(
                "{start}{mode} {} ET ",
                format!("({}) Tj ", letters(100)).repeat(count)
            )
        };
        let too_large = Err(CvError::TooLarge);
        for page in [
            // One string, one list of strings, and the other two ways to show one.
            text(MAX_SHOWN_AT_ONCE + 1),
            format!("{start}[{}] TJ ET", "(aaaaaaaaaa) -10 ".repeat(2_001)),
            format!("{start}({}) ' ET", letters(MAX_SHOWN_AT_ONCE + 1)),
            format!("{start}0 0 ({}) \" ET", letters(MAX_SHOWN_AT_ONCE + 1)),
            // Letters as a stencil, whose outlines are kept.
            lines("7 Tr", 201),
            format!("q 4 Tr Q {}", lines("", 201)),
            // Far more than a page has.
            format!("{}{}", text(10), " ".repeat(MAX_PROGRAM_BYTES)),
        ] {
            assert_eq!(parse(&page, "<<>>"), too_large, "{}", &page[..40]);
            // The same in a form, which a page draws.
            let in_form = parse("/X Do", &form(&page));
            assert_eq!(in_form, too_large, "in a form: {}", &page[..40]);
        }
        // A form goes on with the mode of its page.
        assert_eq!(parse("7 Tr /X Do", &form(&lines("", 201))), too_large);
        for (page, form) in [
            (text(MAX_SHOWN_AT_ONCE), "<<>>".to_owned()),
            (lines("7 Tr", 200), "<<>>".to_owned()),
            (lines("3 Tr", 300), "<<>>".to_owned()),
            (lines("", 300), "<<>>".to_owned()),
            ("/X Do".to_owned(), form(&lines("", 300))),
        ] {
            assert!(parse(&page, &form).is_ok(), "{}", &page[..5]);
        }
    }

    #[test]
    fn forms_share_one_limit() {
        // Forms inside forms are all kept at once.
        let program = zip(&vec![b' '; MAX_PROGRAM_BYTES - 1]);
        let page = text_at(&[(72, 700, "Ana Ruiz")]);
        let pages = |forms: usize| {
            let mut contents = vec![page.as_bytes()];
            contents.extend(std::iter::repeat_n(program.as_slice(), forms));
            // Each stream is written as a page with a box, so the reader could draw it as a form.
            pdf(&contents, "/BBox[0 0 9 9]/Filter/FlateDecode", "<<>>")
        };
        let limit = MAX_FORM_BYTES / MAX_PROGRAM_BYTES;
        assert!(check_streams(&pages(limit), &Deadline::after(Duration::from_secs(60))).is_ok());
        assert_ne!(read(&pages(limit - 1), "cv.pdf"), Err(CvError::TooLarge));
        assert_eq!(read(&pages(limit), "cv.pdf"), Err(CvError::TooLarge));
    }

    fn piece(text: &str, start: f64, baseline: f64) -> Piece {
        Piece {
            text: text.to_owned(),
            start,
            end: start + 1.0,
            baseline,
            size: 1.0,
        }
    }

    /// A page with thousands of pieces far apart makes both loops long enough to run for hours.
    #[test]
    fn crafted_pages_end_at_the_deadline() {
        let wide = 200_000;
        let rows: Vec<Row> = (0..wide / 4)
            .filter_map(|at| row(vec![piece("a", f64::from(at) * 4.0, f64::from(at))], false))
            .collect();
        let soon = || Deadline::after(Duration::from_millis(100));
        let start = std::time::Instant::now();
        assert_eq!(
            gutter(&rows, f64::from(wide), &soon()),
            Err(CvError::TimedOut)
        );
        let dots = vec![Point::new(-9.0, -9.0); 100_000];
        let mut rows = rows;
        assert_eq!(
            mark_bullets(&mut rows, &dots, &soon()),
            Err(CvError::TimedOut)
        );
        let letter = |at: u32, size: f64, height: f64| Piece {
            baseline: height,
            size,
            ..piece(
                "a",
                f64::from(at) * 20.0 + height,
                f64::from(at) * 20.0 + height + 4.0,
            )
        };
        let mut lines = [
            (0..wide).map(|at| letter(at, 10.0, 0.0)).collect(),
            (0..wide).map(|at| letter(at, 7.0, 4.0)).collect(),
        ];
        assert_eq!(join_raised(&mut lines, &soon()), Err(CvError::TimedOut));
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn programs_of_the_tex_family_are_known_by_name() {
        for tex in [
            "pdfTeX-1.40.28",
            "LuaTeX-1.22.0",
            "xdvipdfmx (20250205)",
            "LaTeX with hyperref",
            " XeTeX output 2026.01.02:1200",
            "MiKTeX pdfTeX-1.40.25",
            "\u{0}p\u{0}d\u{0}f\u{0}T\u{0}e\u{0}X",
        ] {
            assert!(is_tex(tex.as_bytes()), "{tex}");
        }
        for other in [
            "iText 5.5.13",
            "iText\u{ae} 7.2.5",
            "iTextSharp",
            "TextEdit",
            "Context Reports",
            "Microsoft Word",
            "Vertex",
        ] {
            assert!(!is_tex(other.as_bytes()), "{other}");
        }
    }

    /// "full-" and "time" at a line end: TeX puts hyphens there, and other programs do not.
    #[test]
    fn only_tex_splits_words() {
        let filler = "Cooked lunch for eighty guests and planned the week with the head chef and the whole team full-";
        let content = text_at(&[(72, 700, filler), (72, 686, "time for three years.")]);
        let with = |info: &str| {
            let file = pdf(&[content.as_bytes()], "", info);
            let at = file.windows(5).position(|part| part == b"/Root").unwrap();
            let mut file = file;
            file.splice(at..at, *b"/Info 5 0 R");
            read(&file, "cv.pdf").unwrap().text
        };
        for (info, word) in [
            ("<</Producer(iText 5.5.13)>>", "full-time"),
            ("<<>>", "full-time"),
            ("<</Producer(xdvipdfmx \\(20250205\\))>>", "fulltime"),
            ("<</Producer(pdfTeX-1.40.28)>>", "fulltime"),
            (
                "<</Creator(LaTeX with hyperref)/Producer(iText 5.5.13)>>",
                "fulltime",
            ),
        ] {
            let text = with(info);
            assert!(text.contains(word), "{info}: {text}");
        }
    }

    #[test]
    fn raised_letters_stay_with_their_word() {
        let at = |x: i32, y: i32, size: i32, text: &str| {
            format!("BT /F {size} Tf {x} {y} Td ({text}) Tj ET\n")
        };
        let read = |content: String| parse(&content).unwrap().text;
        // In Helvetica at 20 points, each digit is 11.12 wide.
        let base = at(72, 700, 20, "18");
        assert_eq!(read(format!("{base}{}", at(95, 708, 12, "th"))), "18th");
        assert_eq!(read(format!("{base}{}", at(95, 695, 12, "th"))), "18th");
        // A raised digit after a digit would change the number.
        assert_eq!(
            read(format!("{base}{}", at(95, 708, 12, "15"))),
            "18\u{b9}\u{2075}"
        );
        // Too far away, too high, too long, or as large as the rest: a line of its own.
        for other in [
            at(110, 708, 12, "th"),
            at(95, 713, 12, "th"),
            at(95, 708, 12, "th prize"),
            at(95, 708, 19, "th"),
            at(95, 708, 9, "th"),
        ] {
            let text = read(format!("{base}{other}"));
            assert!(
                text.contains('\n') || text.contains("18 "),
                "{other}: {text}"
            );
        }
    }

    #[test]
    fn names_are_read_as_the_pdf_reader_reads_them() {
        for written in [
            "/LZW",
            "/L#5AW ",
            "x/#4c#5a#57]",
            "/RL>>",
            "/RunLengthDecode/F",
        ] {
            assert!(has_name(written.as_bytes(), OLD_FILTERS), "{written}");
        }
        for written in ["LZW", "/LZ", "/LZWX", "/RLE", "/L#5", "/"] {
            assert!(!has_name(written.as_bytes(), OLD_FILTERS), "{written}");
        }
    }

    #[test]
    fn decodes_ascii_wrappers() {
        assert_eq!(from_85(b"87cURD]i,\"Ebo80~>"), b"Hello World!");
        assert_eq!(from_hex(b"48 65 6c 6C 6f 21 2>"), b"Hello! ");
        // Both may end without their mark.
        assert_eq!(from_85(b"87cURD]i,\"Ebo80"), b"Hello World!");
        assert_eq!(from_hex(b"4865\0 6c"), b"Hel");
    }

    #[test]
    fn a_form_that_draws_itself_ends() {
        let form = "<</Type/XObject/Subtype/Form/BBox[0 0 612 792]/Resources<</XObject<</X 5 0 R>>>>/Length 11>>stream\n/X Do /X Do\nendstream";
        let content = format!("{}/X Do", text_at(&[(72, 700, "Ana Ruiz")]));
        let result = super::super::guard::run(Duration::from_secs(2), {
            let file = pdf(&[content.as_bytes()], "", form);
            move |deadline| super::read(file, deadline)
        });
        // Either the reader sees the loop, or time runs out. It must not take the program down.
        assert!(
            matches!(result, Ok(_) | Err(CvError::TimedOut)),
            "{result:?}"
        );
    }

    #[test]
    fn the_name_of_an_old_filter_inside_data_is_not_a_filter() {
        let words = text_at(&[(72, 700, "Ana Ruiz")]);
        let image = "<</Type/XObject/Subtype/Image/Width 2/Height 2/ColorSpace/DeviceGray/BitsPerComponent 8/Length 4>>stream\n/RL \nendstream";
        let content = format!("% /RL \n{words}");
        let file = pdf(&[content.as_bytes()], "", image);
        assert_eq!(read(&file, "cv.pdf").unwrap().text, "Ana Ruiz");

        // Strings that look like the edges of a stream do not hide a real one.
        let hidden = "/X(stream)/Filter/RL/Y(endstream)";
        for file in [
            pdf(&[words.as_bytes()], hidden, "<<>>"),
            pdf(&[words.as_bytes()], "/Filter 5 0 R", "/RL"),
        ] {
            assert_eq!(read(&file, "cv.pdf"), Err(OLD_COMPRESSION));
        }
    }

    #[test]
    fn refuses_what_it_cannot_judge() {
        let pages = vec![&b" "[..]; MAX_PAGES + 1];
        assert_eq!(
            read(&pdf(&pages, "", "<<>>"), "cv.pdf"),
            Err(CvError::TooManyPages(51))
        );
        assert_eq!(
            read(&pdf(&[b" "], "", "<</Encrypt 9 0 R>>"), "cv.pdf"),
            Err(CvError::Protected)
        );
        assert_eq!(
            read(b"%PDF-1.7 and then nothing", "cv.pdf"),
            Err(CvError::Damaged)
        );
        assert_eq!(
            read(&pdf(&[b" "], "", "<</Encr#79pt 9 0 R>>"), "cv.pdf"),
            Err(CvError::Protected)
        );
        for filter in ["LZWDecode", "L#5AWDecode", "RunLengthDecode", "RL"] {
            let old = pdf(&[b" "], &format!("/Filter/{filter}"), "<<>>");
            let refused = read(&old, "cv.pdf");
            assert!(matches!(refused, Err(CvError::Unsupported(_))), "{filter}");
        }
        // The name of the filter is in a packed object, and the stream only points to it.
        let objects = zip(b"9 0 /RunLengthDecode");
        let hidden = pdf(&[b" ", &objects], "/Filter/FlateDecode", "<<>>");
        assert!(matches!(
            read(&hidden, "cv.pdf"),
            Err(CvError::Unsupported(_))
        ));
    }

    #[test]
    fn damaged_files_never_take_the_program_down() {
        let original = include_bytes!("../../tests/fixtures/files/graduate-tex.pdf");
        let mut state = 7_u32;
        let mut next = |below: usize| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as usize % below
        };
        for _ in 0..60 {
            let mut file = original.to_vec();
            for _ in 0..=next(40) {
                let at = next(file.len());
                file[at] = u8::try_from(next(256)).unwrap();
            }
            file.truncate(file.len() - next(file.len() / 2));
            // Any answer will do.
            let _ = read(&file, "cv.pdf");
        }
    }
}
