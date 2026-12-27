//! `pdf`'s tests that drive the Session (moved out of `pdf.rs`).

use crate::geom::P2;
use crate::prim::Prim;

use crate::engine::Session;
use crate::pdf::*;
use crate::render::Drawing;

#[test]
fn the_cross_reference_table_points_at_every_object() {
    let mut s = Session::new();
    s.script(r#"wall {"points": [[0,0],[8000,0],[8000,6000],[0,6000]], "closed": true}"#).unwrap();
    let d = crate::render::plan(&s.model, 100000, 400, 300);
    let bytes = pdf(&[(&d, P2(80.0, 60.0)), (&d, P2(80.0, 60.0))]);
    let tail = String::from_utf8_lossy(&bytes[bytes.len() - 40..]).to_string();
    let start: usize = tail.split("startxref\n").nth(1).unwrap().lines().next().unwrap().parse().unwrap();
    let table = String::from_utf8_lossy(&bytes[start..]).to_string();
    let mut lines = table.lines().skip(1);
    let count: usize = lines.next().unwrap().split(' ').nth(1).unwrap().parse().unwrap();
    let what = "the free entry, the catalog, the pages, the information and the metadata, and a page, its resources and its contents twice";
    assert_eq!(count, 1 + 4 + 2 * 3, "{what}");
    for (n, entry) in lines.skip(1).take(count - 1).enumerate() {
        let offset: usize = entry[..10].parse().unwrap();
        let head = format!("{} 0 obj", n + 1);
        assert!(bytes[offset..].starts_with(head.as_bytes()), "object {} isn't at {offset}", n + 1);
    }
    assert!(bytes.trim_ascii_end().ends_with(b"%%EOF"));
}

fn house() -> Drawing {
    let mut s = Session::new();
    s.script(r#"wall {"points": [[0,0],[8000,0],[8000,6000],[0,6000]], "closed": true}"#).unwrap();
    crate::render::plan(&s.model, 100000, 400, 300)
}

#[test]
fn a_file_of_two_pages_has_both_and_a_bookmark_each() {
    let d = house();
    let mut pages = vec![Page::new(&d, P2(80.0, 60.0)), Page::new(&d, P2(80.0, 60.0))];
    pages[0].title = Some("One".into());
    pages[1].title = Some("Two".into());
    let bytes = document(&pages, &Settings::default()).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(bytes.starts_with(b"%PDF-1.7"));
    assert_eq!(text.matches("/Type/Page/").count(), 2);
    assert!(text.contains("/Outlines"));
}

#[test]
fn an_archive_is_written_as_one_with_its_metadata_and_colour_profile() {
    let d = house();
    for (archive, version, part) in [
        (Archive::A1b, "%PDF-1.4", "<pdfaid:part>1</pdfaid:part>"),
        (Archive::A2b, "%PDF-1.7", "<pdfaid:part>2</pdfaid:part>"),
        (Archive::A3b, "%PDF-1.7", "<pdfaid:part>3</pdfaid:part>"),
        (Archive::A4, "%PDF-2.0", "<pdfaid:part>4</pdfaid:part>"),
    ] {
        let settings = Settings { archive, title: Some("Plan".into()), created: Some(1_700_000_000), ..Settings::default() };
        let bytes = document(&[Page::new(&d, P2(80.0, 60.0))], &settings).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(bytes.starts_with(version.as_bytes()), "{archive:?}");
        assert!(text.contains(part), "{archive:?} says it is one in its XMP");
        assert!(text.contains("/OutputIntents"), "{archive:?} has an output intent");
    }
}

#[test]
fn a_picture_with_clear_parts_keeps_its_mask_but_not_in_pdf_a_1() {
    let mut d = Drawing::new(crate::prim::View { angle: 0.0, scale: 1.0, cx: 0.0, cy: 0.0, width: 10, height: 10 });
    d.push(Prim::Image { at: (0.0, 0.0), width: 2, height: 1, rgba: vec![255, 0, 0, 255, 0, 0, 0, 0], ink: false });
    let mask = |archive| {
        let bytes = document(&[Page::new(&d, P2(10.0, 10.0))], &Settings { archive, ..Settings::default() }).unwrap();
        bytes.windows(6).any(|w| w == b"/SMask")
    };
    assert!(mask(Archive::None));
    assert!(!mask(Archive::A1b));
}

#[test]
fn cut_marks_and_a_page_made_a_picture() {
    let d = house();
    let mut page = Page::new(&d, P2(80.0, 60.0));
    page.marks = vec![[P2(10.0, 0.0), P2(10.0, 8.0)]];
    page.picture = Some((2, 2, vec![255; 16]));
    let bytes = document_with(&[page], &Settings::default(), false).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/Subtype/Image"));
    assert!(text.contains("0 w"), "the marks are hairlines");
    assert_eq!(text.lines().filter(|l| *l == "S").count(), 1, "the drawing isn't drawn as lines too");
}
