//! Scheduled event calendar loaded from a JSON or CSV file (`--events`).

use std::collections::HashSet;
use std::path::Path;

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::types::SurfaceCategory;

const FIELDS: [&str; 6] = [
    "event_id",
    "name",
    "category",
    "scheduled_at",
    "source",
    "affected_assets",
];

#[derive(Debug, Error)]
pub enum EventsError {
    #[error("events file {path}: {error}")]
    File {
        path: String,
        error: Box<EventsError>,
    },
    #[error("{0}")]
    Read(#[from] std::io::Error),
    #[error("use a .json or .csv file")]
    Extension,
    #[error("expected a JSON array of events: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Csv(#[from] csv::Error),
    #[error("the header row has no {0} column")]
    Column(&'static str),
    #[error("row {row}: {message}")]
    Row { row: usize, message: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScheduledEvent {
    pub event_id: String,
    pub name: String,
    pub category: SurfaceCategory,
    pub scheduled_at: DateTime<Utc>,
    pub source: String,
    pub affected_assets: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct EventCalendar {
    events: Vec<ScheduledEvent>,
    sha256: String,
}

#[derive(Debug)]
struct EventRow {
    event_id: String,
    name: String,
    category: String,
    scheduled_at: String,
    source: String,
    affected_assets: Vec<String>,
}

impl EventCalendar {
    pub fn load(path: &Path) -> Result<Self, EventsError> {
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        let parse = match extension.as_deref() {
            Some("json") => Self::from_json,
            Some("csv") => Self::from_csv,
            _ => return Err(in_file(path, EventsError::Extension)),
        };
        std::fs::read(path)
            .map_err(EventsError::from)
            .and_then(|bytes| parse(&bytes))
            .map_err(|e| in_file(path, e))
    }

    pub fn from_json(bytes: &[u8]) -> Result<Self, EventsError> {
        let values: Vec<Value> = serde_json::from_slice(bytes)?;
        Self::from_rows(values.iter().map(json_row), bytes)
    }

    pub fn from_csv(bytes: &[u8]) -> Result<Self, EventsError> {
        let mut reader = csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .flexible(true)
            .from_reader(bytes);
        let headers = reader.headers()?.clone();
        for field in FIELDS {
            if !headers.iter().any(|h| h == field) {
                return Err(EventsError::Column(field));
            }
        }
        let rows = reader.records().map(|record| {
            let record = record.map_err(|e| e.to_string())?;
            csv_row(&headers, &record)
        });
        Self::from_rows(rows, bytes)
    }

    fn from_rows(
        rows: impl Iterator<Item = Result<EventRow, String>>,
        bytes: &[u8],
    ) -> Result<Self, EventsError> {
        let mut ids = HashSet::new();
        let mut events = Vec::new();
        for (i, row) in rows.enumerate() {
            let event = row
                .and_then(validate)
                .and_then(|event| {
                    if ids.insert(event.event_id.clone()) {
                        Ok(event)
                    } else {
                        Err(format!("duplicate event_id '{}'", event.event_id))
                    }
                })
                .map_err(|message| EventsError::Row {
                    row: i + 1,
                    message,
                })?;
            events.push(event);
        }
        Ok(Self {
            events,
            sha256: format!("{:x}", Sha256::digest(bytes)),
        })
    }

    pub fn events(&self) -> &[ScheduledEvent] {
        &self.events
    }

    pub fn sha256(&self) -> &str {
        &self.sha256
    }
}

fn in_file(path: &Path, error: EventsError) -> EventsError {
    EventsError::File {
        path: path.display().to_string(),
        error: Box::new(error),
    }
}

fn json_row(value: &Value) -> Result<EventRow, String> {
    let object = value
        .as_object()
        .ok_or_else(|| format!("must be an object with the fields {}", FIELDS.join(", ")))?;
    let field = |key: &str| object.get(key).ok_or_else(|| format!("{key} is missing"));
    let text = |key: &str| {
        field(key)?
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| format!("{key} must be text in quotes"))
    };
    Ok(EventRow {
        event_id: text("event_id")?,
        name: text("name")?,
        category: text("category")?,
        scheduled_at: text("scheduled_at")?,
        source: text("source")?,
        affected_assets: field("affected_assets")?
            .as_array()
            .and_then(|assets| {
                assets
                    .iter()
                    .map(|a| a.as_str().map(str::to_string))
                    .collect()
            })
            .ok_or("affected_assets must be a list of names, such as [\"USD\"]")?,
    })
}

fn csv_row(headers: &csv::StringRecord, record: &csv::StringRecord) -> Result<EventRow, String> {
    if record.len() > headers.len() {
        return Err(format!(
            "has {} cells but the header has {}; put a value that contains a comma in double quotes",
            record.len(),
            headers.len()
        ));
    }
    let text = |key: &str| {
        headers
            .iter()
            .position(|h| h == key)
            .and_then(|i| record.get(i))
            .map(str::to_string)
            .ok_or_else(|| format!("{key} is missing"))
    };
    Ok(EventRow {
        event_id: text("event_id")?,
        name: text("name")?,
        category: text("category")?,
        scheduled_at: text("scheduled_at")?,
        source: text("source")?,
        affected_assets: text("affected_assets")?
            .split(';')
            .map(str::trim)
            .filter(|a| !a.is_empty())
            .map(str::to_string)
            .collect(),
    })
}

pub fn parse_utc(field: &str, value: &str) -> Result<DateTime<Utc>, String> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .filter(|t| t.offset().local_minus_utc() == 0)
        .map(|t| t.with_timezone(&Utc))
        .ok_or_else(|| {
            format!("{field} '{value}' is not a UTC RFC 3339 time such as 2027-01-13T13:30:00Z")
        })
}

fn validate(row: EventRow) -> Result<ScheduledEvent, String> {
    for (field, value) in [
        ("event_id", &row.event_id),
        ("name", &row.name),
        ("source", &row.source),
    ] {
        if value.trim().is_empty() {
            return Err(format!("{field} is empty"));
        }
    }
    let category = SurfaceCategory::ALL
        .into_iter()
        .find(|c| c.as_str() == row.category)
        .ok_or_else(|| {
            format!(
                "unknown category '{}'; use one of {}",
                row.category,
                SurfaceCategory::ALL.map(|c| c.as_str()).join(", ")
            )
        })?;
    let scheduled_at = parse_utc("scheduled_at", &row.scheduled_at)?;
    Ok(ScheduledEvent {
        event_id: row.event_id,
        name: row.name,
        category,
        scheduled_at,
        source: row.source,
        affected_assets: row.affected_assets,
    })
}
