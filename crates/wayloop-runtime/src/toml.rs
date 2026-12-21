//! TOML text into a JSON document with the line of each value and the values that have no JSON
//! form (SPEC-0004 R34; plan, D8).
//!
//! The parser of the toml-rs project (`toml_parser`, TOML 1.1) gives events with their span;
//! this module builds the JSON value from them, so that the rules of R34 hold:
//!
//! - Tables follow TOML: a `[table]` header defines a table once, a `[[table]]` header appends
//!   a table to an array of tables, a dotted key defines the tables it names, and an inline
//!   table or an array written as a value is complete when it closes. A key given twice, a table
//!   defined twice, a header over a table defined by dotted keys and a dotted key over a table
//!   defined by a header, an array or an inline table are refused with the line of the key.
//! - Nesting is bounded by [`MAX_NESTING`]: the root is level 1, and each table and array adds
//!   one level. The receiver of the events stops the parser at an array or an inline table
//!   beyond it (`EventReceiver::array_open`, `EventReceiver::inline_table_open`), so that a
//!   file nested deeper never makes the parser recurse further.
//! - The document is counted in bytes, an estimate of its memory, against a room the caller
//!   gives, at most [`MAX_DOCUMENT_BYTES`](wayloop_core::artifacts::locations::MAX_DOCUMENT_BYTES):
//!   the text of every key and string, the pointer of every value given a line, and
//!   [`VALUE_COST_BYTES`] for every value and every line. A document beyond it is refused before
//!   the value that crosses it is kept.
//! - A value that has no JSON form, a date, a time, a date-time, `nan` or `inf`, is not decided
//!   on: it is listed with its pointer and its TOML type in [`Parsed::foreign`], keeps its
//!   line, and is left out of the document; an element of an array is written as null, so that
//!   the pointers of the elements after it do not move. The core refuses each with
//!   `config_schema` and the reason `type`. The calendar of a date is not checked: the core
//!   refuses every date anyway.
//! - An integer is a 64-bit integer, as TOML defines it; a float beyond a double is refused.
//! - Memory: besides the counted document, parsing holds the tokens of the text and the events
//!   of the parser at once, each a few machine words, at most one of each per byte of the file.
//!   For a file of `MAX_FILE_BYTES` that is at most about six times `MAX_DOCUMENT_BYTES`, held
//!   only while the file is parsed and linear in its size; the tokens are dropped before the
//!   document is built.
//!
//! The line of a member of a table is the line of its key, the line of a table of an array of
//! tables the line of its header, and the line of an element of an array the line where it
//! starts. A refusal gives the line of the fault and a message for a person, which the core
//! reports as a `syntax` error of the file, or a `length` error for the bound of the document.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use serde_json::{Map, Number, Value};
use toml_parser::decoder::ScalarKind;
use toml_parser::parser::{Event, EventKind, EventReceiver, ValidateWhitespace, parse_document};
use toml_parser::{ErrorSink, Source, Span};
use wayloop_core::Pointer;
use wayloop_core::artifacts::locations::{MAX_NESTING, VALUE_COST_BYTES};
use wayloop_core::command::bounds::counted_bytes;
use wayloop_schemas::config::{ForeignValue, TomlType};
use wayloop_schemas::validate::{Lines, ParseError, ReadBound};

use crate::refusal::{beyond_bound, fault, line, quoted};

/// A parsed TOML file: its document, the line of each of its values, and the values without a
/// JSON form.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Parsed {
    pub(crate) document: Map<String, Value>,
    pub(crate) lines: Lines,
    pub(crate) foreign: Vec<ForeignValue>,
}

/// The document of the TOML `text`, with the line of each value, taking at most `room` bytes
/// as counted; or the line and the reason it is refused.
pub(crate) fn parse(text: &str, room: usize) -> Result<Parsed, ParseError> {
    let source = Source::new(text);
    let places = Places::new(text);
    let tokens = source.lex().into_vec();
    let mut receiver = Receiver::default();
    let mut errors: Vec<toml_parser::ParseError> = Vec::new();
    {
        let mut validated = ValidateWhitespace::new(&mut receiver, source);
        parse_document(&tokens, &mut validated, &mut errors);
    }
    // The tokens are no longer needed: the events hold their spans.
    drop(tokens);
    if let Some(span) = receiver.stopped {
        return Err(nested(places.line(span.start())));
    }
    if let Some(error) = errors.first() {
        let at = error
            .unexpected()
            .or_else(|| error.context())
            .map_or(1, |span| places.line(span.start()));
        return Err(invalid(at, error));
    }
    let mut builder = Builder {
        source,
        places: &places,
        events: &receiver.events,
        next: 0,
        root: Table::default(),
        current: Vec::new(),
        current_bytes: 0,
        counted: 0,
        room,
    };
    builder.document()?;
    builder.finish()
}

/// The receiver of the events: keeps every event but whitespace, comments and line breaks, and
/// stops the parser at an array or an inline table nested beyond [`MAX_NESTING`].
#[derive(Debug, Default)]
struct Receiver {
    events: Vec<Event>,
    /// The arrays and inline tables open around the next event.
    depth: usize,
    /// Where the parser was stopped, if it was.
    stopped: Option<Span>,
}

impl Receiver {
    fn keep(&mut self, kind: EventKind, span: Span) {
        self.events.push(Event::new_unchecked(kind, None, span));
    }

    /// Whether the parser may enter an array or an inline table that opens at `span`: an array
    /// or an inline table `depth` levels down in a value is at least at level `depth + 1`, the
    /// root and one key above it.
    fn open(&mut self, kind: EventKind, span: Span) -> bool {
        self.depth = self.depth.saturating_add(1);
        if self.depth.saturating_add(1) > MAX_NESTING {
            self.stopped.get_or_insert(span);
            return false;
        }
        self.keep(kind, span);
        true
    }

    fn close(&mut self, kind: EventKind, span: Span) {
        self.depth = self.depth.saturating_sub(1);
        if self.stopped.is_none() {
            self.keep(kind, span);
        }
    }
}

impl EventReceiver for Receiver {
    fn std_table_open(&mut self, span: Span, _: &mut dyn ErrorSink) {
        self.keep(EventKind::StdTableOpen, span);
    }
    fn std_table_close(&mut self, span: Span, _: &mut dyn ErrorSink) {
        self.keep(EventKind::StdTableClose, span);
    }
    fn array_table_open(&mut self, span: Span, _: &mut dyn ErrorSink) {
        self.keep(EventKind::ArrayTableOpen, span);
    }
    fn array_table_close(&mut self, span: Span, _: &mut dyn ErrorSink) {
        self.keep(EventKind::ArrayTableClose, span);
    }
    fn inline_table_open(&mut self, span: Span, _: &mut dyn ErrorSink) -> bool {
        self.open(EventKind::InlineTableOpen, span)
    }
    fn inline_table_close(&mut self, span: Span, _: &mut dyn ErrorSink) {
        self.close(EventKind::InlineTableClose, span);
    }
    fn array_open(&mut self, span: Span, _: &mut dyn ErrorSink) -> bool {
        self.open(EventKind::ArrayOpen, span)
    }
    fn array_close(&mut self, span: Span, _: &mut dyn ErrorSink) {
        self.close(EventKind::ArrayClose, span);
    }
    fn simple_key(
        &mut self,
        span: Span,
        kind: Option<toml_parser::decoder::Encoding>,
        _: &mut dyn ErrorSink,
    ) {
        self.events
            .push(Event::new_unchecked(EventKind::SimpleKey, kind, span));
    }
    fn key_sep(&mut self, span: Span, _: &mut dyn ErrorSink) {
        self.keep(EventKind::KeySep, span);
    }
    fn key_val_sep(&mut self, span: Span, _: &mut dyn ErrorSink) {
        self.keep(EventKind::KeyValSep, span);
    }
    fn scalar(
        &mut self,
        span: Span,
        kind: Option<toml_parser::decoder::Encoding>,
        _: &mut dyn ErrorSink,
    ) {
        self.events
            .push(Event::new_unchecked(EventKind::Scalar, kind, span));
    }
    fn value_sep(&mut self, span: Span, _: &mut dyn ErrorSink) {
        self.keep(EventKind::ValueSep, span);
    }
    fn error(&mut self, span: Span, _: &mut dyn ErrorSink) {
        self.keep(EventKind::Error, span);
    }
}

/// The lines of a text: the offset of every line break, found in one scan, so that the line of
/// an offset is a binary search.
#[derive(Debug)]
struct Places {
    breaks: Vec<usize>,
}

impl Places {
    fn new(text: &str) -> Self {
        let breaks = text
            .bytes()
            .enumerate()
            .filter_map(|(i, b)| (b == b'\n').then_some(i))
            .collect();
        Self { breaks }
    }

    /// The line of the byte at `offset`, counted from 1.
    fn line(&self, offset: usize) -> usize {
        self.breaks
            .partition_point(|b| *b < offset)
            .saturating_add(1)
    }
}

/// A table being built, with what TOML needs to know of how it was defined.
#[derive(Debug, Default)]
struct Table {
    members: BTreeMap<String, Member>,
    /// Created as a parent of a header or of a dotted key, not defined by a header of its own.
    implicit: bool,
    /// Defined by a dotted key.
    dotted: bool,
    /// Written as an inline table: complete.
    inline: bool,
}

/// A value of a table or an array, with its line.
#[derive(Debug)]
struct Member {
    node: Node,
    line: usize,
}

#[derive(Debug)]
enum Node {
    Table(Table),
    /// An array, and whether it is an array of tables, which a `[[table]]` header extends.
    Array(Vec<Member>, bool),
    Value(Value),
    Foreign(TomlType),
}

/// A value built, with the levels it adds.
#[derive(Debug)]
struct Valued {
    member: Member,
    depth: usize,
}

/// A key as written, with the line of its first segment.
type Key = (String, usize);

struct Builder<'a, 's> {
    source: Source<'s>,
    places: &'a Places,
    events: &'a [Event],
    next: usize,
    root: Table,
    /// The keys of the header of the table that key-value pairs go to; empty for the root.
    current: Vec<String>,
    /// The counted bytes of the path of `current`, which every pair placed under it walks and
    /// counts, so that the work of a long header with many pairs stays within the room.
    current_bytes: usize,
    counted: usize,
    room: usize,
}

impl Builder<'_, '_> {
    fn peek(&self) -> Option<Event> {
        self.events.get(self.next).copied()
    }

    fn take(&mut self) -> Option<Event> {
        let event = self.peek();
        self.next = self.next.saturating_add(1);
        event
    }

    fn line(&self, event: &Event) -> usize {
        self.places.line(event.span().start())
    }

    /// The line of the next event, or of the end of the text.
    fn here(&self) -> usize {
        self.peek().map_or_else(
            || self.places.breaks.len().saturating_add(1),
            |e| self.line(&e),
        )
    }

    /// Counts one value or entry and `text` bytes, refusing more counted bytes than the room.
    fn count(&mut self, text: usize, at: usize) -> Result<(), ParseError> {
        self.count_bytes(counted_bytes(1, text), at)
    }

    /// Counts `bytes` counted bytes, refusing more counted bytes than the room.
    fn count_bytes(&mut self, bytes: usize, at: usize) -> Result<(), ParseError> {
        self.counted = self.counted.saturating_add(bytes);
        if self.counted > self.room {
            return Err(beyond_bound(
                at,
                format!(
                    "the document would take more than {} counted bytes, an estimate of its \
                     memory: its text, the pointers of its lines and {VALUE_COST_BYTES} bytes \
                     for each value and line",
                    self.room
                ),
                ReadBound::Document,
            ));
        }
        Ok(())
    }

    /// Every statement of the document: headers and key-value pairs.
    fn document(&mut self) -> Result<(), ParseError> {
        while let Some(event) = self.take() {
            let at = self.line(&event);
            match event.kind() {
                EventKind::StdTableOpen => {
                    let keys = self.keys(EventKind::StdTableClose)?;
                    self.header(keys, false, at)?;
                }
                EventKind::ArrayTableOpen => {
                    let keys = self.keys(EventKind::ArrayTableClose)?;
                    self.header(keys, true, at)?;
                }
                EventKind::SimpleKey => {
                    self.next = self.next.saturating_sub(1);
                    let keys = self.keys(EventKind::KeyValSep)?;
                    let path = core::mem::take(&mut self.current);
                    let placed = self.key_value_at(&path, &keys);
                    self.current = path;
                    placed?;
                }
                _ => {
                    return Err(fault(
                        at,
                        "a statement is neither a header nor a key-value pair",
                    ));
                }
            }
        }
        Ok(())
    }

    /// The segments of a key up to the event `end`, each decoded, with its line.
    fn keys(&mut self, end: EventKind) -> Result<Vec<Key>, ParseError> {
        let mut keys = Vec::new();
        while let Some(event) = self.take() {
            let at = self.line(&event);
            match event.kind() {
                EventKind::SimpleKey => {
                    let raw = self
                        .source
                        .get(event)
                        .ok_or_else(|| fault(at, "a key lies outside the file"))?;
                    let mut key: Cow<'_, str> = Cow::Borrowed("");
                    let mut errors: Vec<toml_parser::ParseError> = Vec::new();
                    raw.decode_key(&mut key, &mut errors);
                    if let Some(error) = errors.first() {
                        return Err(invalid(at, error));
                    }
                    self.count(key.len(), at)?;
                    keys.push((key.into_owned(), at));
                }
                EventKind::KeySep => {}
                kind if kind == end && !keys.is_empty() => return Ok(keys),
                _ => break,
            }
        }
        Err(fault(self.here(), "a key is not complete"))
    }

    /// The table that a `[table]` or `[[table]]` header names, defined or appended (TOML 1.1).
    fn header(&mut self, keys: Vec<Key>, array: bool, at: usize) -> Result<(), ParseError> {
        let Some(((last, key_at), parents)) = keys.split_last() else {
            return Err(fault(at, "a header names no table"));
        };
        let (parent, level) = descend(&mut self.root, 1, parents, false)?;
        let level = level.saturating_add(if array { 2 } else { 1 });
        if level > MAX_NESTING {
            return Err(nested(*key_at));
        }
        let defined = Table::default();
        match parent.members.entry(last.clone()) {
            Entry::Vacant(entry) => {
                let node = if array {
                    let table = Member {
                        node: Node::Table(defined),
                        line: at,
                    };
                    Node::Array(vec![table], true)
                } else {
                    Node::Table(defined)
                };
                entry.insert(Member { node, line: at });
            }
            Entry::Occupied(mut entry) => match (&mut entry.get_mut().node, array) {
                (Node::Table(table), false) if table.implicit && !table.dotted && !table.inline => {
                    table.implicit = false;
                }
                (Node::Array(items, true), true) => items.push(Member {
                    node: Node::Table(defined),
                    line: at,
                }),
                _ => return Err(twice(last, *key_at)),
            },
        }
        self.count(0, at)?;
        self.current_bytes = keys.iter().fold(0usize, |total, (key, _)| {
            total.saturating_add(counted_bytes(1, key.len()))
        });
        self.current = keys.into_iter().map(|(key, _)| key).collect();
        Ok(())
    }

    /// The key-value pair whose key is `keys`, its value next, in the table of the header
    /// `path`.
    fn key_value_at(&mut self, path: &[String], keys: &[Key]) -> Result<(), ParseError> {
        let at = keys.first().map_or_else(|| self.here(), |(_, at)| *at);
        // The pair walks the path of its header: its bytes are counted for every pair.
        self.count_bytes(self.current_bytes, at)?;
        let headed: Vec<Key> = path.iter().map(|key| (key.clone(), at)).collect();
        let value = self.value()?;
        let (table, level) = descend(&mut self.root, 1, &headed, false)?;
        place(table, level, keys, value)?;
        Ok(())
    }

    /// The next value: a scalar, an array or an inline table, with the line where it starts and
    /// the levels it adds (0 for a scalar, one for each table or array down to its deepest
    /// value).
    fn value(&mut self) -> Result<Valued, ParseError> {
        let Some(event) = self.take() else {
            return Err(fault(self.here(), "a key has no value"));
        };
        let at = self.line(&event);
        let mut depth = 0;
        let node = match event.kind() {
            EventKind::Scalar => self.scalar(event, at)?,
            EventKind::ArrayOpen => {
                let mut items = Vec::new();
                let mut deepest = 0;
                loop {
                    match self.peek().map(|e| e.kind()) {
                        Some(EventKind::ArrayClose) => {
                            self.next = self.next.saturating_add(1);
                            break;
                        }
                        Some(EventKind::ValueSep) => {
                            self.next = self.next.saturating_add(1);
                        }
                        Some(_) => {
                            let item = self.value()?;
                            deepest = deepest.max(item.depth);
                            items.push(item.member);
                        }
                        None => return Err(fault(self.here(), "an array is not closed")),
                    }
                }
                depth = deepest.saturating_add(1);
                Node::Array(items, false)
            }
            EventKind::InlineTableOpen => {
                let mut table = Table::default();
                // The inline table is level 1 of its own values.
                let mut deepest = 1;
                loop {
                    match self.peek().map(|e| e.kind()) {
                        Some(EventKind::InlineTableClose) => {
                            self.next = self.next.saturating_add(1);
                            break;
                        }
                        Some(EventKind::ValueSep) => {
                            self.next = self.next.saturating_add(1);
                        }
                        Some(EventKind::SimpleKey) => {
                            let keys = self.keys(EventKind::KeyValSep)?;
                            let value = self.value()?;
                            // The level is checked when the inline table is placed.
                            deepest = deepest.max(place(&mut table, 1, &keys, value)?);
                        }
                        _ => return Err(fault(self.here(), "an inline table is not closed")),
                    }
                }
                table.inline = true;
                depth = deepest;
                Node::Table(table)
            }
            _ => return Err(fault(at, "a key has no value")),
        };
        self.count(0, at)?;
        Ok(Valued {
            member: Member { node, line: at },
            depth,
        })
    }

    /// The value of the scalar `event` at line `at`.
    fn scalar(&mut self, event: Event, at: usize) -> Result<Node, ParseError> {
        let raw = self
            .source
            .get(event)
            .ok_or_else(|| fault(at, "a value lies outside the file"))?;
        let mut text: Cow<'_, str> = Cow::Borrowed("");
        let mut errors: Vec<toml_parser::ParseError> = Vec::new();
        let kind = raw.decode_scalar(&mut text, &mut errors);
        if let Some(error) = errors.first() {
            return Err(invalid(at, error));
        }
        Ok(match kind {
            ScalarKind::String => {
                self.count(text.len(), at)?;
                Node::Value(Value::String(text.into_owned()))
            }
            ScalarKind::Boolean(b) => Node::Value(Value::Bool(b)),
            ScalarKind::Integer(radix) => {
                let n = i64::from_str_radix(&text, radix.value()).map_err(|_| {
                    fault(
                        at,
                        format!(
                            "the integer {} is beyond the range of a 64-bit integer",
                            quoted(raw.as_str())
                        ),
                    )
                })?;
                Node::Value(Value::Number(n.into()))
            }
            ScalarKind::Float => {
                let unsigned = text.trim_start_matches(['+', '-']);
                if unsigned == "inf" || unsigned == "nan" {
                    Node::Foreign(TomlType::Float)
                } else {
                    let number = text
                        .parse::<f64>()
                        .ok()
                        .and_then(Number::from_f64)
                        .ok_or_else(|| {
                            fault(
                                at,
                                format!(
                                    "the number {} is beyond the range of a double",
                                    quoted(raw.as_str())
                                ),
                            )
                        })?;
                    Node::Value(Value::Number(number))
                }
            }
            ScalarKind::DateTime => Node::Foreign(date_time(raw.as_str())),
        })
    }

    /// The document built: the root table written as JSON, with the lines and the values
    /// without a JSON form.
    fn finish(mut self) -> Result<Parsed, ParseError> {
        let mut written = Written::default();
        let root = core::mem::take(&mut self.root);
        let mut document = Map::new();
        for (key, member) in root.members {
            let pointer = Pointer::root().join(&key);
            if let Some(value) = self.write(member, &pointer, &mut written)? {
                document.insert(key, value);
            }
        }
        Ok(Parsed {
            document,
            lines: Lines(written.lines),
            foreign: written.foreign,
        })
    }

    /// `member` at `pointer` written as JSON, its line recorded and counted; none for a value
    /// without a JSON form, which is listed instead. Its depth is bounded by [`MAX_NESTING`],
    /// checked as the tables and arrays were built.
    fn write(
        &mut self,
        member: Member,
        pointer: &Pointer,
        written: &mut Written,
    ) -> Result<Option<Value>, ParseError> {
        self.count(pointer.as_str().len(), member.line)?;
        written.lines.insert(pointer.clone(), line(member.line));
        Ok(match member.node {
            Node::Value(value) => Some(value),
            Node::Foreign(toml_type) => {
                written.foreign.push(ForeignValue {
                    pointer: pointer.clone(),
                    toml_type,
                });
                None
            }
            Node::Table(table) => {
                let mut members = Map::new();
                for (key, member) in table.members {
                    let below = pointer.join(&key);
                    if let Some(value) = self.write(member, &below, written)? {
                        members.insert(key, value);
                    }
                }
                Some(Value::Object(members))
            }
            Node::Array(items, _) => {
                let mut values = Vec::with_capacity(items.len());
                for (i, item) in items.into_iter().enumerate() {
                    let below = pointer.join_index(i);
                    // An element without a JSON form is written as null, so that the elements
                    // after it keep their pointers.
                    values.push(self.write(item, &below, written)?.unwrap_or(Value::Null));
                }
                Some(Value::Array(values))
            }
        })
    }
}

/// What writing the document gives beside it.
#[derive(Debug, Default)]
struct Written {
    lines: BTreeMap<Pointer, wayloop_schemas::value::Line>,
    foreign: Vec<ForeignValue>,
}

/// The table that `keys` name below `table`, at `level`, each created when it does not exist
/// as a table `dotted` or not, with its level; through an array of tables to its last table.
/// A key that holds a value, an inline table or, for a dotted key, an array or a table defined
/// by a header cannot be extended.
fn descend<'t>(
    mut table: &'t mut Table,
    mut level: usize,
    keys: &[Key],
    dotted: bool,
) -> Result<(&'t mut Table, usize), ParseError> {
    for (key, at) in keys {
        level = level.saturating_add(1);
        if level > MAX_NESTING {
            return Err(nested(*at));
        }
        let member = table.members.entry(key.clone()).or_insert_with(|| Member {
            node: Node::Table(Table {
                implicit: true,
                dotted,
                ..Table::default()
            }),
            line: *at,
        });
        table = match &mut member.node {
            Node::Table(child) if child.inline => return Err(extended(key, *at)),
            Node::Table(child) if dotted && !child.implicit => return Err(twice(key, *at)),
            Node::Table(child) => {
                child.dotted |= dotted;
                child
            }
            Node::Array(items, true) if !dotted => {
                level = level.saturating_add(1);
                match items.last_mut() {
                    Some(Member {
                        node: Node::Table(last),
                        ..
                    }) => last,
                    _ => return Err(extended(key, *at)),
                }
            }
            _ => return Err(extended(key, *at)),
        };
    }
    Ok((table, level))
}

/// Places `value` at the dotted key `keys` of `table`, a table at `level`, and gives the deepest
/// level it reaches; a key given twice, and a value beyond [`MAX_NESTING`], are refused.
fn place(
    table: &mut Table,
    level: usize,
    keys: &[Key],
    value: Valued,
) -> Result<usize, ParseError> {
    let Some(((last, at), parents)) = keys.split_last() else {
        return Ok(level);
    };
    let (parent, level) = descend(table, level, parents, true)?;
    let deepest = level.saturating_add(value.depth);
    if deepest > MAX_NESTING {
        return Err(nested(*at));
    }
    match parent.members.entry(last.clone()) {
        Entry::Vacant(entry) => {
            entry.insert(Member {
                node: value.member.node,
                line: *at,
            });
            Ok(deepest)
        }
        Entry::Occupied(_) => Err(twice(last, *at)),
    }
}

/// The TOML type of a date, a time or a date-time written as `text`.
fn date_time(text: &str) -> TomlType {
    let has_date = text.get(4..5) == Some("-");
    let time = text.get(10..).unwrap_or_default();
    if !has_date {
        TomlType::LocalTime
    } else if time.is_empty() {
        TomlType::LocalDate
    } else if time.ends_with(['Z', 'z']) || time.get(1..).is_some_and(|t| t.contains(['+', '-'])) {
        TomlType::OffsetDateTime
    } else {
        TomlType::LocalDateTime
    }
}

/// The refusal at line `at` of text that is not TOML, with what the parser reported; the core
/// says that the file is not valid TOML.
fn invalid(at: usize, error: &toml_parser::ParseError) -> ParseError {
    fault(at, quoted(error.description()))
}

/// The refusal of a value nested beyond [`MAX_NESTING`] at line `at`.
fn nested(at: usize) -> ParseError {
    fault(
        at,
        format!("the values are nested deeper than {MAX_NESTING} levels"),
    )
}

/// The refusal of a key or a table defined twice.
fn twice(key: &str, at: usize) -> ParseError {
    fault(at, format!("the key {} is defined twice", quoted(key)))
}

/// The refusal of a key that holds a value which cannot hold another key.
fn extended(key: &str, at: usize) -> ParseError {
    fault(
        at,
        format!(
            "the key {} holds a value that cannot be extended by a header or a dotted key",
            quoted(key)
        ),
    )
}

#[cfg(test)]
mod tests;
