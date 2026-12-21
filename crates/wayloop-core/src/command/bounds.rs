//! The bounds of the input of every command, and the reading of an input sent as JSON text
//! within them (SPEC-0004 R22; #416). Moved here from `artifacts::locations` under SPEC-0004
//! Q12, with the bounds of a stored file left there: the input of every command has these
//! bounds, not only the input of `validate`.

use core::cell::{Cell, RefCell};
use core::fmt;

use serde::de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};

use wayloop_schemas::KeptErrors;
// Named in the documentation only.
#[cfg(doc)]
use wayloop_schemas::contract::rules::REPORT_ERRORS_MAX;

use super::COMMAND_INPUT;
use crate::artifacts::locations::{MAX_NESTING, MAX_PROJECT_BYTES, VALUE_COST_BYTES};
use crate::{Error, ErrorReport, Pointer, Reason};

// Named in the documentation only.
#[cfg(doc)]
use crate::artifacts::locations::MAX_DOCUMENT_BYTES;

/// The counted bytes of `values` values or entries whose text takes `text` bytes:
/// [`VALUE_COST_BYTES`] for each and the bytes of the text. The one rule of counted bytes for
/// every channel: the values, keys and line pointers of a parsed document, the values and keys
/// of an input, and the pointers an input reader puts in its report (#416, decided by the
/// maintainer on 2026-11-30).
#[must_use]
pub const fn counted_bytes(values: usize, text: usize) -> usize {
    values.saturating_mul(VALUE_COST_BYTES).saturating_add(text)
}

/// Most bytes of the input of one command (64 MiB): the bytes of the JSON text a channel sends,
/// or the counted bytes of the JSON value it passes, counted as for [`MAX_DOCUMENT_BYTES`]
/// (the text of every string and key, and [`VALUE_COST_BYTES`] for every value); JSON text also
/// counts the pointer of every error its reader keeps, with [`VALUE_COST_BYTES`] for each, as
/// a document counts the pointers of its lines ([`counted_bytes`]). Twice
/// [`MAX_PROJECT_BYTES`], since an input read from a project holds the documents of the set and
/// the statuses of its base, each read within that bound; a larger input is refused before any
/// check runs (#416, decided by the maintainer on 2026-11-30).
pub const MAX_INPUT_BYTES: usize = 2 * MAX_PROJECT_BYTES;

/// Deepest nesting of the input of a command (128), counted as [`MAX_NESTING`] counts it: the
/// root is level 1, each array or object adds one level to its members, and an input with a
/// value at this level is refused before any check runs (#416). Twice [`MAX_NESTING`], so that a
/// document of the deepest nesting fits inside the members that hold it; it is also the depth
/// at which `serde_json` stops reading JSON text (127 nested arrays or objects), so the two
/// channels of an input refuse the same values.
pub const MAX_INPUT_NESTING: usize = 2 * MAX_NESTING;

/// The JSON value of `text`, or every error that refuses it with the code
/// [`COMMAND_INPUT`]: `length` at the root when it has more than [`MAX_INPUT_BYTES`] bytes,
/// which are then not read, or when the value it gives would take more than
/// [`MAX_INPUT_BYTES`] counted bytes or reach [`MAX_INPUT_NESTING`] levels, counted while it is
/// read, so that reading stops there (#416); `range` at the pointer of a number beyond the
/// range of a double (such as `1e400`), `syntax` at the root when it is not JSON, or
/// `duplicate` at each member that repeats a key of its object (plan of SPEC-0001, decided on
/// 2026-11-20). A JSON value cannot hold two equal keys, so a parser that kept one of them
/// would change the input silently.
///
/// The work stays linear in the size of `text` (#416): the reader keeps the path to the value
/// it reads as a stack of keys and indices and writes a pointer only for an error; it keeps
/// the pointers of the first [`REPORT_ERRORS_MAX`] repeated keys and counts the others in
/// `errors_omitted`, and the bytes of every pointer it keeps count toward the bound, as the
/// pointers of the lines of a document do ([`counted_bytes`]).
///
/// # Errors
///
/// The report of the errors that refuse `text`, in the order found.
pub fn parse_json(text: &[u8]) -> Result<Value, Box<ErrorReport>> {
    if text.len() > MAX_INPUT_BYTES {
        return Err(Box::new(ErrorReport::single(oversized("bytes of text"))));
    }
    parse_within(text, MAX_INPUT_BYTES)
}

/// [`parse_json`] of `text` whose value may take `limit` counted bytes.
fn parse_within(text: &[u8], limit: usize) -> Result<Value, Box<ErrorReport>> {
    let state = State {
        tally: Cell::new(Tally::new(limit)),
        ..State::default()
    };
    parse_with(text, &state)
}

/// [`parse_within`] with `state`, which tests read afterwards.
fn parse_with(text: &[u8], state: &State) -> Result<Value, Box<ErrorReport>> {
    let mut deserializer = serde_json::Deserializer::from_slice(text);
    let parsed = Seed { level: 1, state }
        .deserialize(&mut deserializer)
        .and_then(|value| deserializer.end().map(|()| value));
    reported(parsed, state)
}

/// The value `parsed`, or the report of what stopped it, from what `state` recorded: a fault
/// of the reader is a failure of the engine, not a refusal of the input; a bound passed stands
/// alone; otherwise the error of the parser or the repeated keys.
fn reported(
    parsed: Result<Value, serde_json::Error>,
    state: &State,
) -> Result<Value, Box<ErrorReport>> {
    if state.fault.get() {
        let message = "The reader of the input lost the key of a member: a defect of the \
                       engine, the input was not read.";
        return Err(Box::new(ErrorReport::single(Error::internal(message))));
    }
    let refused = match parsed {
        // serde_json has no category for it: its message names it, and a test of this module
        // fails if the message changes.
        Err(error) if error.to_string().starts_with(OUT_OF_RANGE) => {
            // The reading stopped inside the number: the path is still the path to it.
            let message = format!("The number is beyond the range of a double: {error}.");
            let at = state.kept_pointer();
            at.map(|at| ErrorReport::single(Error::new(COMMAND_INPUT, message, at, Reason::Range)))
        }
        Err(error) => {
            let message = format!("The input is not JSON: {error}.");
            Ok(ErrorReport::single(Error::new(
                COMMAND_INPUT,
                message,
                Pointer::root(),
                Reason::Syntax,
            )))
        }
        Ok(value) => match state.duplicates.take().into_report() {
            None => return Ok(value),
            Some(report) => Ok(report),
        },
    };
    // A bound passed while reading, or by the pointer of an error, stops the reading: its
    // refusal stands alone.
    let report = match state.stop.get() {
        Some(bound) => ErrorReport::single(bound.error()),
        None => refused.unwrap_or_else(|passed| ErrorReport::single(passed.error())),
    };
    Err(Box::new(report))
}

/// The refusal of an input larger than [`MAX_INPUT_BYTES`], counted in `unit`: the code
/// [`COMMAND_INPUT`], the reason `length` at the root (#416). No check runs on it.
pub(crate) fn oversized(unit: &str) -> Error {
    let message = format!(
        "The input takes more than {MAX_INPUT_BYTES} {unit}, the most an input may take; send a \
         smaller set of documents."
    );
    Error::new(COMMAND_INPUT, message, Pointer::root(), Reason::Length)
}

/// The refusal of an input with a value at [`MAX_INPUT_NESTING`] levels: the code
/// [`COMMAND_INPUT`], the reason `length` at the root (#416). No check runs on it.
fn too_deep() -> Error {
    let message = format!(
        "The values of the input are nested {MAX_INPUT_NESTING} levels deep or more; the root is \
         level 1 and each array or object adds one."
    );
    Error::new(COMMAND_INPUT, message, Pointer::root(), Reason::Length)
}

/// The counted bytes of an input so far, against a limit, by default [`MAX_INPUT_BYTES`].
#[derive(Debug, Clone, Copy)]
struct Tally {
    counted: usize,
    limit: usize,
}

impl Default for Tally {
    fn default() -> Self {
        Self::new(MAX_INPUT_BYTES)
    }
}

impl Tally {
    /// No byte counted yet, within `limit`.
    const fn new(limit: usize) -> Self {
        Self { counted: 0, limit }
    }

    /// Counts `values` values and `text` bytes of their text ([`counted_bytes`]);
    /// [`Passed::Bytes`] once they pass the limit.
    fn add(&mut self, values: usize, text: usize) -> Result<(), Passed> {
        self.counted = self.counted.saturating_add(counted_bytes(values, text));
        if self.counted > self.limit {
            return Err(Passed::Bytes);
        }
        Ok(())
    }
}

/// The bound of an input that a value passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Passed {
    /// The counted bytes ([`Tally`]).
    Bytes,
    /// The levels of nesting ([`MAX_INPUT_NESTING`]).
    Nesting,
}

impl Passed {
    /// The refusal of the input for this bound.
    fn error(self) -> Error {
        match self {
            Passed::Bytes => oversized("counted bytes"),
            Passed::Nesting => too_deep(),
        }
    }
}

/// [`Passed::Nesting`] for a value at `level`, the root being level 1, when it reaches
/// [`MAX_INPUT_NESTING`].
fn nested(level: usize) -> Result<(), Passed> {
    if level >= MAX_INPUT_NESTING {
        return Err(Passed::Nesting);
    }
    Ok(())
}

/// The refusal of `value`, an input passed as a JSON value, when it takes more than
/// [`MAX_INPUT_BYTES`] counted bytes ([`counted_bytes`]) or has a value at [`MAX_INPUT_NESTING`]
/// levels; `None` when it is within both bounds.
pub(crate) fn beyond_bounds(value: &Value) -> Option<Error> {
    beyond(value, MAX_INPUT_BYTES).err().map(Passed::error)
}

/// [`beyond_bounds`] with `limit` counted bytes. The walk keeps a stack of its own, so a deep
/// value cannot exhaust the call stack; the members of an array or an object are counted before
/// they are put on the stack, so the stack never holds more values than the limit allows, and
/// the walk stops at the first bound passed.
fn beyond(value: &Value, limit: usize) -> Result<(), Passed> {
    let mut tally = Tally::new(limit);
    tally.add(1, 0)?;
    let mut stack: Vec<(&Value, usize)> = vec![(value, 1)];
    while let Some((next, level)) = stack.pop() {
        match next {
            Value::String(text) => tally.add(0, text.len())?,
            Value::Array(items) => {
                if !items.is_empty() {
                    tally.add(items.len(), 0)?;
                    nested(level.saturating_add(1))?;
                    stack.extend(items.iter().map(|item| (item, level.saturating_add(1))));
                }
            }
            Value::Object(members) => {
                if !members.is_empty() {
                    tally.add(members.len(), 0)?;
                    nested(level.saturating_add(1))?;
                    for (key, member) in members {
                        tally.add(0, key.len())?;
                        stack.push((member, level.saturating_add(1)));
                    }
                }
            }
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }
    Ok(())
}

/// The start of the message of `serde_json` for a number beyond the range of a double.
const OUT_OF_RANGE: &str = "number out of range";

/// One step of the path from the root to the value being read.
#[derive(Debug)]
enum Token {
    /// The member of an object with this key.
    Key(String),
    /// The element of an array at this index.
    Index(usize),
}

/// What the parser records on its way: the path to the value it reads, the pointers of the
/// first repeated keys and the number of the others, the counted bytes of the values read and
/// of the pointers kept, and the refusal of a bound passed, which stops it.
#[derive(Default)]
struct State {
    /// The path to the value being read: pushed when a member or an element is entered and
    /// popped when it is read, so that it holds each key once, whatever the values below it.
    path: RefCell<Vec<Token>>,
    /// The errors of the first [`REPORT_ERRORS_MAX`] repeated keys, in the order found, and
    /// the number of the others.
    duplicates: RefCell<KeptErrors>,
    tally: Cell<Tally>,
    stop: Cell<Option<Passed>>,
    /// Whether the reader found its path in a state it never leaves it in: a defect of the
    /// engine, reported as a failure, not as a refusal of the input.
    fault: Cell<bool>,
    /// The bytes of every pointer written, for the tests of the work of the reader.
    #[cfg(test)]
    written: Cell<usize>,
}

impl State {
    /// `outcome` of a bound; once it is passed, its refusal is kept and the reading stops with
    /// an error of the parser, which the refusal replaces.
    fn bound<T, E: de::Error>(&self, outcome: Result<T, Passed>) -> Result<T, E> {
        outcome.map_err(|passed| {
            self.stop.set(Some(passed));
            E::custom("a bound of the input was passed")
        })
    }

    /// Counts `values` values and `text` bytes of their text, as [`Tally::add`].
    fn count<E: de::Error>(&self, values: usize, text: usize) -> Result<(), E> {
        self.bound(self.add(values, text))
    }

    /// [`Tally::add`] on the tally of the reading.
    fn add(&self, values: usize, text: usize) -> Result<(), Passed> {
        let mut tally = self.tally.get();
        let outcome = tally.add(values, text);
        self.tally.set(tally);
        outcome
    }

    /// Enters `token`, below the value being read.
    fn enter(&self, token: Token) {
        self.path.borrow_mut().push(token);
    }

    /// Leaves the member or element entered last, giving back its key.
    fn leave(&self) -> Option<Token> {
        self.path.borrow_mut().pop()
    }

    /// The pointer to the value being read, its bytes counted as an entry of the report
    /// ([`counted_bytes`]); [`Passed::Bytes`] when they pass the bound. It costs its own
    /// length: the path holds each token once.
    fn kept_pointer(&self) -> Result<Pointer, Passed> {
        let mut at = Pointer::root();
        for token in self.path.borrow().iter() {
            match token {
                Token::Key(key) => at.push(key),
                Token::Index(index) => at.push_index(*index),
            }
        }
        #[cfg(test)]
        self.written
            .set(self.written.get().saturating_add(at.as_str().len()));
        self.add(1, at.as_str().len())?;
        Ok(at)
    }

    /// Records the member being read as a repeated key: its error while fewer than
    /// [`REPORT_ERRORS_MAX`] are kept, a count beyond, with no pointer written.
    fn duplicate<E: de::Error>(&self) -> Result<(), E> {
        self.duplicates.borrow_mut().push_with(|| {
            let at = self.bound(self.kept_pointer())?;
            let message = "The key appears more than once in its object.";
            Ok(Error::new(COMMAND_INPUT, message, at, Reason::Duplicate))
        })
    }

    /// Leaves the member entered last and gives back its key. Every value read leaves the path
    /// as it found it, so the path always ends with that key; if it did not, the fault is
    /// recorded and the reading stops, so that no member is lost.
    fn leave_key<E: de::Error>(&self) -> Result<String, E> {
        match self.leave() {
            Some(Token::Key(key)) => Ok(key),
            Some(Token::Index(_)) | None => {
                self.fault.set(true);
                Err(E::custom("the reader lost the key of a member"))
            }
        }
    }
}

/// Builds the value at the path of `state`, at `level` (the root is level 1), recording the
/// pointer of every repeated key and counting its bytes.
struct Seed<'a> {
    level: usize,
    state: &'a State,
}

impl<'de> DeserializeSeed<'de> for Seed<'_> {
    type Value = Value;

    fn deserialize<D: de::Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        // The level is checked before the value is entered, so that the bound of the input,
        // not the limit of the parser, refuses it.
        self.state.bound(nested(self.level))?;
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Seed<'_> {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_bool<E: de::Error>(self, v: bool) -> Result<Value, E> {
        self.state.count(1, 0)?;
        Ok(Value::Bool(v))
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<Value, E> {
        self.state.count(1, 0)?;
        Ok(Value::from(v))
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<Value, E> {
        self.state.count(1, 0)?;
        Ok(Value::from(v))
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Value, E> {
        self.state.count(1, 0)?;
        Ok(Value::from(v))
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<Value, E> {
        // Counted before the text is copied.
        self.state.count(1, v.len())?;
        Ok(Value::String(v.to_owned()))
    }

    fn visit_unit<E: de::Error>(self) -> Result<Value, E> {
        self.state.count(1, 0)?;
        Ok(Value::Null)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        self.state.count(1, 0)?;
        let mut items = Vec::new();
        loop {
            let seed = Seed {
                level: self.level.saturating_add(1),
                state: self.state,
            };
            // On an error the path is left as it is: it leads to the value that failed.
            self.state.enter(Token::Index(items.len()));
            let item = seq.next_element_seed(seed)?;
            self.state.leave();
            match item {
                Some(item) => items.push(item),
                None => return Ok(Value::Array(items)),
            }
        }
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        self.state.count(1, 0)?;
        let mut members = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            self.state.count(0, key.len())?;
            let repeated = members.contains_key(&key);
            // The key moves into the path and back, never copied.
            self.state.enter(Token::Key(key));
            if repeated {
                self.state.duplicate()?;
            }
            let value = map.next_value_seed(Seed {
                level: self.level.saturating_add(1),
                state: self.state,
            })?;
            members.insert(self.state.leave_key()?, value);
        }
        Ok(Value::Object(members))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{COMMAND_INPUT, MAX_INPUT_BYTES, MAX_INPUT_NESTING, counted_bytes, parse_json};
    use crate::artifacts::locations::VALUE_COST_BYTES;
    use crate::{Command, Context, Reason};
    use serde_json::json;
    use wayloop_schemas::contract::rules::REPORT_ERRORS_MAX;

    fn refused(text: &str) -> Vec<(String, Reason)> {
        parse_json(text.as_bytes())
            .unwrap_err()
            .errors()
            .inspect(|e| assert_eq!(*e.code(), COMMAND_INPUT))
            .map(|e| (e.pointer().to_string(), e.reason()))
            .collect()
    }

    #[test]
    fn the_bounds_of_an_input() {
        assert_eq!(MAX_INPUT_BYTES, 67_108_864);
        assert_eq!(MAX_INPUT_NESTING, 128);
        assert_eq!(counted_bytes(2, 5), 2 * VALUE_COST_BYTES + 5);
        assert_eq!(counted_bytes(usize::MAX, 1), usize::MAX);
    }

    #[test]
    fn json_text_parses_to_the_value_serde_json_gives() {
        let text = r#"{"a": [1, -2, 3.5, 18446744073709551616, 4364.0, true, null, "x\u00e9"],
            "b": {"c": {}}, "": []}"#;
        assert_eq!(
            parse_json(text.as_bytes()).unwrap(),
            serde_json::from_str::<serde_json::Value>(text).unwrap()
        );
        // A number beyond the range of a double is refused with range, at its pointer.
        assert_eq!(refused("1e400"), [(String::new(), Reason::Range)]);
        assert_eq!(
            refused(r#"{"a": [1, {"b~": -1e400}], "c": 2}"#),
            [("/a/1/b~0".to_owned(), Reason::Range)]
        );
    }

    #[test]
    fn every_repeated_key_is_refused_at_its_pointer() {
        assert_eq!(
            refused(r#"{"documents": [], "documents": []}"#),
            [("/documents".to_owned(), Reason::Duplicate)]
        );
        assert_eq!(
            refused(r#"{"a": [{"b~/": 1, "b~/": 2}], "c": {"d": 1, "d": 1, "d": 1}}"#),
            [
                ("/a/0/b~0~1".to_owned(), Reason::Duplicate),
                ("/c/d".to_owned(), Reason::Duplicate),
                ("/c/d".to_owned(), Reason::Duplicate),
            ]
        );
        assert_eq!(
            parse_json(br#"{"a": {"a": 1}}"#).unwrap(),
            json!({"a": {"a": 1}})
        );
    }

    /// `{"<key>": <inner>}`, with a key of `key_bytes` bytes.
    fn under_long_key(key_bytes: usize, inner: &str) -> Vec<u8> {
        format!("{{\"{}\": {inner}}}", "k".repeat(key_bytes)).into_bytes()
    }

    /// The members `"<key>": 0`, `count` times, separated by commas.
    fn repeated(key: &str, count: usize) -> String {
        vec![format!("\"{key}\": 0"); count].join(", ")
    }

    /// The report of `text` and the bytes of the pointers the reader wrote for it.
    fn read(text: &[u8]) -> (Result<serde_json::Value, Box<crate::ErrorReport>>, usize) {
        let state = super::State::default();
        let read = super::parse_with(text, &state);
        (read, state.written.get())
    }

    #[test]
    fn a_long_key_above_many_values_writes_no_pointer() {
        // #416, security review: a pointer is written only for an error, so a key of 1 MiB
        // above 16,000 values, or above 4,000 members, costs its bytes once, not once per value.
        let zeros = format!("[{}]", vec!["0"; 16_000].join(","));
        let members = format!(
            "{{{}}}",
            (0..4_000)
                .map(|i| format!("\"m{i}\": 0"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        for inner in [zeros, members] {
            let (value, written) = read(&under_long_key(1 << 20, &inner));
            assert!(value.is_ok());
            assert_eq!(written, 0);
        }
    }

    #[test]
    fn repeated_keys_beyond_the_report_are_counted_not_kept() {
        // #416: of 250 equal keys, 249 repeat the first; the first 100 are listed, the other
        // 149 counted, and only the pointers listed are written.
        let text = format!("{{{}}}", repeated("a", 250));
        let (report, written) = read(text.as_bytes());
        let report = report.unwrap_err();
        assert_eq!(report.errors().count(), REPORT_ERRORS_MAX);
        assert_eq!(report.omitted().get(), 149);
        assert!(report.errors().all(|e| e.pointer().as_str() == "/a"));
        assert_eq!(written, REPORT_ERRORS_MAX * "/a".len());
    }

    #[test]
    fn the_pointers_of_repeated_keys_count_toward_the_bound_of_an_input() {
        // #416, decided by the maintainer on 2026-11-30: 4,000 repeated keys below a key of
        // 1 MiB wrote 4 GB of pointers. Below a key of 64 KiB, the 100 kept pointers fit in
        // the bound and the others are counted; below a key of 1 MiB, the pointers pass the
        // bound before 100 are kept, and the input is refused with `length` at the root.
        let inner = format!("{{{}}}", repeated("a", 4_000));
        let small = 64 << 10;
        let (report, written) = read(&under_long_key(small, &inner));
        let report = report.unwrap_err();
        assert_eq!(report.errors().count(), REPORT_ERRORS_MAX);
        assert_eq!(report.omitted().get(), 3_999 - 100);
        assert_eq!(written, REPORT_ERRORS_MAX * (small + "//a".len()));

        let text = under_long_key(1 << 20, &inner);
        let (report, written) = read(&text);
        let report = report.unwrap_err();
        assert_eq!(report.errors().count(), 1);
        assert_eq!(
            (report.first().reason(), report.first().pointer().as_str()),
            (Reason::Length, "")
        );
        // The writing stops at the first pointer beyond the bound.
        let one = (1 << 20) + "//a".len();
        assert!(written <= MAX_INPUT_BYTES + one, "{written}");
        // The entry point writes an envelope with the refusal.
        let envelope = crate::run(
            Command::Validate,
            crate::Input::Text(&text),
            &Context::default(),
            &crate::config::Layers::default(),
        );
        let written = serde_json::to_value(&envelope).unwrap();
        assert_eq!(written["error"]["code"], "command_input");
        assert_eq!(written["error"]["reason"], "length");
        assert_eq!(written["error"]["errors_omitted"], 0);
        assert_eq!(envelope.exit_code().code(), 1);
    }

    #[test]
    fn the_pointer_of_a_number_out_of_range_counts_toward_the_bound() {
        // #416: one rule of counted bytes for every pointer the reader puts in its report.
        let text = br#"{"a": [1e400]}"#;
        assert_eq!(
            refused(core::str::from_utf8(text).unwrap()),
            [("/a/0".to_owned(), Reason::Range)]
        );
        // The value read so far is the object, the array and the key: the pointer of the number
        // and its entry pass a bound one byte short of them.
        let fits = counted_bytes(2, 1) + counted_bytes(1, "/a/0".len());
        let report = super::parse_within(text, fits - 1).unwrap_err();
        assert_eq!(report.first().reason(), Reason::Length);
        let report = super::parse_within(text, fits).unwrap_err();
        assert_eq!(report.first().reason(), Reason::Range);
    }

    #[test]
    fn a_reader_that_loses_a_key_fails_as_the_engine_not_the_input() {
        // #420, review: the path of the reader always ends with the key of the member it
        // leaves; if it did not, the reading stops with a failure of the engine, not with a
        // refusal that blames the input as not JSON.
        let state = super::State::default();
        let lost = state.leave_key::<serde_json::Error>().unwrap_err();
        assert!(state.fault.get());
        let report = super::reported(Err(lost), &state).unwrap_err();
        assert_eq!(report.errors().count(), 1);
        assert_eq!(*report.first().code(), crate::INTERNAL_ERROR);
        assert_eq!(report.first().reason(), Reason::Internal);
        assert_eq!(report.first().pointer().as_str(), "");
        // Before the fault, the same error of the parser is a refusal with syntax.
        let state = super::State::default();
        let error = serde_json::from_str::<serde_json::Value>("{").unwrap_err();
        let report = super::reported(Err(error), &state).unwrap_err();
        assert_eq!(report.first().reason(), Reason::Syntax);
    }

    #[test]
    fn text_that_is_not_json_is_refused_with_syntax_at_the_root() {
        for text in ["", "{", r#"{"a": 1} x"#, "[1,]", "\u{feff}{}", "nul"] {
            assert_eq!(refused(text), [(String::new(), Reason::Syntax)], "{text:?}");
        }
        let invalid_utf8 = [b'"', 0xff, b'"'];
        assert!(parse_json(&invalid_utf8).is_err());
    }

    #[test]
    fn a_value_json_cannot_hold_is_refused_as_not_a_json_value() {
        use serde::de::DeserializeSeed;
        use serde::de::value::{BytesDeserializer, Error};
        let state = super::State::default();
        let seed = super::Seed {
            level: 1,
            state: &state,
        };
        let error = seed
            .deserialize(BytesDeserializer::<Error>::new(b"x"))
            .unwrap_err();
        assert!(error.to_string().contains("a JSON value"), "{error}");
    }

    #[test]
    fn text_beyond_the_bound_of_an_input_is_refused_with_length_unread() {
        // #416: the size of the text is checked before it is parsed.
        let mut text = vec![b' '; MAX_INPUT_BYTES + 1];
        text[0] = b'{';
        assert_eq!(
            refused(core::str::from_utf8(&text).unwrap()),
            [(String::new(), Reason::Length)]
        );
        // At the bound, the text is read: here it is not JSON.
        text.truncate(MAX_INPUT_BYTES);
        assert_eq!(
            refused(core::str::from_utf8(&text).unwrap()),
            [(String::new(), Reason::Syntax)]
        );
    }

    #[test]
    fn a_value_is_within_the_bound_of_an_input_by_its_counted_bytes() {
        let within_bound = |value: &serde_json::Value| super::beyond_bounds(value).is_none();
        assert!(within_bound(&json!({"documents": []})));
        // One string: the string value and the root object each cost VALUE_COST_BYTES, plus the
        // text of the key and of the string.
        let room = MAX_INPUT_BYTES - 2 * VALUE_COST_BYTES - 1;
        assert!(within_bound(&json!({"a": "x".repeat(room)})));
        assert!(!within_bound(&json!({"a": "x".repeat(room + 1)})));
        // Many small values count their fixed cost.
        let many = MAX_INPUT_BYTES / VALUE_COST_BYTES;
        assert!(!within_bound(&serde_json::Value::Array(vec![
            serde_json::Value::Null;
            many
        ])));
        assert!(within_bound(&serde_json::Value::Array(vec![
            serde_json::Value::Null;
            many - 1
        ])));
    }

    /// The counted bytes of `value`, written apart from the walk of the core: recursive, with
    /// no bound, as an independent reference.
    fn counted(value: &serde_json::Value) -> usize {
        VALUE_COST_BYTES
            + match value {
                serde_json::Value::String(text) => text.len(),
                serde_json::Value::Array(items) => items.iter().map(counted).sum(),
                serde_json::Value::Object(members) => {
                    members.iter().map(|(k, v)| k.len() + counted(v)).sum()
                }
                _ => 0,
            }
    }

    fn any_value() -> impl proptest::strategy::Strategy<Value = serde_json::Value> {
        use proptest::prelude::*;
        let leaf = prop_oneof![
            Just(serde_json::Value::Null),
            any::<bool>().prop_map(serde_json::Value::from),
            "[a-z\u{e9}]{0,40}".prop_map(serde_json::Value::from),
        ];
        leaf.prop_recursive(4, 64, 6, |inner| {
            prop_oneof![
                proptest::collection::vec(inner.clone(), 0..6).prop_map(serde_json::Value::from),
                proptest::collection::btree_map("[a-z]{0,8}", inner, 0..6)
                    .prop_map(|m| serde_json::Value::Object(m.into_iter().collect())),
            ]
        })
    }

    proptest::proptest! {
        #[test]
        fn the_bounded_walk_agrees_with_the_full_count(
            value in any_value(),
            limit in 0_usize..4_000,
        ) {
            // #416: the walk that stops early gives the verdict of the full count.
            proptest::prop_assert_eq!(
                super::beyond(&value, limit).is_ok(),
                counted(&value) <= limit
            );
        }

        #[test]
        fn the_count_while_reading_agrees_with_the_full_count(
            value in any_value(),
            limit in 0_usize..4_000,
        ) {
            // #416: JSON text is counted while it is read, by the rule of a value passed as such.
            let text = serde_json::to_vec(&value).unwrap();
            let read = super::parse_within(&text, limit);
            proptest::prop_assert_eq!(read.is_ok(), counted(&value) <= limit);
            if let Err(report) = read {
                proptest::prop_assert_eq!(report.first().reason(), Reason::Length);
                proptest::prop_assert_eq!(report.first().pointer().as_str(), "");
            }
        }
    }

    #[test]
    fn a_long_array_is_counted_before_its_members_are_walked() {
        // #416: the members of an array are counted together before they are put on the
        // stack, so the walk stops at once.
        let long = serde_json::Value::Array(vec![serde_json::Value::Null; 1_000_000]);
        let limit = 10 * VALUE_COST_BYTES;
        assert_eq!(super::beyond(&long, limit), Err(super::Passed::Bytes));
        // A million values take more than the bound of an input: refused at the root.
        let refused = super::beyond_bounds(&long).unwrap();
        assert_eq!(refused.reason(), Reason::Length);
        assert_eq!(refused.pointer().as_str(), "");
        assert!(super::beyond(&long, 1_000_001 * VALUE_COST_BYTES).is_ok());
    }

    /// `levels` arrays, each inside the one before, around `null`.
    fn nested_text(levels: usize) -> String {
        format!("{}null{}", "[".repeat(levels), "]".repeat(levels))
    }

    #[test]
    fn json_text_is_refused_at_the_nesting_of_an_input_by_its_bound() {
        // #416: the root is level 1; a value at `MAX_INPUT_NESTING` levels is refused with
        // `length` at the root, by the bound of the input before the limit of the parser.
        let deepest = MAX_INPUT_NESTING - 2;
        assert!(parse_json(nested_text(deepest).as_bytes()).is_ok());
        for levels in [deepest + 1, 100_000] {
            let report = parse_json(nested_text(levels).as_bytes()).unwrap_err();
            assert_eq!(report.errors().count(), 1);
            assert_eq!(report.first().reason(), Reason::Length, "{levels}");
            assert!(
                report
                    .first()
                    .message()
                    .contains(&MAX_INPUT_NESTING.to_string()),
                "{}",
                report.first()
            );
        }
        // An empty array at the deepest level is accepted too.
        let empty = format!(
            "{}{}",
            "[".repeat(MAX_INPUT_NESTING - 1),
            "]".repeat(MAX_INPUT_NESTING - 1)
        );
        assert!(parse_json(empty.as_bytes()).is_ok());
    }

    /// An array `levels` deep around `null`, built without recursion.
    pub(crate) fn nested_value(levels: usize) -> serde_json::Value {
        let mut value = serde_json::Value::Null;
        for _ in 0..levels {
            value = serde_json::Value::Array(vec![value]);
        }
        value
    }

    /// Drops `value` without recursion: dropping a deep value recurses in `serde_json`.
    pub(crate) fn dismantle(mut value: serde_json::Value) {
        while let serde_json::Value::Array(mut items) = value {
            value = items.pop().unwrap_or(serde_json::Value::Null);
        }
    }

    #[test]
    fn a_value_is_refused_at_the_nesting_of_an_input_as_json_text_is() {
        // #416: the two channels refuse the same values.
        for levels in [MAX_INPUT_NESTING - 2, MAX_INPUT_NESTING - 1, 200_000] {
            let value = nested_value(levels);
            let by_value = super::beyond_bounds(&value).map(|e| e.reason());
            let by_text = parse_json(nested_text(levels).as_bytes())
                .err()
                .map(|r| r.first().reason());
            assert_eq!(by_value, by_text, "{levels}");
            dismantle(value);
        }
    }
}
