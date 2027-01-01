//! Word documents: a zip archive of XML parts.

use super::CvError;
use super::guard::{Budget, Deadline};
use super::plain::tidy;
use crate::model::CvLayout;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use std::io::{Cursor, Read};
use zip::ZipArchive;

/// Most that all parts together may unpack to. Only text parts are unpacked.
const MAX_TOTAL_BYTES: usize = 24 * 1024 * 1024;
const MAX_FILES: usize = 5_000;
/// A picture after this many characters is not at the top of the CV.
const TOP_CHARACTERS: usize = 1_500;
/// English Metric Units in a point.
const EMU_PER_POINT: f64 = 12_700.0;

type Archive<'a> = ZipArchive<Cursor<&'a [u8]>>;

pub(super) fn read(bytes: &[u8], deadline: &Deadline) -> Result<(String, CvLayout), CvError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| CvError::Damaged)?;
    if archive.len() > MAX_FILES {
        return Err(CvError::TooLarge);
    }
    let mut budget = Budget::new(MAX_TOTAL_BYTES);
    let main = main_part(&mut archive, &mut budget)?;
    let xml = part(&mut archive, &main, &mut budget)?.ok_or(CvError::Damaged)?;
    let mut body = Body::default();
    body.parse(&xml, deadline)?;

    let folder = main.rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut edges: Vec<String> = archive
        .file_names()
        .flatten()
        .filter(|name| {
            name.strip_prefix(folder)
                .map(|rest| rest.trim_start_matches('/'))
                .is_some_and(|rest| {
                    (rest.starts_with("header") || rest.starts_with("footer"))
                        && has_xml_extension(rest)
                })
        })
        .map(std::borrow::Cow::into_owned)
        .collect();
    edges.sort();
    let mut header_footer = String::new();
    for name in edges {
        if let Some(xml) = part(&mut archive, &name, &mut budget)? {
            let mut edge = Body::default();
            edge.parse(&xml, deadline)?;
            header_footer.push_str(&edge.text);
            body.layout.portrait |= edge.layout.portrait;
        }
    }
    body.layout.header_footer = tidy(&header_footer);
    Ok((body.text, body.layout))
}

fn has_xml_extension(name: &str) -> bool {
    std::path::Path::new(name)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("xml"))
}

/// The name of the part that holds the text. Word does not always call it `document.xml`.
fn main_part(archive: &mut Archive<'_>, budget: &mut Budget) -> Result<String, CvError> {
    const USUAL: &str = "word/document.xml";
    let Some(relations) = part(archive, "_rels/.rels", budget)? else {
        return Ok(USUAL.to_owned());
    };
    let mut reader = Reader::from_str(&relations);
    let mut target = None;
    loop {
        match reader.read_event().map_err(|_| CvError::Damaged)? {
            Event::Start(tag) | Event::Empty(tag)
                if tag.local_name().as_ref() == "Relationship"
                    && attribute(&tag, "Type")
                        .is_some_and(|kind| kind.ends_with("/officeDocument")) =>
            {
                target = attribute(&tag, "Target");
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let target = target.unwrap_or_else(|| USUAL.to_owned());
    let target = target.trim_start_matches('/');
    if target.starts_with("xl/") || target.starts_with("ppt/") {
        return Err(CvError::Unsupported("spreadsheets and slides"));
    }
    Ok(target.to_owned())
}

/// Unpacks one part, as far as the budget goes, whatever size the archive claims.
fn part(
    archive: &mut Archive<'_>,
    name: &str,
    budget: &mut Budget,
) -> Result<Option<String>, CvError> {
    let Ok(file) = archive.by_name(name) else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    file.take(budget.left() as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| CvError::Damaged)?;
    budget.spend(bytes.len())?;
    super::plain::decode(&bytes).map(Some)
}

fn attribute(tag: &BytesStart<'_>, name: &str) -> Option<String> {
    tag.attributes()
        .flatten()
        .find(|attribute| attribute.key.local_name().as_ref() == name)
        .and_then(|attribute| {
            attribute
                .normalized_value(XmlVersion::Implicit1_0)
                .ok()
                .map(std::borrow::Cow::into_owned)
        })
}

/// A paragraph being read. Text boxes put paragraphs inside paragraphs.
#[derive(Default)]
struct Paragraph {
    text: String,
    bullet: bool,
    heading: bool,
}

/// The run of text being read.
#[derive(Default, PartialEq, Eq)]
enum Run {
    #[default]
    None,
    Shown,
    Hidden,
}

/// What has been read of one part.
#[derive(Default)]
struct Body {
    text: String,
    layout: CvLayout,
    paragraphs: Vec<Paragraph>,
    /// Depth inside deleted text and duplicate content, which are not shown.
    skipped: usize,
    in_text: bool,
    run: Run,
    tables: usize,
    columns_in_table: usize,
    box_depth: usize,
    /// Characters seen in the current text box.
    box_characters: usize,
    picture: (f64, f64),
}

impl Body {
    fn parse(&mut self, xml: &str, deadline: &Deadline) -> Result<(), CvError> {
        let mut reader = Reader::from_str(xml);
        for count in 0_usize.. {
            if count.is_multiple_of(1024) {
                deadline.check()?;
            }
            match reader.read_event().map_err(|_| CvError::Damaged)? {
                Event::Start(tag) => self.open(&tag),
                Event::Empty(tag) => {
                    self.open(&tag);
                    self.close(tag.local_name().as_ref());
                }
                Event::End(tag) => self.close(tag.local_name().as_ref()),
                Event::Text(text) => {
                    self.push(&text);
                }
                Event::CData(text) => {
                    self.push(&text);
                }
                Event::GeneralRef(entity) => {
                    let c = match entity.as_ref() {
                        "amp" => Some('&'),
                        "lt" => Some('<'),
                        "gt" => Some('>'),
                        "quot" => Some('"'),
                        "apos" => Some('\''),
                        _ => entity.resolve_char_ref().ok().flatten(),
                    };
                    if let Some(c) = c {
                        self.push(c.encode_utf8(&mut [0; 4]));
                    }
                }
                Event::Eof => break,
                _ => {}
            }
        }
        Ok(())
    }

    fn push(&mut self, text: &str) {
        if !self.in_text || self.run == Run::Hidden || self.skipped > 0 {
            return;
        }
        if let Some(paragraph) = self.paragraphs.last_mut() {
            paragraph.text.push_str(text);
        }
        if !text.trim().is_empty() {
            self.box_characters += text.len();
            if self.tables > 0 && self.columns_in_table > 1 {
                let length = u32::try_from(text.chars().count()).unwrap_or(u32::MAX);
                self.layout.table_characters = self.layout.table_characters.saturating_add(length);
            }
        }
    }

    fn mark(&mut self, mark: char) {
        if self.run == Run::Shown
            && self.skipped == 0
            && let Some(paragraph) = self.paragraphs.last_mut()
        {
            paragraph.text.push(mark);
        }
    }

    fn open(&mut self, tag: &BytesStart<'_>) {
        match tag.local_name().as_ref() {
            // The last two hold how a paragraph looked before a tracked change.
            "del" | "moveFrom" | "Fallback" | "pPrChange" | "rPrChange" => self.skipped += 1,
            _ if self.skipped > 0 => {}
            "p" => self.paragraphs.push(Paragraph::default()),
            "r" => self.run = Run::Shown,
            "t" => self.in_text = true,
            // "ptab" leads to the middle or the right of a header.
            "tab" | "ptab" => self.mark('\t'),
            "br" | "cr" => self.mark('\n'),
            "noBreakHyphen" => self.mark('-'),
            "vanish" if self.run == Run::Shown => {
                let off =
                    attribute(tag, "val").is_some_and(|value| value == "0" || value == "false");
                if !off {
                    self.run = Run::Hidden;
                }
            }
            "numPr" => {
                if let Some(paragraph) = self.paragraphs.last_mut() {
                    paragraph.bullet = true;
                }
            }
            // List 0 is none: Word writes it when someone turns off the numbering of a style.
            "numId" if attribute(tag, "val").is_some_and(|id| id == "0") => {
                if let Some(paragraph) = self.paragraphs.last_mut() {
                    paragraph.bullet = false;
                }
            }
            "pStyle" => {
                let style = attribute(tag, "val")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if let Some(paragraph) = self.paragraphs.last_mut() {
                    paragraph.bullet |= style.contains("bullet");
                    paragraph.heading |= style.starts_with("heading") || style.starts_with("title");
                }
            }
            "tbl" => {
                self.tables += 1;
                if self.tables == 1 {
                    self.columns_in_table = 0;
                }
            }
            "gridCol" => self.columns_in_table += 1,
            "cols" => {
                let count = attribute(tag, "num").and_then(|value| value.parse::<u32>().ok());
                self.layout.columns |= count.is_some_and(|count| count > 1);
            }
            "txbxContent" => {
                if self.box_depth == 0 {
                    self.box_characters = 0;
                }
                self.box_depth += 1;
            }
            "extent" => {
                let size = |name| {
                    attribute(tag, name)
                        .and_then(|value| value.parse::<f64>().ok())
                        .unwrap_or_default()
                        / EMU_PER_POINT
                };
                self.picture = (size("cx"), size("cy"));
            }
            "pic" => {
                let near_top = self.text.chars().count() < TOP_CHARACTERS;
                self.layout.portrait |= near_top && is_portrait(self.picture.0, self.picture.1);
            }
            _ => {}
        }
    }

    fn close(&mut self, name: &str) {
        match name {
            "del" | "moveFrom" | "Fallback" | "pPrChange" | "rPrChange" => {
                self.skipped = self.skipped.saturating_sub(1);
            }
            _ if self.skipped > 0 => {}
            "p" => {
                if let Some(paragraph) = self.paragraphs.pop() {
                    if paragraph.bullet && !paragraph.heading && !paragraph.text.trim().is_empty() {
                        self.text.push_str("- ");
                    }
                    self.text.push_str(&paragraph.text);
                    self.text.push('\n');
                }
            }
            "r" => self.run = Run::None,
            "t" => self.in_text = false,
            "tbl" => {
                self.tables = self.tables.saturating_sub(1);
                if self.tables == 0 && self.columns_in_table > 1 {
                    self.layout.tables += 1;
                }
            }
            "txbxContent" => {
                self.box_depth = self.box_depth.saturating_sub(1);
                if self.box_depth == 0 && self.box_characters > 0 {
                    self.layout.text_boxes += 1;
                }
            }
            _ => {}
        }
    }
}

/// About the size and shape of a passport photo, and not an icon, a logo, or a banner.
pub(super) fn is_portrait(width: f64, height: f64) -> bool {
    let shape = width / height;
    (50.0..=260.0).contains(&width)
        && (50.0..=300.0).contains(&height)
        && (0.6..=1.1).contains(&shape)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CvFormat, read};
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn archive(parts: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in parts {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    fn document(body: &str) -> String {
        format!(
            "<?xml version=\"1.0\"?><w:document xmlns:w=\"w\" xmlns:wp=\"wp\" xmlns:pic=\"pic\" xmlns:mc=\"mc\" xmlns:wps=\"wps\"><w:body>{body}</w:body></w:document>"
        )
    }

    fn paragraph(text: &str) -> String {
        format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>")
    }

    #[test]
    fn reads_paragraphs_bullets_entities_and_breaks() {
        let body = format!(
            "{}<w:p><w:pPr><w:numPr/></w:pPr><w:r><w:t>Led R&amp;D &#8211; 4 people</w:t></w:r></w:p><w:p><w:r><w:t>a</w:t><w:tab/><w:t>b</w:t><w:br/><w:t>c</w:t></w:r></w:p><w:p><w:del><w:r><w:t>gone</w:t></w:r></w:del><w:r><w:rPr><w:vanish/></w:rPr><w:t>hidden</w:t></w:r></w:p>",
            paragraph("Ana Ruiz")
        );
        let cv = read(
            &archive(&[("word/document.xml", &document(&body))]),
            "cv.docx",
        )
        .unwrap();
        assert_eq!(cv.format, CvFormat::Docx);
        assert_eq!(cv.text, "Ana Ruiz\n- Led R&D – 4 people\na b\nc");
        assert_eq!(cv.layout, CvLayout::default());
    }

    #[test]
    fn a_header_in_three_parts_keeps_them_apart() {
        let part =
            "<w:r><w:ptab w:relativeTo=\"margin\" w:alignment=\"center\" w:leader=\"none\"/></w:r>";
        let run = |text: &str| format!("<w:r><w:t>{text}</w:t></w:r>");
        let header = format!(
            "<w:hdr xmlns:w=\"w\"><w:p>{}{part}{}{part}{}</w:p></w:hdr>",
            run("Ana Ruiz"),
            run("ana@example.com"),
            run("07700 900142")
        );
        let file = archive(&[
            ("word/document.xml", &document(&paragraph("Experience"))),
            ("word/header1.xml", &header),
        ]);
        let cv = read(&file, "cv.docx").unwrap();
        assert_eq!(
            cv.layout.header_footer,
            "Ana Ruiz ana@example.com 07700 900142"
        );
        let found: Vec<String> = crate::review(&cv, None, 2026, &[])
            .findings
            .into_iter()
            .map(|finding| finding.code)
            .collect();
        assert!(found.contains(&"contact_in_header".to_owned()), "{found:?}");
        assert!(!found.contains(&"phone_missing".to_owned()), "{found:?}");
    }

    #[test]
    fn numbering_that_is_switched_off_is_no_bullet() {
        let with = |properties: &str| {
            format!("<w:p><w:pPr>{properties}</w:pPr><w:r><w:t>Line</w:t></w:r></w:p>")
        };
        let list =
            |id: u32| format!("<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"{id}\"/></w:numPr>");
        let style = "<w:pStyle w:val=\"ListBullet\"/>";
        for (properties, text) in [
            (list(1), "- Line"),
            (list(10), "- Line"),
            (list(0), "Line"),
            (style.to_owned(), "- Line"),
            (format!("{style}{}", list(0)), "Line"),
            // A tracked change that took the line out of a list, and one that put it in.
            (
                format!(
                    "<w:pPrChange w:id=\"1\"><w:pPr>{}</w:pPr></w:pPrChange>",
                    list(1)
                ),
                "Line",
            ),
            (
                format!(
                    "{}<w:pPrChange w:id=\"1\"><w:pPr>{}</w:pPr></w:pPrChange>",
                    list(1),
                    list(0)
                ),
                "- Line",
            ),
        ] {
            let file = archive(&[("word/document.xml", &document(&with(&properties)))]);
            assert_eq!(read(&file, "cv.docx").unwrap().text, text, "{properties}");
        }
    }

    #[test]
    fn finds_the_main_part_by_its_relation() {
        let relations = "<Relationships><Relationship Type=\"http://x/officeDocument\" Target=\"/word/document2.xml\"/></Relationships>";
        let file = archive(&[
            ("_rels/.rels", relations),
            ("word/document2.xml", &document(&paragraph("Here"))),
        ]);
        assert_eq!(read(&file, "cv.docx").unwrap().text, "Here");

        let sheet = relations.replace("word/document2", "xl/workbook");
        assert!(matches!(
            read(&archive(&[("_rels/.rels", &sheet)]), "cv.docx"),
            Err(CvError::Unsupported(_))
        ));
    }

    #[test]
    fn notes_tables_boxes_columns_portraits_and_headers() {
        let table = format!(
            "<w:tbl><w:tblGrid><w:gridCol/><w:gridCol/></w:tblGrid><w:tr><w:tc>{}</w:tc><w:tc>{}</w:tc></w:tr></w:tbl>",
            paragraph("2019"),
            paragraph("Nurse")
        );
        let text_box = format!(
            "<w:p><w:r><mc:AlternateContent><mc:Choice><wps:txbx><w:txbxContent>{0}</w:txbxContent></wps:txbx></mc:Choice><mc:Fallback><w:txbxContent>{0}</w:txbxContent></mc:Fallback></mc:AlternateContent></w:r></w:p>",
            paragraph("In a box")
        );
        let picture = "<w:p><w:r><w:drawing><wp:extent cx=\"1270000\" cy=\"1524000\"/><pic:pic/></w:drawing></w:r></w:p>";
        let body = format!("{picture}{table}{text_box}<w:sectPr><w:cols w:num=\"2\"/></w:sectPr>");
        let header = format!(
            "<w:hdr xmlns:w=\"w\">{}</w:hdr>",
            paragraph("ana@example.com")
        );
        let cv = read(
            &archive(&[
                ("word/document.xml", &document(&body)),
                ("word/header1.xml", &header),
            ]),
            "cv.docx",
        )
        .unwrap();
        assert_eq!(cv.text.matches("In a box").count(), 1);
        assert_eq!(
            cv.layout,
            CvLayout {
                columns: true,
                tables: 1,
                table_characters: 9,
                text_boxes: 1,
                portrait: true,
                header_footer: "ana@example.com".to_owned(),
                ..CvLayout::default()
            }
        );
    }

    #[test]
    fn a_zip_bomb_and_a_broken_archive_are_refused() {
        let filler = "x".repeat(30 * 1024 * 1024);
        let bomb = archive(&[("word/document.xml", &document(&paragraph(&filler)))]);
        assert!(bomb.len() < 200_000);
        assert_eq!(read(&bomb, "cv.docx"), Err(CvError::TooLarge));
        assert_eq!(read(b"PK\x03\x04broken", "cv.docx"), Err(CvError::Damaged));
        let cut = archive(&[("word/document.xml", "<w:document><w:p></w:x>")]);
        assert_eq!(read(&cut, "cv.docx"), Err(CvError::Damaged));
    }

    #[test]
    fn many_headers_share_one_limit() {
        let with_headers = |count: usize, header: &str| {
            let body = document(&paragraph("Ana Ruiz"));
            let names: Vec<String> = (0..count).map(|n| format!("word/header{n}.xml")).collect();
            let mut parts = vec![("word/document.xml", body.as_str())];
            parts.extend(names.iter().map(|name| (name.as_str(), header)));
            read(&archive(&parts), "cv.docx")
        };
        // Nothing in these is text, so only what they unpack to can stop them.
        let empty = format!("<w:hdr>{}</w:hdr>", "<w:x/>".repeat(1024 * 1024 / 2));
        assert!(with_headers(2, &empty).is_ok());
        assert_eq!(with_headers(9, &empty), Err(CvError::TooLarge));

        let long = format!("<w:hdr>{}</w:hdr>", paragraph(&"word ".repeat(20_000)));
        assert!(with_headers(2, &long).is_ok());
        assert_eq!(with_headers(4, &long), Err(CvError::TooLarge));
    }

    #[test]
    fn deep_nesting_is_only_slow_text() {
        let deep = format!("{}{}", "<w:p>".repeat(200_000), "</w:p>".repeat(200_000));
        assert_eq!(
            read(
                &archive(&[("word/document.xml", &document(&deep))]),
                "cv.docx"
            ),
            Err(CvError::Empty)
        );
    }
}
