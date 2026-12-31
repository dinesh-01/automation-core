use std::fs;
use std::path::Path;

use rust_slim::fixture;
use serde_json::{Map, Value};
use serde_json_path::JsonPath;

/// Slim fixture `utils.Json`: parse, read, check, validate and build JSON.
///
/// Paths are JSONPath (`$.id`, `$.user.name`, `$.items[0].price`, `$.items[*].id`).
/// A path may also omit the leading `$` (`id`, `user.name`).
#[derive(Default)]
pub struct Json;

#[fixture("utils.Json")]
impl Json {
    // ---------------------------------------------------------- parse / format

    pub fn is_valid_json(&self, json: String) -> bool {
        parse_json(&json).is_ok()
    }

    /// Compact JSON, or the parse error.
    pub fn parse(&self, json: String) -> Result<String, String> {
        Ok(compact(&parse_json(&json)?))
    }

    pub fn pretty_print(&self, json: String) -> Result<String, String> {
        serde_json::to_string_pretty(&parse_json(&json)?).map_err(|e| e.to_string())
    }

    pub fn minify(&self, json: String) -> Result<String, String> {
        self.parse(json)
    }

    /// Parse error text, or empty when `json` is valid.
    pub fn get_parse_error(&self, json: String) -> String {
        parse_json(&json).err().unwrap_or_default()
    }

    pub fn load_json_file(&self, path: String) -> Result<String, String> {
        tracing::info!("Loading JSON from {path}");
        let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        parse_json(&text)?;
        Ok(text)
    }

    pub fn save_json_file(&self, json: String, path: String) -> Result<(), String> {
        tracing::info!("Saving JSON to {path}");
        let pretty = self.pretty_print(json)?;
        if let Some(parent) = Path::new(&path).parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&path, pretty).map_err(|e| e.to_string())
    }

    // ---------------------------------------------------------- read

    /// Value at `path` as text. Strings are unquoted; other types are compact JSON.
    pub fn get_value(&self, json: String, path: String) -> Result<String, String> {
        Ok(display_value(one(&parse_json(&json)?, &path)?))
    }

    pub fn get_string(&self, json: String, path: String) -> Result<String, String> {
        match one(&parse_json(&json)?, &path)? {
            Value::String(text) => Ok(text.clone()),
            other => Err(type_error(&path, "string", other)),
        }
    }

    pub fn get_number(&self, json: String, path: String) -> Result<String, String> {
        match one(&parse_json(&json)?, &path)? {
            Value::Number(number) => Ok(number.to_string()),
            other => Err(type_error(&path, "number", other)),
        }
    }

    pub fn get_boolean(&self, json: String, path: String) -> Result<bool, String> {
        match one(&parse_json(&json)?, &path)? {
            Value::Bool(value) => Ok(*value),
            other => Err(type_error(&path, "boolean", other)),
        }
    }

    pub fn get_object(&self, json: String, path: String) -> Result<String, String> {
        match one(&parse_json(&json)?, &path)? {
            value @ Value::Object(_) => Ok(compact(value)),
            other => Err(type_error(&path, "object", other)),
        }
    }

    pub fn get_array(&self, json: String, path: String) -> Result<String, String> {
        match one(&parse_json(&json)?, &path)? {
            value @ Value::Array(_) => Ok(compact(value)),
            other => Err(type_error(&path, "array", other)),
        }
    }

    pub fn get_type(&self, json: String, path: String) -> Result<String, String> {
        Ok(type_name(one(&parse_json(&json)?, &path)?).to_string())
    }

    /// Every match of `path`, as a JSON array.
    pub fn get_values(&self, json: String, path: String) -> Result<String, String> {
        let value = parse_json(&json)?;
        let nodes = query_all(&value, &path)?;
        Ok(compact(&Value::Array(nodes.into_iter().cloned().collect())))
    }

    // ---------------------------------------------------------- presence / type

    pub fn has_path(&self, json: String, path: String) -> Result<bool, String> {
        Ok(!query_all(&parse_json(&json)?, &path)?.is_empty())
    }

    pub fn has_key(&self, json: String, key: String) -> Result<bool, String> {
        match parse_json(&json)? {
            Value::Object(map) => Ok(map.contains_key(&key)),
            other => Err(format!("JSON is {}, not an object", type_name(&other))),
        }
    }

    pub fn is_null(&self, json: String, path: String) -> Result<bool, String> {
        Ok(one(&parse_json(&json)?, &path)?.is_null())
    }

    pub fn is_object(&self, json: String, path: String) -> Result<bool, String> {
        Ok(one(&parse_json(&json)?, &path)?.is_object())
    }

    pub fn is_array(&self, json: String, path: String) -> Result<bool, String> {
        Ok(one(&parse_json(&json)?, &path)?.is_array())
    }

    pub fn is_string(&self, json: String, path: String) -> Result<bool, String> {
        Ok(one(&parse_json(&json)?, &path)?.is_string())
    }

    pub fn is_number(&self, json: String, path: String) -> Result<bool, String> {
        Ok(one(&parse_json(&json)?, &path)?.is_number())
    }

    pub fn is_boolean(&self, json: String, path: String) -> Result<bool, String> {
        Ok(one(&parse_json(&json)?, &path)?.is_boolean())
    }

    /// Empty string, empty array or empty object.
    pub fn is_empty(&self, json: String, path: String) -> Result<bool, String> {
        Ok(is_empty_value(one(&parse_json(&json)?, &path)?))
    }

    // ---------------------------------------------------------- value checks

    pub fn value_equals(
        &self,
        json: String,
        path: String,
        expected: String,
    ) -> Result<bool, String> {
        Ok(values_equal(one(&parse_json(&json)?, &path)?, &expected))
    }

    pub fn value_equals_ignore_case(
        &self,
        json: String,
        path: String,
        expected: String,
    ) -> Result<bool, String> {
        let actual = display_value(one(&parse_json(&json)?, &path)?);
        Ok(actual.eq_ignore_ascii_case(&expected)
            || actual.to_lowercase() == expected.to_lowercase())
    }

    pub fn value_contains(&self, json: String, path: String, text: String) -> Result<bool, String> {
        match one(&parse_json(&json)?, &path)? {
            Value::String(value) => Ok(value.contains(&text)),
            other => Err(type_error(&path, "string", other)),
        }
    }

    pub fn value_matches(&self, json: String, path: String, regex: String) -> Result<bool, String> {
        let value = match one(&parse_json(&json)?, &path)? {
            Value::String(value) => value.clone(),
            other => display_value(other),
        };
        let pattern = fancy_regex::Regex::new(&regex).map_err(|e| e.to_string())?;
        pattern.is_match(&value).map_err(|e| e.to_string())
    }

    pub fn number_equals(
        &self,
        json: String,
        path: String,
        expected: String,
    ) -> Result<bool, String> {
        Ok(number_at(&parse_json(&json)?, &path)? == parse_f64(&expected)?)
    }

    /// `operator` is `<`, `>`, `<=`, `>=`, `==`, `equal` or `!=`.
    pub fn number_compare(
        &self,
        json: String,
        path: String,
        operator: String,
        expected: String,
    ) -> Result<bool, String> {
        compare_numbers(
            number_at(&parse_json(&json)?, &path)?,
            &operator,
            parse_f64(&expected)?,
        )
    }

    pub fn boolean_equals(
        &self,
        json: String,
        path: String,
        expected: String,
    ) -> Result<bool, String> {
        let expected = parse_bool(&expected)?;
        match one(&parse_json(&json)?, &path)? {
            Value::Bool(value) => Ok(*value == expected),
            other => Err(type_error(&path, "boolean", other)),
        }
    }

    /// Deep equality, ignoring key order and spacing.
    pub fn json_equals(&self, left: String, right: String) -> Result<bool, String> {
        Ok(parse_json(&left)? == parse_json(&right)?)
    }

    /// True when `json` contains every key and value in `subset`. Extra fields are allowed.
    pub fn json_contains(&self, json: String, subset: String) -> Result<bool, String> {
        Ok(contains_value(&parse_json(&json)?, &parse_json(&subset)?))
    }

    // ---------------------------------------------------------- objects

    pub fn get_keys(&self, json: String, path: String) -> Result<String, String> {
        Ok(object_at(&parse_json(&json)?, &path)?
            .keys()
            .cloned()
            .collect::<Vec<_>>()
            .join(","))
    }

    pub fn get_key_count(&self, json: String, path: String) -> Result<i64, String> {
        Ok(object_at(&parse_json(&json)?, &path)?.len() as i64)
    }

    /// `keys` is a comma-separated list.
    pub fn has_keys(&self, json: String, path: String, keys: String) -> Result<bool, String> {
        let document = parse_json(&json)?;
        let object = object_at(&document, &path)?;
        Ok(split_list(&keys).iter().all(|key| object.contains_key(key)))
    }

    pub fn has_only_keys(&self, json: String, path: String, keys: String) -> Result<bool, String> {
        let document = parse_json(&json)?;
        let object = object_at(&document, &path)?;
        let expected = split_list(&keys);
        Ok(object.len() == expected.len() && expected.iter().all(|key| object.contains_key(key)))
    }

    pub fn get_key_value(&self, json: String, path: String, key: String) -> Result<String, String> {
        object_at(&parse_json(&json)?, &path)?
            .get(&key)
            .map(display_value)
            .ok_or_else(|| format!("Key '{key}' was not found at {path}"))
    }

    // ---------------------------------------------------------- arrays

    pub fn get_array_length(&self, json: String, path: String) -> Result<i64, String> {
        Ok(array_at(&parse_json(&json)?, &path)?.len() as i64)
    }

    pub fn get_array_item(
        &self,
        json: String,
        path: String,
        index: String,
    ) -> Result<String, String> {
        let document = parse_json(&json)?;
        let array = array_at(&document, &path)?;
        let index = parse_index(&index, array.len())?;
        Ok(display_value(&array[index]))
    }

    pub fn array_contains(
        &self,
        json: String,
        path: String,
        value: String,
    ) -> Result<bool, String> {
        let expected = parse_literal(&value);
        Ok(array_at(&parse_json(&json)?, &path)?
            .iter()
            .any(|item| item == &expected || display_value(item) == value))
    }

    pub fn array_contains_object(
        &self,
        json: String,
        path: String,
        subset: String,
    ) -> Result<bool, String> {
        let subset = parse_json(&subset)?;
        Ok(array_at(&parse_json(&json)?, &path)?
            .iter()
            .any(|item| contains_value(item, &subset)))
    }

    pub fn array_is_empty(&self, json: String, path: String) -> Result<bool, String> {
        Ok(array_at(&parse_json(&json)?, &path)?.is_empty())
    }

    /// `order` is `asc` or `desc`.
    pub fn array_is_sorted(
        &self,
        json: String,
        path: String,
        order: String,
    ) -> Result<bool, String> {
        let document = parse_json(&json)?;
        let array = array_at(&document, &path)?;
        let descending = match order.trim().to_ascii_lowercase().as_str() {
            "asc" | "ascending" => false,
            "desc" | "descending" => true,
            other => return Err(format!("Unknown sort order '{other}'")),
        };
        Ok(array.windows(2).all(|pair| {
            let ordering = compare_sort_values(&pair[0], &pair[1]);
            if descending {
                ordering != std::cmp::Ordering::Less
            } else {
                ordering != std::cmp::Ordering::Greater
            }
        }))
    }

    pub fn array_unique(&self, json: String, path: String) -> Result<bool, String> {
        let document = parse_json(&json)?;
        let array = array_at(&document, &path)?;
        let mut seen = Vec::new();
        for item in array {
            let key = compact(item);
            if seen.contains(&key) {
                return Ok(false);
            }
            seen.push(key);
        }
        Ok(true)
    }

    /// First object index where `key` equals `value`, or `-1`.
    pub fn find_index(
        &self,
        json: String,
        path: String,
        key: String,
        value: String,
    ) -> Result<i64, String> {
        let document = parse_json(&json)?;
        let array = array_at(&document, &path)?;
        Ok(array
            .iter()
            .position(|item| {
                item.get(&key)
                    .is_some_and(|found| values_equal(found, &value))
            })
            .map(|index| index as i64)
            .unwrap_or(-1))
    }

    pub fn filter_array(
        &self,
        json: String,
        path: String,
        key: String,
        value: String,
    ) -> Result<String, String> {
        let document = parse_json(&json)?;
        let filtered: Vec<Value> = array_at(&document, &path)?
            .iter()
            .filter(|item| {
                item.get(&key)
                    .is_some_and(|found| values_equal(found, &value))
            })
            .cloned()
            .collect();
        Ok(compact(&Value::Array(filtered)))
    }

    // ---------------------------------------------------------- validation

    /// `paths` is a comma-separated list of JSONPath expressions.
    pub fn require_paths(&self, json: String, paths: String) -> Result<bool, String> {
        let value = parse_json(&json)?;
        for path in split_list(&paths) {
            if query_all(&value, &path)?.is_empty() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// `types` is `path=type` pairs, comma-separated. Types: object, array, string, number, boolean, null.
    pub fn require_types(&self, json: String, types: String) -> Result<bool, String> {
        let value = parse_json(&json)?;
        for pair in split_list(&types) {
            let (path, expected) = pair
                .split_once('=')
                .ok_or_else(|| format!("Expected path=type, got '{pair}'"))?;
            let actual = type_name(one(&value, path.trim())?);
            if actual != expected.trim() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub fn require_non_null(&self, json: String, paths: String) -> Result<bool, String> {
        let value = parse_json(&json)?;
        for path in split_list(&paths) {
            if one(&value, &path)?.is_null() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub fn string_min_length(
        &self,
        json: String,
        path: String,
        min: String,
    ) -> Result<bool, String> {
        Ok(string_at(&parse_json(&json)?, &path)?.chars().count() >= parse_usize(&min)?)
    }

    pub fn string_max_length(
        &self,
        json: String,
        path: String,
        max: String,
    ) -> Result<bool, String> {
        Ok(string_at(&parse_json(&json)?, &path)?.chars().count() <= parse_usize(&max)?)
    }

    pub fn number_min(&self, json: String, path: String, min: String) -> Result<bool, String> {
        Ok(number_at(&parse_json(&json)?, &path)? >= parse_f64(&min)?)
    }

    pub fn number_max(&self, json: String, path: String, max: String) -> Result<bool, String> {
        Ok(number_at(&parse_json(&json)?, &path)? <= parse_f64(&max)?)
    }

    pub fn array_min_length(
        &self,
        json: String,
        path: String,
        min: String,
    ) -> Result<bool, String> {
        Ok(array_at(&parse_json(&json)?, &path)?.len() >= parse_usize(&min)?)
    }

    pub fn array_max_length(
        &self,
        json: String,
        path: String,
        max: String,
    ) -> Result<bool, String> {
        Ok(array_at(&parse_json(&json)?, &path)?.len() <= parse_usize(&max)?)
    }

    /// `allowed` is a comma-separated list.
    pub fn value_in(&self, json: String, path: String, allowed: String) -> Result<bool, String> {
        let document = parse_json(&json)?;
        let actual = one(&document, &path)?;
        Ok(split_list(&allowed)
            .iter()
            .any(|item| values_equal(actual, item)))
    }

    /// `schema` is JSON Schema text, or a path to a `.json` schema file.
    pub fn matches_schema(&self, json: String, schema: String) -> Result<bool, String> {
        Ok(schema_errors(&json, &schema)?.is_empty())
    }

    /// Schema errors joined with `; `, or empty when the document is valid.
    pub fn get_schema_errors(&self, json: String, schema: String) -> Result<String, String> {
        Ok(schema_errors(&json, &schema)?.join("; "))
    }

    // ---------------------------------------------------------- build / change

    pub fn new_object(&self) -> String {
        "{}".into()
    }

    pub fn new_array(&self) -> String {
        "[]".into()
    }

    /// Sets `path`. `value` is parsed as JSON when possible, otherwise stored as a string.
    pub fn set_value(&self, json: String, path: String, value: String) -> Result<String, String> {
        let mut document = parse_json(&json)?;
        set_at(&mut document, &path, parse_literal(&value))?;
        Ok(compact(&document))
    }

    pub fn set_string(&self, json: String, path: String, value: String) -> Result<String, String> {
        let mut document = parse_json(&json)?;
        set_at(&mut document, &path, Value::String(value))?;
        Ok(compact(&document))
    }

    pub fn remove_path(&self, json: String, path: String) -> Result<String, String> {
        let mut document = parse_json(&json)?;
        remove_at(&mut document, &path)?;
        Ok(compact(&document))
    }

    /// Deep-merge `extra` into `json`. Both must be objects.
    pub fn merge(&self, json: String, extra: String) -> Result<String, String> {
        let mut document = parse_json(&json)?;
        merge_value(&mut document, parse_json(&extra)?)?;
        Ok(compact(&document))
    }

    pub fn append_array_item(
        &self,
        json: String,
        path: String,
        value: String,
    ) -> Result<String, String> {
        let mut document = parse_json(&json)?;
        match one_mut(&mut document, &path)? {
            Value::Array(array) => array.push(parse_literal(&value)),
            other => return Err(type_error(&path, "array", other)),
        }
        Ok(compact(&document))
    }

    pub fn put_key(&self, json: String, key: String, value: String) -> Result<String, String> {
        let mut document = parse_json(&json)?;
        match &mut document {
            Value::Object(map) => {
                map.insert(key, parse_literal(&value));
            }
            other => {
                return Err(format!("JSON is {}, not an object", type_name(other)));
            }
        }
        Ok(compact(&document))
    }
}

fn parse_json(text: &str) -> Result<Value, String> {
    serde_json::from_str(text.trim()).map_err(|e| e.to_string())
}

fn compact(value: &Value) -> String {
    value.to_string()
}

fn normalize_path(path: &str) -> String {
    let path = path.trim();
    if path.is_empty() || path == "$" {
        "$".into()
    } else if path.starts_with('$') {
        path.to_string()
    } else if path.starts_with('[') {
        format!("${path}")
    } else {
        format!("$.{path}")
    }
}

fn query_all<'a>(value: &'a Value, path: &str) -> Result<Vec<&'a Value>, String> {
    let parsed = JsonPath::parse(&normalize_path(path)).map_err(|e| e.to_string())?;
    Ok(parsed.query(value).all())
}

fn one<'a>(value: &'a Value, path: &str) -> Result<&'a Value, String> {
    let nodes = query_all(value, path)?;
    match nodes.as_slice() {
        [node] => Ok(*node),
        [] => Err(format!("Path {path} was not found")),
        _ => Err(format!(
            "Path {path} matched {} values; use getValues",
            nodes.len()
        )),
    }
}

fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn type_error(path: &str, expected: &str, value: &Value) -> String {
    format!("Path {path} is {}, not {expected}", type_name(value))
}

fn display_value(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => "null".into(),
        other => compact(other),
    }
}

fn is_empty_value(value: &Value) -> bool {
    match value {
        Value::String(text) => text.is_empty(),
        Value::Array(items) => items.is_empty(),
        Value::Object(map) => map.is_empty(),
        _ => false,
    }
}

fn parse_literal(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.to_string()))
}

fn values_equal(actual: &Value, expected: &str) -> bool {
    display_value(actual) == expected || actual == &parse_literal(expected)
}

fn parse_f64(text: &str) -> Result<f64, String> {
    text.trim()
        .parse()
        .map_err(|e| format!("Invalid number '{text}': {e}"))
}

fn parse_bool(text: &str) -> Result<bool, String> {
    match text.trim().to_ascii_lowercase().as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        other => Err(format!("Invalid boolean '{other}'")),
    }
}

fn parse_usize(text: &str) -> Result<usize, String> {
    text.trim()
        .parse()
        .map_err(|e| format!("Invalid number '{text}': {e}"))
}

fn number_at(value: &Value, path: &str) -> Result<f64, String> {
    match one(value, path)? {
        Value::Number(number) => number
            .as_f64()
            .ok_or_else(|| format!("Path {path} is not a finite number")),
        other => Err(type_error(path, "number", other)),
    }
}

fn string_at<'a>(value: &'a Value, path: &str) -> Result<&'a str, String> {
    match one(value, path)? {
        Value::String(text) => Ok(text),
        other => Err(type_error(path, "string", other)),
    }
}

fn object_at<'a>(value: &'a Value, path: &str) -> Result<&'a Map<String, Value>, String> {
    match one(value, path)? {
        Value::Object(map) => Ok(map),
        other => Err(type_error(path, "object", other)),
    }
}

fn array_at<'a>(value: &'a Value, path: &str) -> Result<&'a Vec<Value>, String> {
    match one(value, path)? {
        Value::Array(array) => Ok(array),
        other => Err(type_error(path, "array", other)),
    }
}

fn compare_numbers(left: f64, operator: &str, right: f64) -> Result<bool, String> {
    match operator.trim() {
        "<" => Ok(left < right),
        ">" => Ok(left > right),
        "<=" => Ok(left <= right),
        ">=" => Ok(left >= right),
        "==" | "equal" => Ok(left == right),
        "!=" => Ok(left != right),
        other => Err(format!("Unknown operator '{other}'")),
    }
}

fn parse_index(index: &str, length: usize) -> Result<usize, String> {
    let index: i64 = index
        .trim()
        .parse()
        .map_err(|e| format!("Invalid index '{index}': {e}"))?;
    let resolved = if index < 0 {
        length as i64 + index
    } else {
        index
    };
    if resolved < 0 || resolved as usize >= length {
        Err(format!(
            "Index {index} is out of bounds for length {length}"
        ))
    } else {
        Ok(resolved as usize)
    }
}

fn compare_sort_values(left: &Value, right: &Value) -> std::cmp::Ordering {
    match (left, right) {
        (Value::Number(a), Value::Number(b)) => a
            .as_f64()
            .partial_cmp(&b.as_f64())
            .unwrap_or(std::cmp::Ordering::Equal),
        (Value::String(a), Value::String(b)) => a.cmp(b),
        _ => display_value(left).cmp(&display_value(right)),
    }
}

fn split_list(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(ToString::to_string)
        .collect()
}

fn contains_value(actual: &Value, expected: &Value) -> bool {
    match (actual, expected) {
        (Value::Object(actual), Value::Object(expected)) => expected.iter().all(|(key, value)| {
            actual
                .get(key)
                .is_some_and(|found| contains_value(found, value))
        }),
        (Value::Array(actual), Value::Array(expected)) => expected
            .iter()
            .all(|item| actual.iter().any(|found| contains_value(found, item))),
        _ => actual == expected,
    }
}

fn schema_text(schema: &str) -> Result<String, String> {
    let trimmed = schema.trim();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        Ok(trimmed.to_string())
    } else {
        fs::read_to_string(trimmed).map_err(|e| format!("Could not read schema '{trimmed}': {e}"))
    }
}

fn schema_errors(json: &str, schema: &str) -> Result<Vec<String>, String> {
    let instance = parse_json(json)?;
    let schema = parse_json(&schema_text(schema)?)?;
    let validator = jsonschema::validator_for(&schema).map_err(|e| e.to_string())?;
    Ok(validator
        .iter_errors(&instance)
        .map(|error| error.to_string())
        .collect())
}

#[derive(Debug)]
enum Segment {
    Key(String),
    Index(i64),
}

fn definite_path(path: &str) -> Result<Vec<Segment>, String> {
    let path = normalize_path(path);
    if path.contains('*') || path.contains("..") || path.contains('?') || path.contains(',') {
        return Err(format!(
            "Path {path} is not a definite path; set and remove need one location"
        ));
    }
    let mut chars = path.chars().peekable();
    if chars.next() != Some('$') {
        return Err(format!("Path {path} must start with $"));
    }
    let mut segments = Vec::new();
    while let Some(ch) = chars.peek().copied() {
        match ch {
            '.' => {
                chars.next();
                let mut key = String::new();
                while let Some(next) = chars.peek().copied() {
                    if next == '.' || next == '[' {
                        break;
                    }
                    key.push(next);
                    chars.next();
                }
                if key.is_empty() {
                    return Err(format!("Path {path} has an empty key"));
                }
                segments.push(Segment::Key(key));
            }
            '[' => {
                chars.next();
                let mut inner = String::new();
                let mut quoted = None;
                for next in chars.by_ref() {
                    if let Some(quote) = quoted {
                        if next == quote {
                            quoted = None;
                        } else {
                            inner.push(next);
                        }
                    } else if next == '\'' || next == '"' {
                        quoted = Some(next);
                    } else if next == ']' {
                        break;
                    } else {
                        inner.push(next);
                    }
                }
                let inner = inner.trim();
                if inner.is_empty() {
                    return Err(format!("Path {path} has an empty selector"));
                }
                if let Ok(index) = inner.parse::<i64>() {
                    segments.push(Segment::Index(index));
                } else {
                    segments.push(Segment::Key(inner.to_string()));
                }
            }
            other => return Err(format!("Unexpected '{other}' in path {path}")),
        }
    }
    Ok(segments)
}

fn resolve_index(index: i64, length: usize) -> Result<usize, String> {
    parse_index(&index.to_string(), length)
}

fn one_mut<'a>(value: &'a mut Value, path: &str) -> Result<&'a mut Value, String> {
    let segments = definite_path(path)?;
    walk_mut(value, &segments)
}

fn walk_mut<'a>(value: &'a mut Value, segments: &[Segment]) -> Result<&'a mut Value, String> {
    let mut current = value;
    for segment in segments {
        current = match (segment, current) {
            (Segment::Key(key), Value::Object(map)) => map
                .get_mut(key)
                .ok_or_else(|| format!("Key '{key}' was not found"))?,
            (Segment::Index(index), Value::Array(array)) => {
                let index = resolve_index(*index, array.len())?;
                &mut array[index]
            }
            (Segment::Key(key), other) => {
                return Err(format!("Cannot read key '{key}' on {}", type_name(other)));
            }
            (Segment::Index(index), other) => {
                return Err(format!("Cannot read index {index} on {}", type_name(other)));
            }
        };
    }
    Ok(current)
}

fn set_at(document: &mut Value, path: &str, value: Value) -> Result<(), String> {
    let segments = definite_path(path)?;
    if segments.is_empty() {
        *document = value;
        return Ok(());
    }
    let (last, parent_path) = segments.split_last().unwrap();
    let parent = walk_mut(document, parent_path)?;
    match (last, parent) {
        (Segment::Key(key), Value::Object(map)) => {
            map.insert(key.clone(), value);
            Ok(())
        }
        (Segment::Key(key), other) => {
            Err(format!("Cannot set key '{key}' on {}", type_name(other)))
        }
        (Segment::Index(index), Value::Array(array)) => {
            let index = resolve_index(*index, array.len())?;
            array[index] = value;
            Ok(())
        }
        (Segment::Index(index), other) => {
            Err(format!("Cannot set index {index} on {}", type_name(other)))
        }
    }
}

fn remove_at(document: &mut Value, path: &str) -> Result<(), String> {
    let segments = definite_path(path)?;
    let (last, parent_path) = segments
        .split_last()
        .ok_or_else(|| "Cannot remove the whole document".to_string())?;
    let parent = walk_mut(document, parent_path)?;
    match (last, parent) {
        (Segment::Key(key), Value::Object(map)) => {
            map.remove(key)
                .ok_or_else(|| format!("Key '{key}' was not found"))?;
            Ok(())
        }
        (Segment::Index(index), Value::Array(array)) => {
            let index = resolve_index(*index, array.len())?;
            array.remove(index);
            Ok(())
        }
        (Segment::Key(key), other) => Err(format!(
            "Cannot remove key '{key}' from {}",
            type_name(other)
        )),
        (Segment::Index(index), other) => Err(format!(
            "Cannot remove index {index} from {}",
            type_name(other)
        )),
    }
}

fn merge_value(target: &mut Value, extra: Value) -> Result<(), String> {
    match (target, extra) {
        (Value::Object(target), Value::Object(extra)) => {
            for (key, value) in extra {
                match target.get_mut(&key) {
                    Some(existing) if existing.is_object() && value.is_object() => {
                        merge_value(existing, value)?;
                    }
                    _ => {
                        target.insert(key, value);
                    }
                }
            }
            Ok(())
        }
        (target, _) => Err(format!("JSON is {}, not an object", type_name(target))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
        "id": 101,
        "name": "Lamp",
        "active": true,
        "note": null,
        "user": { "name": "Ada", "email": "ada@example.com" },
        "tags": ["home", "light"],
        "items": [
            { "sku": "A1", "price": 10 },
            { "sku": "B2", "price": 20 }
        ]
    }"#;

    fn json() -> Json {
        Json
    }

    #[test]
    fn parse_format_and_files() {
        let fixture = json();
        assert!(fixture.is_valid_json(SAMPLE.into()));
        assert!(!fixture.is_valid_json("{".into()));
        assert_eq!(
            fixture.parse(" { \"a\" : 1 } ".into()).unwrap(),
            "{\"a\":1}"
        );
        assert!(fixture.pretty_print(SAMPLE.into()).unwrap().contains('\n'));
        assert_eq!(fixture.minify("{\"a\":1}".into()).unwrap(), "{\"a\":1}");
        assert!(!fixture.get_parse_error("{".into()).is_empty());
        assert_eq!(fixture.get_parse_error("[]".into()), "");

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("item.json");
        fixture
            .save_json_file(SAMPLE.into(), path.to_string_lossy().into())
            .unwrap();
        let loaded = fixture
            .load_json_file(path.to_string_lossy().into())
            .unwrap();
        assert!(fixture.json_equals(loaded, SAMPLE.into()).unwrap());
    }

    #[test]
    fn reads_typed_values_and_paths() {
        let fixture = json();
        assert_eq!(
            fixture.get_value(SAMPLE.into(), "$.id".into()).unwrap(),
            "101"
        );
        assert_eq!(
            fixture.get_string(SAMPLE.into(), "$.name".into()).unwrap(),
            "Lamp"
        );
        assert_eq!(
            fixture.get_number(SAMPLE.into(), "id".into()).unwrap(),
            "101"
        );
        assert!(
            fixture
                .get_boolean(SAMPLE.into(), "$.active".into())
                .unwrap()
        );
        assert!(
            fixture
                .get_object(SAMPLE.into(), "$.user".into())
                .unwrap()
                .contains("Ada")
        );
        assert_eq!(
            fixture.get_array(SAMPLE.into(), "$.tags".into()).unwrap(),
            "[\"home\",\"light\"]"
        );
        assert_eq!(
            fixture.get_type(SAMPLE.into(), "$.note".into()).unwrap(),
            "null"
        );
        assert_eq!(
            fixture
                .get_values(SAMPLE.into(), "$.items[*].sku".into())
                .unwrap(),
            "[\"A1\",\"B2\"]"
        );
        assert!(fixture.get_string(SAMPLE.into(), "$.id".into()).is_err());
    }

    #[test]
    fn presence_type_and_value_checks() {
        let fixture = json();
        assert!(
            fixture
                .has_path(SAMPLE.into(), "$.user.email".into())
                .unwrap()
        );
        assert!(!fixture.has_path(SAMPLE.into(), "$.missing".into()).unwrap());
        assert!(fixture.has_key(SAMPLE.into(), "id".into()).unwrap());
        assert!(fixture.is_null(SAMPLE.into(), "$.note".into()).unwrap());
        assert!(fixture.is_object(SAMPLE.into(), "$.user".into()).unwrap());
        assert!(fixture.is_array(SAMPLE.into(), "$.items".into()).unwrap());
        assert!(fixture.is_string(SAMPLE.into(), "$.name".into()).unwrap());
        assert!(fixture.is_number(SAMPLE.into(), "$.id".into()).unwrap());
        assert!(
            fixture
                .is_boolean(SAMPLE.into(), "$.active".into())
                .unwrap()
        );
        assert!(
            fixture
                .is_empty("{\"a\":\"\"}".into(), "$.a".into())
                .unwrap()
        );
        assert!(
            fixture
                .value_equals(SAMPLE.into(), "$.name".into(), "Lamp".into())
                .unwrap()
        );
        assert!(
            fixture
                .value_equals_ignore_case(SAMPLE.into(), "$.name".into(), "lamp".into())
                .unwrap()
        );
        assert!(
            fixture
                .value_contains(SAMPLE.into(), "$.user.email".into(), "@example".into())
                .unwrap()
        );
        assert!(
            fixture
                .value_matches(
                    SAMPLE.into(),
                    "$.user.email".into(),
                    r".+@example\.com".into()
                )
                .unwrap()
        );
        assert!(
            fixture
                .number_equals(SAMPLE.into(), "$.id".into(), "101".into())
                .unwrap()
        );
        assert!(
            fixture
                .number_compare(SAMPLE.into(), "$.id".into(), ">".into(), "100".into())
                .unwrap()
        );
        assert!(
            fixture
                .boolean_equals(SAMPLE.into(), "$.active".into(), "true".into())
                .unwrap()
        );
        assert!(
            fixture
                .json_equals("{\"b\":2,\"a\":1}".into(), "{\"a\":1,\"b\":2}".into())
                .unwrap()
        );
        assert!(
            fixture
                .json_contains(SAMPLE.into(), "{\"id\":101,\"name\":\"Lamp\"}".into())
                .unwrap()
        );
    }

    #[test]
    fn objects_and_arrays() {
        let fixture = json();
        assert!(
            fixture
                .get_keys(SAMPLE.into(), "$.user".into())
                .unwrap()
                .contains("email")
        );
        assert_eq!(
            fixture
                .get_key_count(SAMPLE.into(), "$.user".into())
                .unwrap(),
            2
        );
        assert!(
            fixture
                .has_keys(SAMPLE.into(), "$".into(), "id,name,user".into())
                .unwrap()
        );
        assert!(
            fixture
                .has_only_keys(SAMPLE.into(), "$.user".into(), "name,email".into())
                .unwrap()
        );
        assert_eq!(
            fixture
                .get_key_value(SAMPLE.into(), "$.user".into(), "name".into())
                .unwrap(),
            "Ada"
        );
        assert_eq!(
            fixture
                .get_array_length(SAMPLE.into(), "$.items".into())
                .unwrap(),
            2
        );
        assert_eq!(
            fixture
                .get_array_item(SAMPLE.into(), "$.tags".into(), "0".into())
                .unwrap(),
            "home"
        );
        assert!(
            fixture
                .array_contains(SAMPLE.into(), "$.tags".into(), "light".into())
                .unwrap()
        );
        assert!(
            fixture
                .array_contains_object(SAMPLE.into(), "$.items".into(), "{\"sku\":\"B2\"}".into())
                .unwrap()
        );
        assert!(
            !fixture
                .array_is_empty(SAMPLE.into(), "$.items".into())
                .unwrap()
        );
        assert!(
            fixture
                .array_is_sorted("[1,2,3]".into(), "$".into(), "asc".into())
                .unwrap()
        );
        assert!(
            fixture
                .array_unique(SAMPLE.into(), "$.tags".into())
                .unwrap()
        );
        assert_eq!(
            fixture
                .find_index(SAMPLE.into(), "$.items".into(), "sku".into(), "B2".into())
                .unwrap(),
            1
        );
        assert!(
            fixture
                .filter_array(SAMPLE.into(), "$.items".into(), "sku".into(), "A1".into())
                .unwrap()
                .contains("A1")
        );
    }

    #[test]
    fn validation_and_schema() {
        let fixture = json();
        assert!(
            fixture
                .require_paths(SAMPLE.into(), "$.id,$.name,$.items".into())
                .unwrap()
        );
        assert!(
            fixture
                .require_types(
                    SAMPLE.into(),
                    "$.id=number,$.name=string,$.items=array".into()
                )
                .unwrap()
        );
        assert!(
            fixture
                .require_non_null(SAMPLE.into(), "$.id,$.name".into())
                .unwrap()
        );
        assert!(
            !fixture
                .require_non_null(SAMPLE.into(), "$.note".into())
                .unwrap()
        );
        assert!(
            fixture
                .string_min_length(SAMPLE.into(), "$.name".into(), "3".into())
                .unwrap()
        );
        assert!(
            fixture
                .string_max_length(SAMPLE.into(), "$.name".into(), "10".into())
                .unwrap()
        );
        assert!(
            fixture
                .number_min(SAMPLE.into(), "$.id".into(), "100".into())
                .unwrap()
        );
        assert!(
            fixture
                .number_max(SAMPLE.into(), "$.id".into(), "200".into())
                .unwrap()
        );
        assert!(
            fixture
                .array_min_length(SAMPLE.into(), "$.items".into(), "1".into())
                .unwrap()
        );
        assert!(
            fixture
                .array_max_length(SAMPLE.into(), "$.items".into(), "5".into())
                .unwrap()
        );
        assert!(
            fixture
                .value_in(SAMPLE.into(), "$.name".into(), "Lamp,Chair".into())
                .unwrap()
        );

        let schema = r#"{"type":"object","required":["id","name"],"properties":{"id":{"type":"number"},"name":{"type":"string"}}}"#;
        assert!(
            fixture
                .matches_schema(SAMPLE.into(), schema.into())
                .unwrap()
        );
        assert_eq!(
            fixture
                .get_schema_errors(SAMPLE.into(), schema.into())
                .unwrap(),
            ""
        );
        assert!(
            !fixture
                .matches_schema("{\"id\":\"x\"}".into(), schema.into())
                .unwrap()
        );
        assert!(
            !fixture
                .get_schema_errors("{\"id\":\"x\"}".into(), schema.into())
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn builds_and_changes_documents() {
        let fixture = json();
        assert_eq!(fixture.new_object(), "{}");
        assert_eq!(fixture.new_array(), "[]");
        let with_id = fixture
            .set_value("{}".into(), "$.id".into(), "7".into())
            .unwrap();
        assert_eq!(with_id, "{\"id\":7}");
        let with_code = fixture
            .set_string(with_id, "$.code".into(), "7".into())
            .unwrap();
        assert!(with_code.contains("\"code\":\"7\""));
        let with_key = fixture
            .put_key(with_code, "ok".into(), "true".into())
            .unwrap();
        assert!(with_key.contains("\"ok\":true"));
        let merged = fixture
            .merge(with_key, "{\"user\":{\"name\":\"Ada\"}}".into())
            .unwrap();
        assert!(merged.contains("Ada"));
        let array = fixture
            .append_array_item("{\"tags\":[]}".into(), "$.tags".into(), "home".into())
            .unwrap();
        assert_eq!(array, "{\"tags\":[\"home\"]}");
        let removed = fixture.remove_path(array, "$.tags[0]".into()).unwrap();
        assert_eq!(removed, "{\"tags\":[]}");
    }
}
