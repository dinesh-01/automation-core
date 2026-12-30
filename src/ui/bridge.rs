use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

#[derive(Clone)]
pub struct RemoteDriver {
    url: String,
    token: String,
}

impl RemoteDriver {
    pub fn from_env() -> Option<Self> {
        let url = std::env::var("BROWSER_BRIDGE_URL").ok()?.trim().to_string();
        let token = std::env::var("BROWSER_BRIDGE_TOKEN")
            .ok()?
            .trim()
            .to_string();
        if url.is_empty() || token.is_empty() {
            None
        } else {
            Some(Self { url, token })
        }
    }

    pub fn call(&self, method: &str, args: Value) -> Result<Value, String> {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(70))
            .build()
            .map_err(|error| error.to_string())?;
        let payload = json!({
            "token": self.token,
            "method": method,
            "args": args,
        })
        .to_string();
        let mut request = client
            .post(&self.url)
            .header("Accept", "application/json")
            .header("Content-Type", "application/json")
            .body(payload);
        if let Some(host) = trusted_host(&self.url) {
            request = request.header("Host", host);
        }
        let response = request.send().map_err(|error| error.to_string())?;
        if !response.status().is_success() {
            return Err(format!(
                "The browser plugin bridge did not accept the step (HTTP {}).",
                response.status().as_u16()
            ));
        }
        let body: Value =
            serde_json::from_str(&response.text().map_err(|error| error.to_string())?)
                .map_err(|error| error.to_string())?;
        if body.get("ok").and_then(Value::as_bool) == Some(true) {
            Ok(body.get("value").cloned().unwrap_or(Value::Null))
        } else {
            Err(body
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("The browser step failed.")
                .to_string())
        }
    }

    pub fn call_unit(&self, method: &str, args: Value) -> Result<(), String> {
        self.call(method, args).map(|_| ())
    }

    pub fn call_string(&self, method: &str, args: Value) -> Result<String, String> {
        Ok(match self.call(method, args)? {
            Value::String(value) => value,
            Value::Bool(value) => value.to_string(),
            Value::Number(value) => value.to_string(),
            Value::Null => String::new(),
            other => other.to_string(),
        })
    }

    pub fn call_bool(&self, method: &str, args: Value) -> Result<bool, String> {
        Ok(match self.call(method, args)? {
            Value::Bool(value) => value,
            Value::String(value) => value == "true",
            other => other.as_bool().unwrap_or(false),
        })
    }

    pub fn save_screenshot(&self, file_name: &str) -> Result<(), String> {
        let encoded = self.call_string("takeScreenshot", json!({}))?;
        let bytes = decode_base64(&encoded)?;
        let path = if file_name.ends_with(".png") {
            file_name.to_string()
        } else {
            format!("{file_name}.png")
        };
        if let Some(parent) = Path::new(&path)
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        std::fs::write(path, bytes).map_err(|error| error.to_string())
    }
}

pub(crate) fn trusted_host(bridge_url: &str) -> Option<String> {
    let local = bridge_url.contains("127.0.0.1") || bridge_url.contains("localhost");
    if !local {
        return None;
    }
    let app_url = std::env::var("APP_URL").ok()?;
    let host = app_url
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()?
        .trim();
    if host.is_empty() {
        None
    } else {
        Some(host.to_string())
    }
}

fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    fn value(byte: u8) -> Result<u8, String> {
        match byte {
            b'A'..=b'Z' => Ok(byte - b'A'),
            b'a'..=b'z' => Ok(byte - b'a' + 26),
            b'0'..=b'9' => Ok(byte - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err("The screenshot was not valid base64.".into()),
        }
    }

    let clean: Vec<u8> = input
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    let mut out = Vec::new();
    for chunk in clean.chunks(4) {
        let mut buf = [0u8; 4];
        let mut pad = 0;
        for (index, byte) in chunk.iter().enumerate() {
            if *byte == b'=' {
                pad += 1;
            } else {
                buf[index] = value(*byte)?;
            }
        }
        out.push((buf[0] << 2) | (buf[1] >> 4));
        if pad < 2 {
            out.push((buf[1] << 4) | (buf[2] >> 2));
        }
        if pad < 1 {
            out.push((buf[2] << 6) | buf[3]);
        }
    }
    Ok(out)
}
