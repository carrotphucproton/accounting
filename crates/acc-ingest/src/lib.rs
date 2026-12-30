//! Ingestion: file guard, private source copies and streaming workbook readers.

#![forbid(unsafe_code)]

mod dataset;
mod dates;
mod error;
mod guard;
mod raw;
mod reader;
mod xmlmeta;

pub use dataset::build_dataset;
pub use dates::{DateParts, serial_to_date};
pub use error::IngestError;
pub use guard::{Limits, ProjectDirs, SourceFormat, StoredSource, guard_and_store};
pub use raw::{
    CancelToken, CollectingSink, ParseReport, RawCell, RawSheet, RawSink, RawWorkbook, SheetMeta,
    SheetReport, SheetStatus, SheetVisibility,
};
pub use reader::{
    Capabilities, LegacyReader, OoxmlReader, WorkbookReader, date_for_cell, reader_for,
};

use acc_model as _;
