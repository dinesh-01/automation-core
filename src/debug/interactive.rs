//! Runs single steps on request and keeps fixtures and symbols alive between them.

use std::collections::{HashMap, HashSet};

use anyhow::{Context, bail};
use rust_slim::SlimServerOptions;
use serde_json::{Value, json};
use slim_protocol::{ExceptionMessage, Id, Instruction, InstructionResultValue, SlimValue};

use super::{
    Check, Controller, FixtureThread, Fixtures, HttpController, Outcome, PlannedCall, Reply,
    Session, start_fixtures, text,
};

pub fn serve() -> anyhow::Result<()> {
    let var = |name| std::env::var(name).unwrap_or_default().trim().to_string();
    let (url, token) = (var("DEBUG_BRIDGE_URL"), var("DEBUG_BRIDGE_TOKEN"));
    if url.is_empty() || token.is_empty() {
        bail!("interactive mode needs DEBUG_BRIDGE_URL and DEBUG_BRIDGE_TOKEN");
    }
    let controller = HttpController::new(url, token)?;
    let mut live = Live::start()?;
    let mut report = json!({});
    loop {
        let command = controller.post("next", report)?;
        report = json!({});
        match command["action"].as_str() {
            Some("wait") => {}
            Some("reset") => {
                live.stop();
                live = Live::start()?;
            }
            Some("run") => report = live.run(&command["call"])?.to_json(),
            _ => break,
        }
    }
    live.stop();
    Ok(())
}

struct Unattended;

impl Controller for Unattended {
    fn report(&mut self, _: Option<&Outcome>) -> anyhow::Result<Reply> {
        Ok(Reply::Continue)
    }
}

struct Live {
    fixtures: Fixtures,
    thread: FixtureThread,
    instances: HashSet<String>,
    session: Session<Unattended>,
}

impl Live {
    fn start() -> anyhow::Result<Self> {
        let (fixtures, thread) = start_fixtures(SlimServerOptions::default())?;
        let mut live = Self {
            fixtures,
            thread,
            instances: HashSet::new(),
            session: Session {
                calls: Vec::new(),
                next: 0,
                symbols: HashMap::new(),
                controller: Unattended,
            },
        };
        live.send(Instruction::Import {
            id: Id::new(),
            path: "utils".into(),
        })?;
        Ok(live)
    }

    fn stop(self) {
        let _ = self.fixtures.close();
        let _ = self.thread.join();
    }

    fn send(&mut self, instruction: Instruction) -> anyhow::Result<InstructionResultValue> {
        Ok(self
            .fixtures
            .send_instructions(&[instruction])?
            .pop()
            .context("the Slim server returned no result")?
            .value)
    }

    fn run(&mut self, call: &Value) -> anyhow::Result<Outcome> {
        let planned = PlannedCall::from_json(call);
        let args: Vec<String> = call["args"]
            .as_array()
            .map(|args| {
                args.iter()
                    .map(|arg| arg.as_str().unwrap_or_default().to_string())
                    .collect()
            })
            .unwrap_or_default();
        let symbol = call["symbol"].as_str().map(str::to_string);
        let fixture = call["fixture"].as_str().unwrap_or_default();
        let value = match self.missing_symbol(&args) {
            Some(name) => InstructionResultValue::Exception(ExceptionMessage::new(format!(
                "message:<<${name} has no value yet. Run the earlier step that saves it first.>>"
            ))),
            None => self.invoke(fixture, &planned.method, args, symbol.clone())?,
        };

        let (passed, mut detail) = self.session.evaluate(&planned.check, &value);
        if passed
            && planned.check == Check::Action
            && !matches!(value, InstructionResultValue::Void)
        {
            let actual = text(&value);
            if !actual.is_empty() && actual != "true" {
                detail = Some(format!("Got \"{actual}\"."));
            }
        }
        let failure = (!passed).then(|| self.session.failure(&planned.check, &value));
        self.session.remember(symbol, &value);
        Ok(Outcome {
            step: planned.step.unwrap_or_default(),
            passed,
            detail,
            failure,
        })
    }

    /// A whole argument that names an unsaved symbol usually means an earlier step was skipped.
    fn missing_symbol<'a>(&self, args: &'a [String]) -> Option<&'a str> {
        args.iter()
            .filter_map(|arg| arg.strip_prefix('$'))
            .find(|name| {
                !name.is_empty()
                    && name.chars().all(|c| c.is_ascii_alphabetic())
                    && !self.session.symbols.contains_key(*name)
            })
    }

    fn invoke(
        &mut self,
        fixture: &str,
        method: &str,
        args: Vec<String>,
        symbol: Option<String>,
    ) -> anyhow::Result<InstructionResultValue> {
        let instance = format!("interactive{fixture}");
        if !self.instances.contains(&instance) {
            let made = self.send(Instruction::Make {
                id: Id::new(),
                instance: instance.clone(),
                class: fixture.to_string(),
                args: vec![],
            })?;
            if matches!(made, InstructionResultValue::Exception(_)) {
                return Ok(made);
            }
            self.instances.insert(instance.clone());
        }
        let args = args.into_iter().map(SlimValue::from).collect();
        let function = method.to_string();
        self.send(match symbol {
            Some(symbol) => Instruction::CallAndAssign {
                id: Id::new(),
                symbol,
                instance,
                function,
                args,
            },
            None => Instruction::Call {
                id: Id::new(),
                instance,
                function,
                args,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(method: &str, args: &[&str]) -> Value {
        json!({ "fixture": "Common", "method": method, "args": args, "step": 0, "kind": "action" })
    }

    #[test]
    fn symbols_last_between_steps_until_a_reset() {
        let mut live = Live::start().unwrap();
        let mut save = call("upperCase", &["abc"]);
        save["kind"] = json!("assign");
        save["symbol"] = json!("saved");
        let mut check = call("upperCase", &["$saved"]);
        check["kind"] = json!("check");
        check["expected"] = json!("ABC");

        let early = live.run(&check).unwrap();
        assert!(!early.passed);
        assert_eq!(
            early.failure.unwrap()["error"],
            "$saved has no value yet. Run the earlier step that saves it first."
        );

        assert_eq!(
            live.run(&save).unwrap().detail.as_deref(),
            Some("Got \"ABC\".")
        );
        assert!(live.run(&check).unwrap().passed);
        assert_eq!(
            live.run(&call("upperCase", &["x"]))
                .unwrap()
                .detail
                .as_deref(),
            Some("Got \"X\".")
        );
        live.stop();

        let mut fresh = Live::start().unwrap();
        assert!(!fresh.run(&check).unwrap().passed);
        fresh.stop();
    }

    #[test]
    fn unknown_fixtures_and_methods_fail_only_their_step() {
        let mut live = Live::start().unwrap();
        let mut unknown = call("upperCase", &["a"]);
        unknown["fixture"] = json!("Missing");
        assert!(!live.run(&unknown).unwrap().passed);
        assert!(!live.run(&call("nothing", &[])).unwrap().passed);
        assert!(live.run(&call("upperCase", &["a"])).unwrap().passed);
        live.stop();
    }
}
