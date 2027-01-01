//! PDF: glyphs at positions, put back together as lines of text.

use super::docx::is_portrait;
use super::guard::Deadline;
use super::{CvError, MAX_PAGES};
use crate::model::CvLayout;
use flate2::{Decompress, FlushDecompress, Status};
use hayro_cmap::BfString;
use hayro_interpret::font::{Glyph, GlyphRun};
use hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, TransformExt, interpret_page,
};
use hayro_syntax::{DecryptionError, LoadPdfError, Pdf};
use kurbo::{Affine, BezPath, Point, Rect, Shape, Vec2};

/// Most that one stream, and all streams together, may unpack to.
const MAX_STREAM_BYTES: usize = 64 * 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 256 * 1024 * 1024;
/// More glyphs than this on all pages is not a CV.
const MAX_GLYPHS: usize = 600_000;

pub(super) fn read(bytes: Vec<u8>, deadline: &Deadline) -> Result<(String, CvLayout), CvError> {
    // The PDF reader unpacks streams without a limit, so their sizes are checked first.
    // Streams in a protected file cannot be checked, which is one more reason to refuse it.
    if contains(&bytes, b"/Encrypt") {
        return Err(CvError::Protected);
    }
    check_streams(&bytes, deadline)?;
    let pdf = Pdf::new(bytes).map_err(|error| match error {
        LoadPdfError::Decryption(
            DecryptionError::PasswordProtected | DecryptionError::UnsupportedAlgorithm,
        ) => CvError::Protected,
        _ => CvError::Damaged,
    })?;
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
    let splits_words = pdf
        .metadata()
        .producer
        .as_deref()
        .is_some_and(|producer| contains(&producer.to_ascii_lowercase(), b"tex"));
    let mut text = String::new();
    let mut glyphs_left = MAX_GLYPHS;
    for (index, page) in pdf.pages().iter().enumerate() {
        deadline.check()?;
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

        let rows = rows(collector.glyphs);
        let gutter = gutter(&rows, width);
        layout.columns |= gutter.is_some();
        layout.unreadable_characters += collector.unreadable;
        let page_text = blocks(rows, gutter)
            .into_iter()
            .map(|mut block| {
                mark_bullets(&mut block, &collector.dots);
                // Short lines alone do not show how wide the column is.
                let runs = || block.iter().flat_map(|row| &row.runs);
                let least = match gutter {
                    Some(gutter) if runs().all(|run| run.end <= gutter) => gutter * 0.9,
                    Some(gutter) if runs().all(|run| run.start >= gutter) => width * 0.8,
                    _ => width * 0.7,
                };
                to_text(&block, least, splits_words)
            })
            .collect::<Vec<_>>()
            .join("\n\n");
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

fn contains(bytes: &[u8], needle: &[u8]) -> bool {
    bytes.windows(needle.len()).any(|window| window == needle)
}

/// Unpacks every stream in the raw file with a limit, and keeps nothing.
fn check_streams(bytes: &[u8], deadline: &Deadline) -> Result<(), CvError> {
    // A hundred times rarer than deflate today, and it can unpack to thousands of times its size.
    if contains(bytes, b"/LZW") {
        return Err(CvError::Unsupported(
            "PDFs with this old kind of compression",
        ));
    }
    let mut total = 0;
    let mut at = 0;
    while let Some(found) = bytes[at..]
        .windows(6)
        .position(|window| window == b"stream")
    {
        let start = at + found;
        at = start + 6;
        if bytes[..start].ends_with(b"end") {
            continue;
        }
        deadline.check()?;
        let data = &bytes[at..];
        let data = data
            .strip_prefix(b"\r\n")
            .or_else(|| data.strip_prefix(b"\n"))
            .unwrap_or(data);
        total += unpacked_size(data, 0, deadline)?;
        if total > MAX_TOTAL_BYTES {
            return Err(CvError::TooLarge);
        }
    }
    Ok(())
}

/// How much `data` unpacks to, through as many layers as it has. The layers are told apart
/// by their content, since a broken file can name any filter.
fn unpacked_size(data: &[u8], depth: usize, deadline: &Deadline) -> Result<usize, CvError> {
    let unpacked = if is_zlib(data) {
        inflate(data, deadline)?
    } else if let Some(decoded) = decode_ascii(data) {
        decoded
    } else {
        return Ok(0);
    };
    if depth == 3 {
        return Err(CvError::TooLarge);
    }
    let size = unpacked.len();
    Ok(size + unpacked_size(&unpacked, depth + 1, deadline)?)
}

fn is_zlib(data: &[u8]) -> bool {
    matches!(data, [first, second, ..] if first & 0x0F == 8 && first >> 4 <= 7
        && (u16::from(*first) << 8 | u16::from(*second)).is_multiple_of(31))
}

/// The unpacked bytes, as far as they go: a stream that breaks off is for the PDF reader to judge.
fn inflate(data: &[u8], deadline: &Deadline) -> Result<Vec<u8>, CvError> {
    let mut inflater = Decompress::new(true);
    let mut out = Vec::with_capacity(64 * 1024);
    loop {
        deadline.check()?;
        let used = usize::try_from(inflater.total_in()).map_err(|_| CvError::TooLarge)?;
        let before = out.len();
        out.reserve(64 * 1024);
        let status = inflater.decompress_vec(&data[used..], &mut out, FlushDecompress::None);
        if out.len() > MAX_STREAM_BYTES {
            return Err(CvError::TooLarge);
        }
        let stuck = out.len() == before && inflater.total_in() == used as u64;
        if stuck || !matches!(status, Ok(Status::Ok)) {
            return Ok(out);
        }
    }
}

/// Decodes `ASCII85` or hexadecimal text, which can wrap packed data.
fn decode_ascii(data: &[u8]) -> Option<Vec<u8>> {
    let start = &data[..data.len().min(256)];
    let printable = start
        .iter()
        .all(|byte| byte.is_ascii_graphic() || byte.is_ascii_whitespace());
    if !printable || start.iter().all(u8::is_ascii_whitespace) {
        return None;
    }
    let end = data.iter().position(|&byte| byte == b'>')?;
    let text: Vec<u8> = data[..end]
        .iter()
        .copied()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    if text.len() < 8 {
        return None;
    }
    if text.iter().all(u8::is_ascii_hexdigit) {
        let digit = |byte: u8| char::from(byte).to_digit(16).unwrap_or(0);
        return Some(
            text.chunks(2)
                .filter_map(|pair| {
                    let low = pair.get(1).map_or(0, |&byte| digit(byte));
                    u8::try_from(digit(pair[0]) * 16 + low).ok()
                })
                .collect(),
        );
    }
    // `>` is also a digit in this encoding, so look for the two-character end mark.
    let end = data.windows(2).position(|pair| pair == b"~>")?;
    let mut out = Vec::new();
    let mut group = Vec::with_capacity(5);
    for &byte in &data[..end] {
        match byte {
            b'z' if group.is_empty() => out.extend([0; 4]),
            b'!'..=b'u' => {
                group.push(byte - b'!');
                if group.len() == 5 {
                    out.extend(group_of_85(&group));
                    group.clear();
                }
            }
            byte if byte.is_ascii_whitespace() => {}
            _ => return None,
        }
    }
    if group.len() > 1 {
        let keep = group.len() - 1;
        group.resize(5, 84);
        out.extend(&group_of_85(&group)[..keep]);
    }
    Some(out)
}

fn group_of_85(group: &[u8]) -> [u8; 4] {
    group
        .iter()
        .fold(0_u32, |value, &digit| {
            value.wrapping_mul(85).wrapping_add(u32::from(digit))
        })
        .to_be_bytes()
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
    /// Runs of text with no wide gap inside.
    runs: Vec<Piece>,
}

/// Groups glyphs by baseline, and joins neighbours into runs with their spaces.
fn rows(mut glyphs: Vec<Piece>) -> Vec<Row> {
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
    lines
        .into_iter()
        .filter_map(|mut line| {
            line.sort_by(|a, b| a.start.total_cmp(&b.start));
            let size = line.iter().map(|glyph| glyph.size).fold(0.0, f64::max);
            let baseline = line.first()?.baseline;
            let mut runs: Vec<Piece> = Vec::new();
            for glyph in line {
                match runs.last_mut() {
                    // Bold text is sometimes the same glyph drawn twice, almost in place.
                    Some(run)
                        if run.text.ends_with(&glyph.text)
                            && run.end - glyph.start > (glyph.end - glyph.start) * 0.7
                            && glyph.end > glyph.start => {}
                    Some(run) if glyph.start - run.end < size || is_mark(&run.text) => {
                        if glyph.start - run.end > glyph.size * 0.17 {
                            run.text.push(' ');
                        }
                        run.text.push_str(&glyph.text);
                        run.end = run.end.max(glyph.end);
                    }
                    _ if glyph.text.trim().is_empty() => {}
                    _ => runs.push(glyph),
                }
            }
            (!runs.is_empty()).then_some(Row {
                baseline,
                size,
                bullet: false,
                runs,
            })
        })
        .collect()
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
fn gutter(rows: &[Row], width: f64) -> Option<f64> {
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
    candidates
        .into_iter()
        .map(|start| start - 1.0)
        .filter_map(|at| {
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
            let lines =
                |side: &[&Piece]| side.iter().filter(|run| is_running_text(&run.text)).count();
            let fair = |side: &[&Piece]| lines(side) >= LINES && letters(side) * 7 >= all;
            (across * 6 <= runs.len() && fair(&left) && fair(&right) && side_by_side(&left, &right))
                .then_some((across, at))
        })
        // The strip that fewest lines cross, and the leftmost of those.
        .min_by(|(a, a_at), (b, b_at)| a.cmp(b).then(a_at.total_cmp(b_at)))
        .map(|(_, at)| at)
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
/// run across both.
fn blocks(rows: Vec<Row>, gutter: Option<f64>) -> Vec<Vec<Row>> {
    let Some(gutter) = gutter else {
        return vec![rows];
    };
    let mut out = Vec::new();
    let (mut left, mut right, mut across) = (Vec::new(), Vec::new(), Vec::new());
    for row in rows {
        let crosses = row
            .runs
            .iter()
            .any(|run| run.start < gutter && run.end > gutter);
        if crosses {
            out.extend([std::mem::take(&mut left), std::mem::take(&mut right)]);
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
    out.extend([left, right, across]);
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
fn mark_bullets(rows: &mut [Row], dots: &[Point]) {
    for row in rows {
        let Some(first) = row.runs.first() else {
            continue;
        };
        row.bullet = dots.iter().any(|dot| {
            let before = first.start - dot.x;
            let above = row.baseline - dot.y;
            (2.0..row.size * 2.5).contains(&before) && (0.0..row.size).contains(&above)
        });
    }
}

/// Writes the rows as text: wrapped lines are joined again, and an empty line stands where
/// the page leaves room.
fn to_text(rows: &[Row], least_width: f64, splits_words: bool) -> String {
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
        .fold(least_width, f64::max);
    let mut out = String::new();
    let mut previous: Option<&Row> = None;
    for row in rows {
        if let Some(previous) = previous {
            let gap = row.baseline - previous.baseline;
            if gap > (usual * 1.35).clamp(row.size * 1.25, row.size * 2.5) {
                out.push_str("\n\n");
            } else if continues(previous, row, right) {
                join(&mut out, splits_words);
            } else {
                out.push('\n');
            }
        }
        if row.bullet {
            out.push_str("\u{2022} ");
        }
        for (index, run) in row.runs.iter().enumerate() {
            if index > 0 {
                out.push_str("  ");
            }
            out.push_str(run.text.trim());
        }
        previous = Some(row);
    }
    out
}

/// True when `row` only starts a new line because its first word did not fit on the last one.
fn continues(previous: &Row, row: &Row, right: f64) -> bool {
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
    last.end + row.size * 0.2 + width > right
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
    use flate2::{Compression, write::ZlibEncoder};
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

    #[test]
    fn decodes_ascii_wrappers() {
        assert_eq!(
            decode_ascii(b"87cURD]i,\"Ebo80~>").unwrap(),
            b"Hello World!"
        );
        assert_eq!(decode_ascii(b"48 65 6c 6C 6f 21 2>").unwrap(), b"Hello! ");
        assert_eq!(decode_ascii(b"no end mark"), None);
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
        let lzw = pdf(&[b" "], "/Filter/LZWDecode", "<<>>");
        assert!(matches!(read(&lzw, "cv.pdf"), Err(CvError::Unsupported(_))));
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
