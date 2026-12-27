//! Writes a report as a PDF. Typst lays it out and tags it, from report.typ.

use std::fmt;
use std::sync::LazyLock;

use typst::diag::{FileError, FileResult, SourceDiagnostic};
use typst::foundations::{Bytes, Datetime, Duration, Smart};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Feature, Library, LibraryExt, World};
use typst_kit::fonts::{self, FontStore};
use typst_layout::PagedDocument;
use typst_pdf::{PdfOptions, PdfStandard, PdfStandards};

use crate::document::Document;
use crate::html::hidden;

const TEMPLATE: &str = include_str!("report.typ");
const LOGO: &str = include_str!("../../../src/logo.svg");
/// Used first, so that a report looks the same on every computer.
const FONTS: [&[u8]; 2] = [
    include_bytes!("../fonts/NotoSans-Regular.ttf"),
    include_bytes!("../fonts/NotoSans-Bold.ttf"),
];

/// Why a report could not be written as a PDF.
#[derive(Debug)]
pub struct PdfError(String);

impl fmt::Display for PdfError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "the PDF could not be made: {}", self.0)
    }
}

impl std::error::Error for PdfError {}

impl PdfError {
    fn new(errors: impl IntoIterator<Item = SourceDiagnostic>) -> Self {
        let messages = errors.into_iter().map(|error| error.message.to_string());
        Self(messages.collect::<Vec<_>>().join("; "))
    }
}

pub fn render(document: &Document) -> Result<Vec<u8>, PdfError> {
    let json = serde_json::to_string(document).map_err(|error| PdfError(error.to_string()))?;
    let world = Template {
        report: Bytes::from_string(clean(&json)),
    };
    let pages = typst::compile::<PagedDocument>(&world).output;
    let pages = pages.map_err(PdfError::new)?;
    let write = |standards: &[PdfStandard]| {
        let options = PdfOptions {
            creator: Smart::Custom(Some("OpenStage Track".into())),
            standards: PdfStandards::new(standards).expect("one standard can't be in conflict"),
            ..PdfOptions::default()
        };
        typst_pdf::pdf(&pages, &options)
    };
    // PDF/UA forbids characters that no font on this computer can show, and a
    // course may well use one. Such a report is still tagged.
    let pdf = write(&[PdfStandard::Ua_1]).or_else(|_| write(&[]));
    // Typst keeps its work for a next time that seldom comes.
    typst::comemo::evict(0);
    pdf.map_err(PdfError::new)
}

fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if hidden(c) { '\u{fffd}' } else { c })
        .collect()
}

/// The files, fonts and functions that report.typ can use: nothing from the
/// disk or the network except the computer's fonts.
struct Template {
    report: Bytes,
}

static LIBRARY: LazyLock<LazyHash<Library>> = LazyLock::new(|| {
    // For marking the first cell of a table row as its header.
    let features = [Feature::A11yExtras].into_iter().collect();
    LazyHash::new(Library::builder().with_features(features).build())
});

static FONT_STORE: LazyLock<FontStore> = LazyLock::new(|| {
    let mut store = FontStore::new();
    for data in FONTS {
        store.extend(Font::iter(Bytes::new(data)).map(|font| {
            let info = font.info().clone();
            (font, info)
        }));
    }
    // For the scripts that Noto Sans lacks.
    store.extend(fonts::system());
    store
});

static MAIN: LazyLock<Source> =
    LazyLock::new(|| Source::new(file("report.typ"), TEMPLATE.to_string()));

fn file(name: &str) -> FileId {
    let path = VirtualPath::new(name).expect("the name is a plain file name");
    RootedPath::new(VirtualRoot::Project, path).intern()
}

impl World for Template {
    fn library(&self) -> &LazyHash<Library> {
        &LIBRARY
    }

    fn book(&self) -> &LazyHash<FontBook> {
        FONT_STORE.book()
    }

    fn main(&self) -> FileId {
        MAIN.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == MAIN.id() {
            Ok(MAIN.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        match id.get().vpath().get_without_slash() {
            "report.json" => Ok(self.report.clone()),
            "logo.svg" => Ok(Bytes::new(LOGO.as_bytes())),
            _ => Err(FileError::AccessDenied),
        }
    }

    fn font(&self, index: usize) -> Option<Font> {
        FONT_STORE.font(index)
    }

    fn today(&self, _: Option<Duration>) -> Option<Datetime> {
        None
    }
}
