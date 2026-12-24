//! How a PDF file is written besides its pages: whether it is an archive, its version, and what it says of itself. The writer is
//! the render crate's (`pdf`).

use serde::{Deserialize, Serialize};

/// Which archive standard a file keeps to. The `a` levels (tagged, for accessibility) are not offered: a drawing has no
/// reading order to tag.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Archive {
    /// An ordinary PDF.
    #[default]
    None,
    /// PDF/A-1b (ISO 19005-1): PDF 1.4, nothing see-through (a picture's clear parts are made white).
    A1b,
    /// PDF/A-2b (ISO 19005-2), the usual archive: PDF 1.7.
    A2b,
    /// PDF/A-2u: 2b, every letter mapped to Unicode (a drawing's letters are strokes, so the same file).
    A2u,
    /// PDF/A-3b (ISO 19005-3): 2b, and files may be attached.
    A3b,
    /// PDF/A-4 (ISO 19005-4): PDF 2.0.
    A4,
}

impl Archive {
    pub const ALL: [Archive; 6] = [Archive::None, Archive::A1b, Archive::A2b, Archive::A2u, Archive::A3b, Archive::A4];

    pub fn label(self) -> &'static str {
        match self {
            Archive::None => "None",
            Archive::A1b => "PDF/A-1b",
            Archive::A2b => "PDF/A-2b",
            Archive::A2u => "PDF/A-2u",
            Archive::A3b => "PDF/A-3b",
            Archive::A4 => "PDF/A-4",
        }
    }
}

/// The PDF version of a file that isn't an archive (an archive's is its standard's).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Version {
    #[serde(rename = "1.4")]
    V14,
    #[serde(rename = "1.5")]
    V15,
    #[serde(rename = "1.6")]
    V16,
    #[default]
    #[serde(rename = "1.7")]
    V17,
    #[serde(rename = "2.0")]
    V20,
}

impl Version {
    pub const ALL: [Version; 5] = [Version::V14, Version::V15, Version::V16, Version::V17, Version::V20];

    pub fn label(self) -> &'static str {
        match self {
            Version::V14 => "1.4",
            Version::V15 => "1.5",
            Version::V16 => "1.6",
            Version::V17 => "1.7",
            Version::V20 => "2.0",
        }
    }
}

/// How a PDF file is written, besides its pages.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub archive: Archive,
    /// Ignored for an archive, which has its standard's.
    pub version: Version,
    /// Each page a picture at the page setup's resolution instead of lines: for a printer or a reader that struggles
    /// with a big drawing, or a file nobody should take the lines out of.
    pub raster: bool,
    /// On a drawing tiled across pages, a hairline in the margin at each edge that meets another page: where to cut it.
    pub cut_marks: bool,
    /// The document's title (none, the first page's bookmark or the file's name), author, subject and keywords.
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Vec<String>,
    /// When it was made, seconds since 1970 (UTC); none, no date.
    pub created: Option<u64>,
}
