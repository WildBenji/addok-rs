//! addok-csv 1.1.0's `/search/csv` (its `CSVSearch`), on addok-rs's search:
//! a CSV file in, the same file out with the best result of each row; and
//! its `/reverse/csv` (`CSVReverse`), each row's nearest address. The
//! response is addok-csv's, byte for byte, but where search answers
//! otherwise and for three bugs of addok-csv's, fixed rather than
//! reproduced: a dialect its Sniffer guesses wrong, an
//! empty `result_street` column, and a request failed
//! whole for one query over addok's length limit, whose row is answered
//! empty and reported instead (`Warning`). Filters name columns, whose value
//! filters each row, as addok-csv means them; addok-csv 1.1.0 fails on them
//! instead. `lat` and `lon` name the columns of each row's position, as in
//! addok-csv; one without the other, a column the file lacks or a value
//! that is not a number is refused, where addok-csv ignores the first two
//! and fails on the third. Two departures from addok are asked for per
//! request: the postcode fallback, and the house number split into columns
//! a client names in `result_columns`.

use std::collections::HashMap;
use std::fmt;

use addok_core::document::Number;
use addok_core::reverse::{reverse, reverse_nearest};
use addok_core::search::{Center, Found};
use addok_core::index::Index;

use crate::batch::{RESULTS, REVERSE_RESULTS};
use crate::geocoded::{coordinate as read_coordinate, nearest_radius};
use crate::geocoded::{
    FilterColumns, Geocoded, LIMIT, MIN_SCORE, PositionColumns, SPLIT_COLUMNS, Settings, Warning,
    geocode, reversed, split_housenumber,
};
use crate::pycsv::{self, Dialect};

/// A `/search/csv` request: its multipart form.
#[derive(Debug, Clone, Default)]
pub struct Request {
    /// The first `data` part: the file.
    pub data: Vec<u8>,
    pub filename: String,
    /// The other parts' text, by name, in order.
    pub params: HashMap<String, Vec<String>>,
}

impl Request {
    /// A parameter given once: its last value.
    pub fn last(&self, name: &str) -> Option<&str> {
        self.params.get(name)?.last().map(String::as_str)
    }
}

#[derive(Debug, Clone)]
pub struct Response {
    pub body: Vec<u8>,
    pub content_type: String,
    pub content_disposition: String,
    /// What the answer leaves undone: rows too long to search.
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// HTTP 400.
    BadRequest(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::BadRequest(title) => f.write_str(title),
        }
    }
}

impl std::error::Error for Error {}

/// A switch's value by falcon's true and false strings; none if it is
/// neither. A blank value is none here, where falcon reads it as true: see
/// `param_flag`.
pub fn flag(value: &str) -> Option<bool> {
    match value {
        "true" | "True" | "t" | "yes" | "y" | "1" | "on" => Some(true),
        "false" | "False" | "f" | "no" | "n" | "0" | "off" => Some(false),
        _ => None,
    }
}

/// A switch's value as falcon's `get_param_as_bool` reads addok-csv's
/// `with_bom` and addok's `autocomplete`: `flag`, a blank value true.
pub fn param_flag(value: &str) -> Option<bool> {
    match value.is_empty() {
        true => Some(true),
        false => flag(value),
    }
}

/// What addok-csv answers to the request.
pub fn search_csv<B: AsRef<[u8]>>(index: &Index<B>, request: &Request) -> Result<Response, Error> {
    let bad = |title: String| Err(Error::BadRequest(title));
    let param = |name: &str| request.last(name);
    let (encoding, with_signature, content) = decode(request)?;
    let dialect = dialect(&content, param("delimiter"), param("quote"))?;
    let min_score = match param("min_score") {
        None => MIN_SCORE,
        Some(value) => match value.trim().parse() {
            Ok(score) => score,
            Err(_) => return bad(format!("Invalid parameter \"min_score\": {value}")),
        },
    };
    let with_bom = with_bom(request)?;
    // Not addok-csv's: the postcode fallback and the plain number, off
    // unless asked for.
    let postcode_fallback = match param("postcode_fallback").map(|value| flag(value).ok_or(value)) {
        None => false,
        Some(Ok(on)) => on,
        Some(Err(value)) => return bad(format!("Invalid parameter \"postcode_fallback\": {value}")),
    };
    let plain_number = match param("plain_number").map(|value| flag(value).ok_or(value)) {
        None => false,
        Some(Ok(on)) => on,
        Some(Err(value)) => return bad(format!("Invalid parameter \"plain_number\": {value}")),
    };
    // Not addok-csv's either: another limit than its 3, and the scores
    // written as search gives them, unrounded.
    let limit = match param("limit").map(|value| crate::geocoded::limit(value).ok_or(value)) {
        None => LIMIT,
        Some(Ok(limit)) => limit,
        Some(Err(value)) => return bad(format!("Invalid parameter \"limit\": {value}")),
    };
    let round_scores = match param("round_scores").map(|value| flag(value).ok_or(value)) {
        None => true,
        Some(Ok(on)) => on,
        Some(Err(value)) => return bad(format!("Invalid parameter \"round_scores\": {value}")),
    };
    let settings = Settings { min_score, postcode_fallback, plain_number, limit, round_scores };

    let (dialect, fieldnames, records, columns) = table(request, &content, dialect);
    let filter_columns = FilterColumns::named(|name| request.params.get(name).map(Vec::as_slice));
    let position_columns = match PositionColumns::named(param("lat"), param("lon")) {
        Ok(position_columns) => position_columns,
        Err(title) => return bad(title),
    };
    let named_columns = position_columns.iter().flat_map(|position| [&position.lat, &position.lon]);
    check_columns(&fieldnames, columns.iter().chain(filter_columns.columns()).chain(named_columns))?;
    // Not addok-csv's, which ignores `result_columns`: the house number
    // split, for a client that names its columns there.
    let named = request.params.get("result_columns");
    let split: Vec<&str> = SPLIT_COLUMNS
        .into_iter()
        .filter(|column| named.is_some_and(|names| names.iter().any(|name| name == column)))
        .collect();
    let mut headers = fieldnames.clone();
    // addok-csv's `CSV_HEADERS`, then its `CSV_EXTRA_FIELDS`: addok's `FIELDS`
    // but house numbers, then the BAN's `EXTRA_FIELDS`; but `result_street`,
    // which addok-csv writes empty, no BAN document having a street.
    let results = RESULTS.map(|(name, _)| name);
    let new = results.iter().chain(&split).filter(|&&header| !fieldnames.iter().any(|name| name == header));
    headers.extend(new.map(|&header| header.to_owned()));

    let mut out = String::new();
    if encoding.starts_with("utf-8") && with_bom {
        out.push('\u{feff}');
    }
    pycsv::write_row(&mut out, headers.iter().map(String::as_str), &dialect);
    let mut too_long = Vec::new();
    for (i, row) in records.iter().enumerate() {
        let value = |column: &str| pycsv::value(&fieldnames, row, column).unwrap_or("");
        let query = columns.iter().map(|column| value(column)).collect::<Vec<_>>().join(" ");
        // addok-csv fails the whole request on a query over addok's limit
        // (HTTP 413); the row is answered empty instead, and reported.
        let filters = filter_columns.filters(value);
        let center = match position_columns.as_ref().map(|position| position.center(value)) {
            None | Some(Ok(None)) => None,
            Some(Ok(center)) => center,
            Some(Err(title)) => return bad(format!("{title}, row {}", i + 1)),
        };
        let geocoded = geocode(index, &query, &filters, center, settings).unwrap_or_else(|_| {
            too_long.push(i + 1);
            None
        });
        let parts = geocoded.as_ref().map(|found| found.housenumber.as_deref().map(split_housenumber).unwrap_or_default());
        let result = geocoded.map(cells);
        let cells = headers.iter().map(|header| {
            let computed = results.iter().position(|known| known == header);
            let part = SPLIT_COLUMNS.iter().position(|known| known == header).filter(|_| split.contains(&header.as_str()));
            match (&result, computed, &parts, part) {
                (Some(result), Some(i), _, _) => result[i].as_str(),
                (_, _, Some(parts), Some(i)) => parts[i].as_deref().unwrap_or(""),
                _ => value(header),
            }
        });
        pycsv::write_row(&mut out, cells, &dialect);
    }

    let warnings = match too_long.is_empty() {
        true => Vec::new(),
        false => vec![Warning::QueryTooLong { rows: too_long }],
    };
    Ok(response(request, encoding, with_signature, out, warnings))
}

/// What addok-csv's `/reverse/csv` answers to the request: the same file
/// out with the address nearest each row's position, read from its
/// `latitude` or `lat` column, and its `longitude`, `lon`, `lng` or
/// `long`; none for a row whose values are not numbers, as addok-csv
/// leaves it. A latitude python-geohash refuses is refused, naming its
/// row, where addok-csv fails the whole request.
pub fn reverse_csv<B: AsRef<[u8]>>(index: &Index<B>, request: &Request) -> Result<Response, Error> {
    let param = |name: &str| request.last(name);
    let (encoding, with_signature, content) = decode(request)?;
    let dialect = dialect(&content, param("delimiter"), param("quote"))?;
    let with_bom = with_bom(request)?;
    // Not addok-csv's: the nearest addresses within a radius, asked for.
    let nearest = nearest_radius(param).map_err(Error::BadRequest)?;
    let (dialect, fieldnames, records, columns) = table(request, &content, dialect);
    let filter_columns = FilterColumns::named(|name| request.params.get(name).map(Vec::as_slice));
    check_columns(&fieldnames, columns.iter().chain(filter_columns.columns()))?;
    let mut headers = fieldnames.clone();
    // addok-csv's `CSV_REVERSE_HEADERS`, then its `CSV_EXTRA_FIELDS`, but
    // `result_street`, as on `/search/csv`.
    let results = REVERSE_RESULTS.map(|(name, _)| name);
    let new = results.iter().filter(|&&header| !fieldnames.iter().any(|name| name == header));
    headers.extend(new.map(|&header| header.to_owned()));

    let mut out = String::new();
    if encoding.starts_with("utf-8") && with_bom {
        out.push('\u{feff}');
    }
    pycsv::write_row(&mut out, headers.iter().map(String::as_str), &dialect);
    for (i, row) in records.iter().enumerate() {
        let value = |column: &str| pycsv::value(&fieldnames, row, column).unwrap_or("");
        // addok-csv's `row.get("latitude", row.get("lat"))`: the first
        // column the file has decides, its value a number or the row left
        // without a result.
        let coordinate = |names: &[&str]| {
            let name = names.iter().find(|&&name| fieldnames.iter().any(|field| field == name))?;
            read_coordinate(pycsv::value(&fieldnames, row, name)?)
        };
        let center = coordinate(&["latitude", "lat"])
            .zip(coordinate(&["longitude", "lon", "lng", "long"]))
            .map(|(lat, lon)| Center { lat, lon });
        if let Some(center) = center.filter(|center| !(-90.0..90.0).contains(&center.lat)) {
            let title = format!("latitude {} out of range, row {}", python_float(center.lat), i + 1);
            return Err(Error::BadRequest(title));
        }
        let found = center.and_then(|center| {
            let filters = filter_columns.filters(value);
            let found = match nearest {
                None => reverse(index, center, 1, &filters),
                Some(radius) => reverse_nearest(index, center, 1, &filters, radius),
            };
            found.into_iter().next()
        });
        let result = found.as_ref().map(reverse_cells);
        let cells = headers.iter().map(|header| {
            let computed = results.iter().position(|known| known == header);
            match (&result, computed) {
                (Some(result), Some(i)) => result[i].as_str(),
                _ => value(header),
            }
        });
        pycsv::write_row(&mut out, cells, &dialect);
    }
    Ok(response(request, encoding, with_signature, out, Vec::new()))
}

/// The values a row takes for `REVERSE_RESULTS`, as addok-csv writes them:
/// `cells`, the distance in place of the two scores.
fn reverse_cells(found: &Found) -> Vec<String> {
    let mut cells = Vec::from(cells(reversed(found)));
    cells.splice(3..5, [(found.distance.unwrap_or_default() as i64).to_string()]);
    cells
}

/// The request's file decoded as addok-csv decodes it: its encoding,
/// whether that one writes a signature, and the text, its line breaks
/// RFC 4180's.
fn decode(request: &Request) -> Result<(&str, bool, String), Error> {
    let bad = |title: String| Err(Error::BadRequest(title));
    let encoding = request.last("encoding").unwrap_or("utf-8-sig");
    let with_signature = match encoding.to_lowercase().replace('-', "_").as_str() {
        "utf_8" | "utf8" | "u8" | "utf" => false,
        "utf_8_sig" | "utf8_sig" => true,
        _ => return bad(format!("Unable to decode with encoding \"{encoding}\"")),
    };
    let Ok(text) = std::str::from_utf8(&request.data) else {
        return bad(format!("Unable to decode with encoding \"{encoding}\""));
    };
    let text = match with_signature {
        true => text.strip_prefix('\u{feff}').unwrap_or(text),
        false => text,
    };
    let content = text.replace('\r', "").replace('\n', "\r\n");
    if content.is_empty() {
        return bad("Empty file".into());
    }
    Ok((encoding, with_signature, content))
}

/// `with_bom`, as falcon reads it for addok-csv.
fn with_bom(request: &Request) -> Result<bool, Error> {
    match request.last("with_bom").map(|value| param_flag(value).ok_or(value)) {
        None => Ok(false),
        Some(Ok(on)) => Ok(on),
        Some(Err(value)) => Err(Error::BadRequest(format!("Invalid parameter \"with_bom\": {value}"))),
    }
}

/// The file's records, as `read` reads them: the dialect, the header, the
/// rows but the empty ones, which DictReader skips, and the columns asked
/// for, all of them if none.
fn table(request: &Request, content: &str, dialect: Dialect) -> (Dialect, Vec<String>, Vec<Vec<String>>, Vec<String>) {
    let requested = request.params.get("columns").filter(|columns| !columns.is_empty());
    let quote = request.last("quote").and_then(|quote| quote.chars().next());
    let (dialect, records) = read(content, dialect, requested, quote);
    let mut records = records.into_iter();
    let fieldnames = records.next().unwrap_or_default();
    let columns = match requested {
        Some(columns) => columns.clone(),
        None => fieldnames.clone(),
    };
    (dialect, fieldnames, records.filter(|row| !row.is_empty()).collect(), columns)
}

/// addok-csv's refusal of a column the file lacks.
fn check_columns<'c>(fieldnames: &[String], mut columns: impl Iterator<Item = &'c String>) -> Result<(), Error> {
    match columns.find(|column| !fieldnames.contains(column)) {
        None => Ok(()),
        Some(missing) => {
            let fieldnames: Vec<String> = fieldnames.iter().map(|name| python_str(name)).collect();
            let fieldnames = fieldnames.join(", ");
            Err(Error::BadRequest(format!("Cannot found column '{missing}' in columns [{fieldnames}]")))
        }
    }
}

/// The answer: the written file, signed as its encoding signs, attached
/// under the name addok-csv gives it.
fn response(request: &Request, encoding: &str, with_signature: bool, out: String, warnings: Vec<Warning>) -> Response {
    let mut body = Vec::with_capacity(out.len() + 3);
    if with_signature {
        body.extend_from_slice("\u{feff}".as_bytes());
    }
    body.extend_from_slice(out.as_bytes());
    Response {
        body,
        content_type: format!("text/csv; charset={encoding}"),
        content_disposition: format!("attachment; filename=\"{}.geocoded.csv\"", stem(&request.filename)),
        warnings,
    }
}

/// addok-csv's `compute_dialect`: Python's sniffed dialect, or the Unix
/// one, quotes doubled, with the request's delimiter and quote; a one-column
/// file gets a delimiter the file does not hold.
fn dialect(content: &str, delimiter: Option<&str>, quote: Option<&str>) -> Result<Dialect, Error> {
    let mut dialect = pycsv::sniff(content).unwrap_or_else(Dialect::unix);
    let one = |name: &str, value: &str| {
        let mut chars = value.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => Ok(c),
            _ => Err(Error::BadRequest(format!("\"{name}\" must be a 1-character string"))),
        }
    };
    if let Some(delimiter) = delimiter.filter(|value| !value.is_empty()) {
        dialect.delimiter = one("delimiter", delimiter)?;
    }
    if let Some(quote) = quote.filter(|value| !value.is_empty()) {
        dialect.quotechar = one("quotechar", quote)?;
    }
    if dialect.delimiter.is_alphanumeric() || dialect.delimiter == '\r' {
        let Some(free) = ";,\t|~^°".chars().find(|&c| !content.contains(c)) else {
            let message = "Unable to detect delimiter, please add one with \"delimiter\" parameter.";
            return Err(Error::BadRequest(message.into()));
        };
        dialect.delimiter = free;
    }
    Ok(dialect)
}

/// The records of the file, and the dialect read: addok-csv's, unless its
/// header lacks a requested column, or holds a single column when none is
/// requested though a common delimiter appears in it. addok-csv's Sniffer
/// then guessed wrong (a space for the delimiter and `'` for the quote, on
/// a ` 'EST ' ` in an address) and addok-csv fails or misreads the file:
/// it is read again with each common delimiter and `"` (or the request's
/// quote), the first whose header fits kept.
fn read(
    content: &str,
    dialect: Dialect,
    requested: Option<&Vec<String>>,
    quote: Option<char>,
) -> (Dialect, Vec<Vec<String>>) {
    const DELIMITERS: [char; 4] = [',', ';', '\t', '|'];
    let line = content.split("\r\n").next().unwrap_or_default();
    let fits = |records: &[Vec<String>]| {
        let header = records.first().map_or(&[][..], Vec::as_slice);
        match requested {
            Some(columns) => columns.iter().all(|column| header.contains(column)),
            None => header.len() > 1 || !line.contains(DELIMITERS),
        }
    };
    let records = pycsv::records(content, &dialect);
    if fits(&records) {
        return (dialect, records);
    }
    let fixed = DELIMITERS.into_iter().find_map(|delimiter| {
        let dialect = Dialect {
            delimiter,
            quotechar: quote.unwrap_or('"'),
            skipinitialspace: false,
            lineterminator: "\r\n",
            quote_all: false,
        };
        let records = pycsv::records(content, &dialect);
        fits(&records).then_some((dialect, records))
    });
    fixed.unwrap_or((dialect, records))
}

/// The values a row takes for `RESULTS`, as addok-csv writes them.
fn cells(geocoded: Geocoded) -> [String; 16] {
    let number = |number: Option<Number>| number.as_ref().map_or(String::new(), python_number);
    [
        number(geocoded.lat),
        number(geocoded.lon),
        geocoded.label,
        python_float(geocoded.score),
        geocoded.score_next.map_or("0".into(), python_float),
        geocoded.kind,
        geocoded.id,
        geocoded.housenumber.unwrap_or_default(),
        geocoded.name.unwrap_or_default(),
        geocoded.postcode.unwrap_or_default(),
        geocoded.city.unwrap_or_default(),
        geocoded.context.unwrap_or_default(),
        geocoded.citycode.unwrap_or_default(),
        geocoded.oldcitycode.unwrap_or_default(),
        geocoded.oldcity.unwrap_or_default(),
        geocoded.district.unwrap_or_default(),
    ]
}

/// Python's `str` of a number as the NDJSON wrote it.
fn python_number(number: &Number) -> String {
    match *number {
        Number::Integer(integer) => integer.to_string(),
        Number::Float(float) => python_float(float),
    }
}

/// Python's `repr` of a float: its shortest digits that read back the same,
/// fixed between 1e-4 and 1e16, else in exponent notation.
fn python_float(x: f64) -> String {
    if !x.is_finite() {
        return match x {
            x if x.is_nan() => "nan".into(),
            x if x > 0.0 => "inf".into(),
            _ => "-inf".into(),
        };
    }
    let shortest = format!("{x:e}");
    let (mantissa, exponent) = shortest.split_once('e').unwrap();
    let exponent: i32 = exponent.parse().unwrap();
    let (sign, mantissa) = match mantissa.strip_prefix('-') {
        Some(mantissa) => ("-", mantissa),
        None => ("", mantissa),
    };
    let digits = mantissa.replace('.', "");
    if (-4..16).contains(&exponent) {
        let point = exponent + 1;
        if point <= 0 {
            format!("{sign}0.{}{digits}", "0".repeat(-point as usize))
        } else if point as usize >= digits.len() {
            format!("{sign}{digits}{}.0", "0".repeat(point as usize - digits.len()))
        } else {
            let (whole, fraction) = digits.split_at(point as usize);
            format!("{sign}{whole}.{fraction}")
        }
    } else {
        let (first, rest) = digits.split_at(1);
        let point = if rest.is_empty() { String::new() } else { format!(".{rest}") };
        let exponent_sign = if exponent < 0 { '-' } else { '+' };
        format!("{sign}{first}{point}e{exponent_sign}{:02}", exponent.abs())
    }
}

/// Python's `repr` of a string.
fn python_str(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') { '"' } else { '\'' };
    let mut repr = String::from(quote);
    for c in text.chars() {
        match c {
            '\\' => repr.push_str("\\\\"),
            '\n' => repr.push_str("\\n"),
            '\r' => repr.push_str("\\r"),
            '\t' => repr.push_str("\\t"),
            c if c == quote => {
                repr.push('\\');
                repr.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => repr.push_str(&format!("\\x{:02x}", c as u32)),
            c => repr.push(c),
        }
    }
    repr.push(quote);
    repr
}

/// Python's `os.path.splitext(filename)[0]`: the name a response's file
/// takes, on `/search/csv` as addok-csv names it, and on `/batch`.
pub fn stem(filename: &str) -> &str {
    let base = filename.rfind('/').map_or(0, |slash| slash + 1);
    match filename.rfind('.') {
        Some(dot) if dot > base && filename[base..dot].chars().any(|c| c != '.') => &filename[..dot],
        _ => filename,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Expected values are CPython 3.12's.

    #[test]
    fn writes_floats_as_python() {
        let cases = [
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (1.0, "1.0"),
            (0.87, "0.87"),
            (45.123456, "45.123456"),
            (0.0001, "0.0001"),
            (0.00001234, "1.234e-05"),
            (1e16, "1e+16"),
            (123456789012345.6, "123456789012345.6"),
            (-2.5e-7, "-2.5e-07"),
        ];
        for (x, python) in cases {
            assert_eq!(python_float(x), python, "{x}");
        }
        assert_eq!(python_float(crate::geocoded::round(1.005)), "1.0");
        assert_eq!(python_float(crate::geocoded::round(0.125)), "0.12");
    }

    #[test]
    fn reads_what_addok_csv_misreads() {
        // CPython 3.12's Sniffer takes a space for the delimiter and `'`
        // for the quote here.
        let content = "ad3,city,zip_code\r\n1 RUE D 'ARC,PARIS,75001\r\n2 RUE L 'EST ' B,LYON,69001\r\n";
        let sniffed = pycsv::sniff(content).unwrap();
        assert_eq!((sniffed.delimiter, sniffed.quotechar), (' ', '\''));
        let columns: Vec<String> = ["ad3", "city", "zip_code"].map(String::from).to_vec();
        for requested in [Some(&columns), None] {
            let (dialect, records) = read(content, sniffed.clone(), requested, None);
            assert_eq!((dialect.delimiter, dialect.quotechar), (',', '"'));
            assert_eq!(records[2], ["2 RUE L 'EST ' B", "LYON", "69001"]);
        }
        // What addok-csv reads right stays as it reads it.
        let plain = "a;b\r\n1;2\r\n";
        let dialect = pycsv::sniff(plain).unwrap();
        assert_eq!(read(plain, dialect.clone(), None, None).0, dialect);
        // A one-column file stays one column.
        let single = Dialect { delimiter: ';', ..dialect };
        assert_eq!(read("name\r\nx\r\n", single.clone(), None, None).0, single);
    }

    #[test]
    fn writes_strings_as_python() {
        assert_eq!(python_str("ad3,city"), "'ad3,city'");
        assert_eq!(python_str("l'eglise"), "\"l'eglise\"");
        assert_eq!(python_str("a'b\"c"), "'a\\'b\"c'");
        assert_eq!(python_str("a\tb\\"), "'a\\tb\\\\'");
    }

    #[test]
    fn splits_extensions_as_python() {
        assert_eq!(stem("chunk.csv"), "chunk");
        assert_eq!(stem("a.b.csv"), "a.b");
        assert_eq!(stem(".hidden"), ".hidden");
        assert_eq!(stem("dir.d/file"), "dir.d/file");
        assert_eq!(stem(""), "");
    }

    #[test]
    fn reads_a_blank_with_bom_as_true_as_addok_csv() {
        use addok_core::index::{AlignedBytes, write};
        let mut bytes = AlignedBytes::default();
        write(std::iter::empty(), &mut bytes).unwrap();
        let index = Index::open(bytes).unwrap();
        let answer = |with_bom: Option<&str>| {
            let mut request = Request {
                data: b"q\nparis\n".to_vec(),
                filename: "a.csv".into(),
                ..Request::default()
            };
            request.params.insert("encoding".into(), vec!["utf-8".into()]);
            if let Some(value) = with_bom {
                request.params.insert("with_bom".into(), vec![value.into()]);
            }
            search_csv(&index, &request).map(|response| response.body.starts_with("\u{feff}".as_bytes()))
        };
        // addok-csv 1.1.0 writes a byte-order mark for a blank `with_bom`, as
        // falcon reads a blank flag; none without one.
        assert_eq!(answer(Some("")), Ok(true));
        assert_eq!(answer(Some("true")), Ok(true));
        assert_eq!(answer(Some("off")), Ok(false));
        assert_eq!(answer(None), Ok(false));
        assert!(answer(Some("maybe")).is_err());
    }

    #[test]
    fn writes_each_result_column() {
        use addok_core::document::Document;
        use addok_core::index::{AlignedBytes, write};
        // Every field its own value, so that none passes for another.
        let line = r#"{"id":"75101_8635","banId":null,"name":"Rue Saint-Honoré","postcode":"75001","citycode":["75101","75056"],"oldcitycode":"75999","lon":2.3377,"lat":48.8629,"x":0,"y":0,"city":["Paris"],"oldcity":"Lutèce","district":"Paris 1er Arrondissement","context":"75, Paris, Île-de-France","type":"street","importance":0.8,"housenumbers":{"7C":{"id":"75101_8635_00007_c","banId":null,"x":0,"y":0,"lon":2.3441,"lat":48.8604}}}"#;
        let mut bytes = AlignedBytes::default();
        write([Document::from_ndjson(line).unwrap()], &mut bytes).unwrap();
        let index = Index::open(bytes).unwrap();
        let params = HashMap::from([("encoding".to_owned(), vec!["utf-8".to_owned()])]);
        let csv = "q;n\n7 c rue saint honore 75001 paris;1\nzzz;2\n";
        let request = Request { data: csv.into(), filename: "a.csv".into(), params };
        let expected = "q;n;latitude;longitude;result_label;result_score;result_score_next;result_type;result_id;\
            result_housenumber;result_name;result_postcode;result_city;result_context;result_citycode;\
            result_oldcitycode;result_oldcity;result_district\r\n\
            7 c rue saint honore 75001 paris;1;48.8604;2.3441;7C Rue Saint-Honoré 75001 Paris;0.85;0;housenumber;\
            75101_8635_00007_c;7C;Rue Saint-Honoré;75001;Paris;75, Paris, Île-de-France;75101;75999;Lutèce;\
            Paris 1er Arrondissement\r\n\
            zzz;2;;;;;;;;;;;;;;;;\r\n";
        assert_eq!(String::from_utf8(search_csv(&index, &request).unwrap().body).unwrap(), expected);
    }

    #[test]
    fn splits_the_house_number_only_into_the_columns_named() {
        use addok_core::document::Document;
        use addok_core::index::{AlignedBytes, write};
        let number = |number: &str| format!(r#""{number}":{{"id":"66136_0001_{number}","banId":null,"x":0,"y":0,"lon":2.89,"lat":42.69}}"#);
        let street = format!(
            r#"{{"id":"66136_0001","banId":null,"name":"Rue Clément Marot","postcode":"66000","citycode":["66136"],"oldcitycode":null,"lon":2.89,"lat":42.69,"x":0,"y":0,"city":["Perpignan"],"oldcity":null,"context":"66, Pyrénées-Orientales, Occitanie","type":"street","importance":0.5,"housenumbers":{{{},{}}}}}"#,
            number("4"),
            number("12bis")
        );
        let mut bytes = AlignedBytes::default();
        write([Document::from_ndjson(&street).unwrap()], &mut bytes).unwrap();
        let index = Index::open(bytes).unwrap();
        let csv = "q\n12 BIS RUE CLEMENT MAROT PERPIGNAN\n4 RUE CLEMENT MAROT PERPIGNAN\nzzz\n";
        let answer = |names: &[&str]| {
            let mut request = Request {
                data: csv.as_bytes().to_vec(),
                filename: "addresses.csv".into(),
                ..Request::default()
            };
            let names = names.iter().map(|&name| name.to_owned()).collect();
            request.params.insert("result_columns".into(), names);
            let body = search_csv(&index, &request).unwrap().body;
            let lines: Vec<String> = String::from_utf8(body).unwrap().lines().map(str::to_owned).collect();
            lines
        };
        // Not named: addok-csv's columns alone, as before.
        let before = answer(&["result_label", "result_housenumber"]);
        assert!(before[0].ends_with(";result_district"), "{}", before[0]);
        assert!(before[1].contains(";12bis;"), "{}", before[1]);
        // Named: after addok-csv's columns, in their own order.
        let split = answer(&["result_num_complement_short", "result_label", "result_num"]);
        assert!(split[0].ends_with(";result_district;result_num;result_num_complement_short"), "{}", split[0]);
        assert_eq!(split[1], format!("{};12;b", before[1]));
        assert_eq!(split[2], format!("{};4;", before[2]));
        assert_eq!(split[3], format!("{};;", before[3]));
    }

    #[test]
    fn writes_the_scores_and_searches_the_limit_asked_for() {
        use addok_core::document::Document;
        use addok_core::index::{AlignedBytes, write};
        use addok_core::search::{Options, search_with};
        let street = |id: &str, name: &str, postcode: &str, city: &str| {
            format!(
                r#"{{"id":"{id}","banId":null,"name":"{name}","postcode":"{postcode}","citycode":["{}"],"oldcitycode":null,"lon":2.89,"lat":42.69,"x":0,"y":0,"city":["{city}"],"oldcity":null,"context":"","type":"street","importance":0.5}}"#,
                &id[..5]
            )
        };
        let streets = [
            street("66136_0001", "Rue Clément Marot", "66000", "Perpignan"),
            street("66136_0002", "Rue Marcel Aymé", "66100", "Perpignan"),
        ];
        let mut bytes = AlignedBytes::default();
        write(streets.map(|line| Document::from_ndjson(&line).unwrap()), &mut bytes).unwrap();
        let index = Index::open(bytes).unwrap();
        let query = "RUE MARCEL MAROT PERPIGNAN";
        let found = search_with(&index, query, &Options { limit: 2, ..Options::default() }).unwrap();
        let scores = |params: &[(&str, &str)]| {
            let data = format!("id;q\n1;{query}\n").into_bytes();
            let mut request = Request { data, filename: "a.csv".into(), ..Request::default() };
            request.params.insert("columns".into(), vec!["q".into()]);
            for &(name, value) in params {
                request.params.entry(name.into()).or_default().push(value.into());
            }
            let body = String::from_utf8(search_csv(&index, &request)?.body).unwrap();
            let mut lines = body.lines().map(|line| line.trim_start_matches('\u{feff}').split(';').collect::<Vec<_>>());
            let (header, row) = (lines.next().unwrap(), lines.next().unwrap());
            let cell = |name| row[header.iter().position(|&column| column == name).unwrap()].to_owned();
            Ok::<_, Error>((cell("result_score"), cell("result_score_next")))
        };
        let rounded = |x| python_float(crate::geocoded::round(x));
        let (score, next) = (python_float(found[0].score), python_float(found[1].score));
        assert_ne!(score, rounded(found[0].score));
        assert_eq!(scores(&[("limit", "2"), ("round_scores", "0")]).unwrap(), (score, next));
        assert_eq!(scores(&[]).unwrap(), (rounded(found[0].score), rounded(found[1].score)));
        for (name, value) in [("limit", "0"), ("round_scores", "maybe")] {
            let refused = scores(&[(name, value)]);
            assert_eq!(refused, Err(Error::BadRequest(format!("Invalid parameter \"{name}\": {value}"))));
        }
    }

    #[test]
    fn filters_each_row_by_the_columns_named() {
        use addok_core::document::Document;
        use addok_core::index::{AlignedBytes, write};
        let street = |id: &str, postcode: &str, city: &str| {
            format!(
                r#"{{"id":"{id}","banId":null,"name":"Rue Clément Marot","postcode":"{postcode}","citycode":["{}"],"oldcitycode":null,"lon":2.89,"lat":42.69,"x":0,"y":0,"city":["{city}"],"oldcity":null,"context":"","type":"street","importance":0.5}}"#,
                &id[..5]
            )
        };
        let streets = [street("66136_0001", "66000", "Perpignan"), street("69381_0001", "69001", "Lyon")];
        let mut bytes = AlignedBytes::default();
        write(streets.map(|line| Document::from_ndjson(&line).unwrap()), &mut bytes).unwrap();
        let index = Index::open(bytes).unwrap();
        let csv = "q;cp\nRUE CLEMENT MAROT;69001\nRUE CLEMENT MAROT;13001\nRUE CLEMENT MAROT;\n";
        let request = |params: &[(&str, &str)]| {
            let mut request = Request {
                data: csv.as_bytes().to_vec(),
                filename: "addresses.csv".into(),
                ..Request::default()
            };
            request.params.insert("columns".into(), vec!["q".into()]);
            for &(name, value) in params {
                request.params.entry(name.into()).or_default().push(value.into());
            }
            request
        };
        let body = search_csv(&index, &request(&[("postcode", "cp")])).unwrap().body;
        let lines: Vec<String> = String::from_utf8(body).unwrap().lines().map(str::to_owned).collect();
        assert!(lines[1].contains("69381_0001"), "{}", lines[1]);
        // A postcode no street holds: no result. An empty cell: no filter.
        assert!(!lines[2].contains("_0001"), "{}", lines[2]);
        assert!(lines[3].contains("_0001"), "{}", lines[3]);
        // A column the file lacks is refused, as a missing query column is.
        let refused = search_csv(&index, &request(&[("postcode", "zip")]));
        assert!(matches!(refused, Err(Error::BadRequest(title)) if title.starts_with("Cannot found column 'zip'")));
        // A position's columns go together, and must exist; addok-csv
        // ignores either fault.
        let refused = search_csv(&index, &request(&[("lat", "cp")]));
        assert!(matches!(refused, Err(Error::BadRequest(title)) if title == "\"lat\" names a column without \"lon\""));
        let refused = search_csv(&index, &request(&[("lat", "la"), ("lon", "cp")]));
        assert!(matches!(refused, Err(Error::BadRequest(title)) if title.starts_with("Cannot found column 'la'")));
        // A value that is not a number, or not a latitude, is refused,
        // naming its row, where addok-csv fails the whole request.
        let refused = search_csv(&index, &request(&[("lat", "q"), ("lon", "cp")]));
        let title = "invalid number \"RUE CLEMENT MAROT\" in column \"q\", row 1";
        assert!(matches!(&refused, Err(Error::BadRequest(refused)) if refused == title), "{refused:?}");
        let refused = search_csv(&index, &request(&[("lat", "cp"), ("lon", "cp")]));
        let title = "latitude \"69001\" out of range in column \"cp\", row 1";
        assert!(matches!(&refused, Err(Error::BadRequest(refused)) if refused == title), "{refused:?}");
    }
}
