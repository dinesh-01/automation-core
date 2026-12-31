//! Step-by-step execution for an interactive debug run.
//!
//! FitNesse sends a whole script table at once. In debug mode each
//! instruction runs on its own, its outcome goes to the controlling app, and
//! the app decides when the next instruction may run.

use std::collections::HashMap;
use std::io::{self, BufReader, Read, Write};
use std::net::TcpListener;
use std::time::Duration;

use anyhow::{Context, anyhow, bail};
use fancy_regex::Regex;
use rust_slim::{SlimServer, SlimServerOptions};
use serde_json::{Value, json};
use slim_protocol::{
    FromSlimReader, Instruction, InstructionResultValue, SlimConnection, SlimValue, ToSlimString,
};

mod interactive;
pub use interactive::serve as serve_interactive;

const CONTROL_TAGS: [&str; 4] = [
    "ABORT_SLIM_TEST:",
    "ABORT_SLIM_SUITE:",
    "IGNORE_SCRIPT_TEST:",
    "IGNORE_ALL_TESTS:",
];

#[derive(Debug, Clone, PartialEq)]
struct PlannedCall {
    method: String,
    step: Option<u64>,
    check: Check,
}

#[derive(Debug, Clone, PartialEq)]
enum Check {
    Action,
    Silent,
    Ensure,
    Reject,
    Equals(String),
    Differs(String),
}

#[derive(Debug, Clone, PartialEq)]
struct Outcome {
    step: u64,
    passed: bool,
    detail: Option<String>,
    failure: Option<Value>,
}

enum Reply {
    Continue,
    Wait,
    Stop,
}

trait Controller {
    fn report(&mut self, outcome: Option<&Outcome>) -> anyhow::Result<Reply>;
}

pub struct Debugger {
    controller: HttpController,
    calls: Vec<PlannedCall>,
}

impl Debugger {
    /// Debug mode is on only when `DEBUG_BRIDGE_URL` and `DEBUG_BRIDGE_TOKEN` are set.
    pub fn from_env() -> anyhow::Result<Option<Self>> {
        let var = |name| std::env::var(name).unwrap_or_default().trim().to_string();
        let (url, token) = (var("DEBUG_BRIDGE_URL"), var("DEBUG_BRIDGE_TOKEN"));
        if url.is_empty() || token.is_empty() {
            return Ok(None);
        }
        let controller = HttpController::new(url, token)?;
        let plan = controller.post("plan", json!({}))?;
        let calls = plan["calls"]
            .as_array()
            .context("the debug plan has no calls")?
            .iter()
            .map(PlannedCall::from_json)
            .collect();
        Ok(Some(Self { controller, calls }))
    }

    pub fn serve(self, args: Vec<String>) -> anyhow::Result<()> {
        let port: u16 = args
            .last()
            .context("the Slim server command line needs a port")?
            .parse()
            .context("invalid Slim server port")?;
        let options = SlimServerOptions::from_args(&args)?;
        if port == 1 {
            return run(
                io::stdin(),
                io::stdout(),
                options,
                self.calls,
                self.controller,
            );
        }
        let (stream, _) = TcpListener::bind(("0.0.0.0", port))?.accept()?;
        run(
            stream.try_clone()?,
            stream,
            options,
            self.calls,
            self.controller,
        )
    }
}

fn run(
    reader: impl Read,
    mut writer: impl Write,
    options: SlimServerOptions,
    calls: Vec<PlannedCall>,
    controller: impl Controller,
) -> anyhow::Result<()> {
    let (mut fixtures, inner) = start_fixtures(options)?;
    let mut session = Session {
        calls,
        next: 0,
        symbols: HashMap::new(),
        controller,
    };

    let mut reader = BufReader::new(reader);
    writer.write_all(b"Slim -- V0.5\n")?;
    writer.flush()?;
    loop {
        let payload = String::from_reader(&mut reader)?;
        if payload == "bye" {
            break;
        }
        let mut results = Vec::new();
        for instruction in parse::<Vec<Instruction>>(&payload)? {
            let call = Call::of(&instruction);
            let result = fixtures
                .send_instructions(&[instruction])?
                .pop()
                .context("the Slim server returned no result")?;
            let stop = stops_batch(&result.value);
            session.observe(call, &result.value)?;
            results.push(result);
            if stop {
                break;
            }
        }
        writer.write_all(results.to_slim_string().as_bytes())?;
        writer.flush()?;
    }
    fixtures.close()?;
    inner
        .join()
        .map_err(|_| anyhow!("the Slim server panicked"))?
        .map_err(|error| anyhow!(error))
}

type Fixtures = SlimConnection<io::PipeReader, io::PipeWriter>;
type FixtureThread = std::thread::JoinHandle<Result<(), String>>;

fn start_fixtures(options: SlimServerOptions) -> anyhow::Result<(Fixtures, FixtureThread)> {
    let (inner_reader, to_inner) = io::pipe()?;
    let (from_inner, inner_writer) = io::pipe()?;
    let inner = std::thread::spawn(move || {
        let mut server = SlimServer::with_options(inner_reader, inner_writer, options);
        crate::register_fixtures(&mut server);
        server.run().map_err(|error| error.to_string())
    });
    Ok((SlimConnection::new(from_inner, to_inner)?, inner))
}

fn parse<T: FromSlimReader>(payload: &str) -> anyhow::Result<T> {
    Ok(T::from_reader(&mut payload.to_slim_string().as_bytes())?)
}

fn stops_batch(value: &InstructionResultValue) -> bool {
    matches!(value, InstructionResultValue::Exception(message)
        if CONTROL_TAGS.iter().any(|tag| message.raw_message().starts_with(tag)))
}

enum Call {
    Method {
        id: String,
        method: String,
        symbol: Option<String>,
    },
    Assign {
        symbol: String,
        value: String,
    },
    Other,
}

impl Call {
    fn of(instruction: &Instruction) -> Self {
        match instruction {
            Instruction::Call { id, function, .. } => Self::Method {
                id: id.to_string(),
                method: function.clone(),
                symbol: None,
            },
            Instruction::CallAndAssign {
                id,
                function,
                symbol,
                ..
            } => Self::Method {
                id: id.to_string(),
                method: function.clone(),
                symbol: Some(symbol.clone()),
            },
            Instruction::Assign { symbol, value, .. } => Self::Assign {
                symbol: symbol.clone(),
                value: wire_text(value),
            },
            _ => Self::Other,
        }
    }
}

struct Session<C> {
    calls: Vec<PlannedCall>,
    next: usize,
    symbols: HashMap<String, String>,
    controller: C,
}

impl<C: Controller> Session<C> {
    fn observe(&mut self, call: Call, value: &InstructionResultValue) -> anyhow::Result<()> {
        let (id, method, symbol) = match call {
            Call::Method { id, method, symbol } => (id, method, symbol),
            Call::Assign { symbol, value } => {
                self.symbols.insert(symbol, value);
                return Ok(());
            }
            Call::Other => return Ok(()),
        };
        if !id.starts_with("scriptTable") {
            self.remember(symbol, value);
            return Ok(());
        }
        let planned = self.take(&method);
        let outcome = planned.and_then(|planned| {
            let step = planned.step?;
            let (passed, detail) = self.evaluate(&planned.check, value);
            let failure = (!passed).then(|| self.failure(&planned.check, value));
            Some(Outcome {
                step,
                passed,
                detail,
                failure,
            })
        });
        self.remember(symbol, value);
        match outcome {
            Some(outcome) => self.report(&outcome),
            None => Ok(()),
        }
    }

    fn take(&mut self, method: &str) -> Option<PlannedCall> {
        let wanted = normalize(method);
        let offset = self.calls[self.next..]
            .iter()
            .take(4)
            .position(|call| normalize(&call.method) == wanted)?;
        let call = self.calls[self.next + offset].clone();
        self.next += offset + 1;
        Some(call)
    }

    fn remember(&mut self, symbol: Option<String>, value: &InstructionResultValue) {
        if let Some(symbol) = symbol
            && !matches!(value, InstructionResultValue::Exception(_))
        {
            self.symbols.insert(symbol, text(value));
        }
    }

    fn report(&mut self, outcome: &Outcome) -> anyhow::Result<()> {
        let mut reply = self.controller.report(Some(outcome))?;
        loop {
            match reply {
                Reply::Continue => return Ok(()),
                Reply::Stop => bail!("the debug run was stopped"),
                Reply::Wait => reply = self.controller.report(None)?,
            }
        }
    }

    fn evaluate(&self, check: &Check, value: &InstructionResultValue) -> (bool, Option<String>) {
        if let InstructionResultValue::Exception(message) = value {
            let message = message.pretty_message().unwrap_or(message.raw_message());
            return (false, Some(message.to_string()));
        }
        let actual = text(value);
        let passed = match check {
            Check::Action => actual != "false",
            Check::Silent => true,
            Check::Ensure => actual == "true",
            Check::Reject => actual == "false",
            Check::Equals(expected) if expected.is_empty() => true,
            Check::Equals(expected) => matches(&self.resolve(expected), &actual),
            Check::Differs(expected) => !matches(&self.resolve(expected), &actual),
        };
        let detail = match check {
            _ if !passed => Some(format!("Got \"{actual}\".")),
            Check::Silent
                if !matches!(value, InstructionResultValue::Void)
                    && !actual.is_empty()
                    && !actual.starts_with("driver(") =>
            {
                Some(format!("Got \"{actual}\"."))
            }
            _ => None,
        };
        (passed, detail)
    }

    fn failure(&self, check: &Check, value: &InstructionResultValue) -> Value {
        if let InstructionResultValue::Exception(message) = value {
            let message = message.pretty_message().unwrap_or(message.raw_message());
            return json!({ "error": message });
        }
        let expected = match check {
            Check::Equals(expected) => self.resolve(expected),
            Check::Differs(expected) => format!("anything except {}", self.resolve(expected)),
            Check::Reject => "false".into(),
            _ => "true".into(),
        };
        json!({ "expected": expected, "actual": text(value) })
    }

    fn resolve(&self, expected: &str) -> String {
        let mut resolved = String::new();
        let mut rest = expected;
        while let Some(start) = rest.find('$') {
            resolved.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            let end = after
                .find(|c: char| !c.is_ascii_alphabetic())
                .unwrap_or(after.len());
            match self.symbols.get(&after[..end]) {
                Some(value) => resolved.push_str(value),
                None => resolved.push_str(&rest[start..start + 1 + end]),
            }
            rest = &after[end..];
        }
        resolved.push_str(rest);
        resolved
    }
}

fn matches(expected: &str, actual: &str) -> bool {
    if let Some(pattern) = expected
        .strip_prefix("=~/")
        .and_then(|p| p.strip_suffix('/'))
    {
        return Regex::new(pattern)
            .ok()
            .and_then(|regex| regex.is_match(actual).ok())
            .unwrap_or(false);
    }
    if let Ok(number) = actual.trim().parse::<f64>()
        && let Some(result) = compare(expected, number)
    {
        return result;
    }
    expected == actual
}

fn compare(expected: &str, actual: f64) -> Option<bool> {
    let expected = expected.trim();
    for operator in ["<=", ">=", "!=", "~=", "<", ">"] {
        if let Some(limit) = expected.strip_prefix(operator) {
            return apply(operator, actual, limit.trim().parse().ok()?);
        }
    }
    let (low, high) = expected.split_once('_')?;
    let (low, high) = (low.trim(), high.trim());
    let (low_limit, low_operator) = split_trailing(low)?;
    let (high_operator, high_limit) = split_leading(high)?;
    Some(apply(low_operator, low_limit, actual)? && apply(high_operator, actual, high_limit)?)
}

fn split_trailing(side: &str) -> Option<(f64, &str)> {
    let at = side.find(['<', '>'])?;
    Some((side[..at].trim().parse().ok()?, side[at..].trim()))
}

fn split_leading(side: &str) -> Option<(&str, f64)> {
    let at = side.find(|c: char| !matches!(c, '<' | '>' | '='))?;
    Some((&side[..at], side[at..].trim().parse().ok()?))
}

fn apply(operator: &str, left: f64, right: f64) -> Option<bool> {
    Some(match operator {
        "<" => left < right,
        ">" => left > right,
        "<=" => left <= right,
        ">=" => left >= right,
        "!=" => left != right,
        "~=" => (left - right).abs() < 1e-9,
        _ => return None,
    })
}

fn normalize(method: &str) -> String {
    method
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn text(value: &InstructionResultValue) -> String {
    match value {
        InstructionResultValue::Ok => "OK".into(),
        InstructionResultValue::Void => "/__VOID__/".into(),
        InstructionResultValue::String(value) => value.clone(),
        InstructionResultValue::Exception(message) => message.raw_message().into(),
        InstructionResultValue::List(values) => {
            format!(
                "[{}]",
                values.iter().map(text).collect::<Vec<_>>().join(", ")
            )
        }
    }
}

fn wire_text(value: &SlimValue) -> String {
    match value {
        SlimValue::String(value) => value.clone(),
        SlimValue::List(values) => {
            format!(
                "[{}]",
                values.iter().map(wire_text).collect::<Vec<_>>().join(", ")
            )
        }
    }
}

impl PlannedCall {
    fn from_json(value: &Value) -> Self {
        let expected = value["expected"].as_str().unwrap_or_default().to_string();
        Self {
            method: value["method"].as_str().unwrap_or_default().to_string(),
            step: value["step"].as_u64(),
            check: match value["kind"].as_str().unwrap_or_default() {
                "check" => Check::Equals(expected),
                "check not" => Check::Differs(expected),
                "ensure" => Check::Ensure,
                "reject" => Check::Reject,
                "show" | "assign" => Check::Silent,
                _ => Check::Action,
            },
        }
    }
}

impl Outcome {
    fn to_json(&self) -> Value {
        json!({
            "step": self.step,
            "passed": self.passed,
            "detail": self.detail,
            "failure": self.failure,
        })
    }
}

struct HttpController {
    client: reqwest::blocking::Client,
    url: String,
    token: String,
}

impl HttpController {
    fn new(url: String, token: String) -> anyhow::Result<Self> {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(60))
            .build()?;
        Ok(Self {
            client,
            url: url.trim_end_matches('/').to_string(),
            token,
        })
    }

    fn post(&self, path: &str, mut body: Value) -> anyhow::Result<Value> {
        body["token"] = json!(self.token);
        let mut request = self
            .client
            .post(format!("{}/{path}", self.url))
            .header("Accept", "application/json")
            .header("Content-Type", "application/json")
            .body(body.to_string());
        if let Some(host) = crate::ui::trusted_host(&self.url) {
            request = request.header("Host", host);
        }
        let response = request.send()?;
        if !response.status().is_success() {
            bail!(
                "the debug bridge refused the step (HTTP {})",
                response.status().as_u16()
            );
        }
        Ok(serde_json::from_str(&response.text()?)?)
    }
}

impl Controller for HttpController {
    fn report(&mut self, outcome: Option<&Outcome>) -> anyhow::Result<Reply> {
        let body = outcome.map_or_else(|| json!({}), Outcome::to_json);
        let reply = self.post("steps", body)?;
        Ok(match reply["action"].as_str() {
            Some("continue") => Reply::Continue,
            Some("wait") => Reply::Wait,
            _ => Reply::Stop,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Clone, Default)]
    struct Recorder {
        outcomes: Rc<RefCell<Vec<Outcome>>>,
        waits: Rc<RefCell<u32>>,
        stop_at: Option<u64>,
    }

    impl Controller for Recorder {
        fn report(&mut self, outcome: Option<&Outcome>) -> anyhow::Result<Reply> {
            let Some(outcome) = outcome else {
                *self.waits.borrow_mut() += 1;
                return Ok(Reply::Continue);
            };
            self.outcomes.borrow_mut().push(outcome.clone());
            Ok(if self.stop_at == Some(outcome.step) {
                Reply::Stop
            } else {
                Reply::Wait
            })
        }
    }

    fn planned(method: &str, step: Option<u64>, check: Check) -> PlannedCall {
        PlannedCall {
            method: method.into(),
            step,
            check,
        }
    }

    fn call(n: u32, method: &str, args: &[&str]) -> Instruction {
        Instruction::Call {
            id: format!("scriptTable_1_{n}").into(),
            instance: "scriptTableActor".into(),
            function: method.into(),
            args: args.iter().map(|arg| SlimValue::from(*arg)).collect(),
        }
    }

    fn batch(calls: Vec<Instruction>) -> Vec<u8> {
        let mut instructions = vec![
            Instruction::Import {
                id: "import_0_0".into(),
                path: "utils".into(),
            },
            Instruction::Make {
                id: "scriptTable_1_0".into(),
                instance: "scriptTableActor".into(),
                class: "Common".into(),
                args: vec![],
            },
        ];
        instructions.extend(calls);
        let mut input = instructions.to_slim_string().as_bytes().to_vec();
        input.extend_from_slice(b"000003:bye");
        input
    }

    #[test]
    fn each_visible_step_is_reported_and_waits_for_the_controller() {
        let input = batch(vec![
            Instruction::CallAndAssign {
                id: "scriptTable_1_1".into(),
                symbol: "saved".into(),
                instance: "scriptTableActor".into(),
                function: "upperCase".into(),
                args: vec!["abc".into()],
            },
            call(2, "upperCase", &["hidden"]),
            call(3, "upperCase", &["abc"]),
            call(4, "getStringLength", &["abc"]),
            call(5, "getRandomNumber", &["5", "1"]),
        ]);
        let calls = vec![
            planned("upperCase", Some(0), Check::Silent),
            planned("upperCase", None, Check::Action),
            planned("upperCase", Some(1), Check::Equals("$saved".into())),
            planned("getStringLength", Some(2), Check::Equals("4".into())),
            planned("getRandomNumber", Some(3), Check::Action),
        ];
        let recorder = Recorder::default();
        let mut output = Vec::new();
        run(
            &input[..],
            &mut output,
            SlimServerOptions::default(),
            calls,
            recorder.clone(),
        )
        .unwrap();

        let outcomes = recorder.outcomes.borrow();
        let results: Vec<_> = outcomes.iter().map(|o| (o.step, o.passed)).collect();
        assert_eq!(results, [(0, true), (1, true), (2, false), (3, false)]);
        assert_eq!(outcomes[2].detail.as_deref(), Some("Got \"3\"."));
        assert_eq!(*recorder.waits.borrow(), 4);
        let returned =
            Vec::<slim_protocol::InstructionResult>::from_reader(&mut &output[13..]).unwrap();
        assert_eq!(returned.len(), 7);
    }

    #[test]
    fn stopping_ends_the_run_before_later_steps() {
        let input = batch(vec![
            call(1, "upperCase", &["a"]),
            call(2, "upperCase", &["b"]),
        ]);
        let calls = vec![
            planned("upperCase", Some(0), Check::Action),
            planned("upperCase", Some(1), Check::Action),
        ];
        let recorder = Recorder {
            stop_at: Some(0),
            ..Recorder::default()
        };
        assert!(
            run(
                &input[..],
                Vec::new(),
                SlimServerOptions::default(),
                calls,
                recorder.clone()
            )
            .is_err()
        );
        assert_eq!(recorder.outcomes.borrow().len(), 1);
    }

    #[test]
    fn checks_follow_fitnesse_comparisons() {
        assert!(matches("ABC", "ABC"));
        assert!(!matches("True", "true"));
        assert!(!matches("3.0", "3"));
        assert!(matches("=~/B/", "ABC"));
        assert!(matches(">2", "3"));
        assert!(matches("<= 3", "3"));
        assert!(matches("!=4", "3"));
        assert!(matches("1<_<5", "3"));
        assert!(!matches("3<_<5", "3"));
        assert!(matches("-3", "-3"));
        assert!(matches(">1", ">1"));
    }
}
