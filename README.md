# automation-core

Shared helper for the quant client project. It is the Rust Slim server and the
fixtures that test pages call: browser automation, HTTP, JSON, and the smaller helpers.
A client project keeps its own wiki and starts this binary when a suite runs.

The fixtures drive a browser with
[playwright-rs](https://crates.io/crates/playwright-rs) or call REST APIs with
[reqwest](https://crates.io/crates/reqwest), and talk to FitNesse through the
[rust_slim](https://github.com/killertux/temoc/tree/master/rust_slim) Slim server.

## Layout

```
Cargo.toml                 the automation-core package
src/main.rs                Slim server started by FitNesse (COMMAND_PATTERN)
src/ui/                    utils.UI       browser automation (Playwright)
src/http.rs                utils.Http     REST calls
src/json.rs                utils.Json     parse, read, validate and build JSON
src/common.rs              utils.Common   string, date, random-data and hash helpers
src/regex_util.rs          utils.Regex
src/file_util.rs           utils.FileUtil file, zip and FTP helpers
src/log.rs                 utils.Log      logging (stderr + automation.log.<yyyy-MM-dd-HH>)
skills/                    Cursor agent skills for writing test pages
vendor/                    rust_slim 0.3.1 with up-to-date dependencies (see below)
```

All fixtures are registered under the `utils` package, so wiki pages use `|import|utils|` (done once in
`FrontPage/SetUp.wiki`) and `|Script|UI|`, `|Script|Http|`, `|Script|Json|`, ... Slim method names are the Java-style
names (`getPageTitle`), which rust_slim maps to the Rust methods (`get_page_title`).

The wiki and the FitNesse runner live in the client project, beside this folder:

```
quant/fitnesse-tests/run-fitnesse.sh
```

That script builds this package, then starts FitNesse. Set `AUTOMATION_CORE` if this folder is not
the sibling named `automation-core`.

## Requirements

- Rust 1.95 or newer (`rustup`, https://rustup.rs)
- Google Chrome for `chrome` / `chromehd`, Microsoft Edge for `edge`.
- Firefox and WebKit are Playwright builds that must be installed once:

```
cargo run --release -- install-browsers firefox webkit
```

The first `cargo build` downloads the Playwright driver (Playwright 1.65.2 with Node.js) for your
platform, so it needs network access once.

## Build

```
cargo build --release
cargo test
```

| Variable | Effect |
|---|---|
| `HEADLESS=true` | Run every browser headless |
| `RUST_LOG` | Log level of the fixtures, e.g. `debug` (default `info`) |

## `utils.UI`

```
!|Script|UI|
|$driver=|initialize;|chromehd|en-US|
|launchBrowser;|https://example.com|$driver|
|check|getPageTitle;|$driver|Example Domain|
|closeBrowser;|$driver|
```

- Browsers for `initialize;`: `chrome`, `chromehd` (headless Chrome), `firefox`, `safari` / `webkit`,
  `edge`. Anything else starts Playwright's Chromium.
- `findBy` is one of `id`, `name`, `xpath`, `cssselector` (or `css`), `classname`, `linktext`, `tagname`.
- **Dialogs** are answered when they open, because Playwright freezes the page until a dialog is answered.
  Choose the answer before the action: `|setDialogAction;|dismiss|$driver|` (default `accept`),
  `|promptAlert;|text|$driver|` for prompts. `isAlertPresent` / `getPopupMessage` report the last dialog.
- Frames: Playwright selectors pierce frames; `switchToFrame` only checks that the frame exists.
- WebKit cannot open `file://` pages, so `UiFixtureCoverage` uses Chrome; WebKit works with http(s) pages.

## `utils.Json`

```
!|Script|Http|
|setBaseUrl;|https://jsonplaceholder.typicode.com/posts/1|
|$body=|getResponse;|application/json|get||
|check|getStatusCode;|200|

!|Script|Json|
|check|isValidJson;|$body|true|
|check|valueEquals;|$body|$.id|1|
|check|jsonContains;|$body|{"id":1,"userId":1}|true|
```

- Paths are JSONPath: `$.id`, `$.user.name`, `$.items[0].price`, `$.items[*].sku`.
- `jsonContains` allows extra fields. `jsonEquals` compares the whole document and ignores key order.
- `matchesSchema` takes schema JSON or a path to a `.json` schema file.
- `setValue` parses numbers, booleans, objects and arrays; `setString` always stores a string.

## Differences from the Java fixtures

The wiki syntax and method names are unchanged. Behaviour changes:

- **Symbol names must be letters only** (`$driver`, `$body`); rust_slim rejects `$user1` or `$auth_token`.
- `utils.Http` sends the headers from `addHeader` and the token from `setAuthorizationToken` with every
  request method (Java: only POST). They stay set until `|clearHeaders;|`. `getHeader` looks up the header
  by name first. `setVerifyCertificates;|true|` turns on HTTPS certificate checks (off by default, as before).
- `utils.Common.comparisonResult` uses the requested operator (Java fell through to `!=`);
  `getCurrentDateTimeStamp` with an unknown format returns `yyyy-MM-dd`.
- `utils.FileUtil.appendFileContent` and `appendFileContentOnNLIfNotExists` append instead of overwriting,
  FTP passwords are no longer logged, and `unzipFile` rejects entries that would land outside the target.
- `utils.UI.formSubmit` waits for the page the form loads; `takeScreenshot` creates missing folders.
- Not ported: the `Http(uri)` constructor and `Log.appendCharacter`; neither can be used from a wiki page.

## Vendored rust_slim

`vendor/` contains rust_slim 0.3.1, slim_protocol 0.3.1 and rust_slim_macros 0.2.0 from
[killertux/temoc](https://github.com/killertux/temoc) (MIT OR Apache-2.0), changed only to use
thiserror 2, convert_case 0.12 and scraper 0.29. The root `Cargo.toml` points crates.io to these copies
with `[patch.crates-io]`. Once upstream publishes a release with these versions, delete `vendor/` and the
`[patch.crates-io]` section. `vendor/UPSTREAM.md` has the patch and the pull request text.

## Library versions

| Library | Version |
|---|---|
| Rust edition | 2024 (Rust 1.95+) |
| rust_slim (vendored) | 0.3.1 |
| playwright-rs (Playwright) | 0.22.0 (1.65.2) |
| tokio | 1.54 |
| reqwest | 0.13 |
