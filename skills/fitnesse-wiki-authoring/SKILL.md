---
name: fitnesse-wiki-authoring
description: Create FitNesse wiki pages, suites, and run links from test steps or natural language. Use with the fixture skills beside this one when the agent writes .wiki files under FitNesseRoot.
---
# FitNesse wiki authoring (agent workflow)

## File layout

- The workspace is the client test folder. Wiki root: `FitNesseRoot/`.
- Store tests under `FrontPage/`, e.g. `FrontPage/MySuite/MyTest.wiki`.
- Leave `automation-core` unchanged. It is the helper beside this project.

## Page properties (first lines)

**Test page**

```
---
Test
---
Short description of what is verified.

... script tables ...
```

**Suite page** (`MySuite.wiki` next to folder `MySuite/`)

```
---
Suite
---
!contents -R2 -g -p -f -h
```

## Naming and paths

- FitNesse page name = file path with `.` separators: `FrontPage.MySuite.MyTest`.
- Use alphanumeric names; avoid spaces in page names.

## Run links (default port 4443)

| Action | URL pattern |
|--------|-------------|
| Run one test | `http://localhost:4443/FrontPage.<Suite>.<Test>?test` |
| Run test (HTML) | `...?test&format=html` |
| Run suite | `http://localhost:4443/FrontPage.<Suite>?suite&format=html` |
| Open page | `http://localhost:4443/FrontPage.<Suite>.<Test>` |

Replace host/port if `FITNESSE_PORT` is overridden.

## NL / testcase steps → wiki workflow

1. Classify each step against the matching fixture skill. Today that is **UI** → `fitnesse-ui-fixture`, **API** → `fitnesse-http-fixture`, and **JSON** → `fitnesse-json-fixture`. A later skill, such as SSH, is used the same way. JSON field checks belong in a Json table after the Http call, not in Common substring checks.
2. Pick suite folder under `FrontPage/` (create suite + `Suite.wiki` if new).
3. Write `<TestName>.wiki` with properties header and script tables.
4. If this is the first test with a flow, write that flow out in full on the test.
5. If a later test repeats a flow already written on another test in the same suite, extract only that flow as a reusable scenario. See **Reusable flows**.
6. Return **open** and **run** links to the user.

## Several scripts on one test

One test page can hold any number of script tables, from any combination of fixtures. FitNesse runs them in the order written, and the page shows every step.

When a request mixes kinds of work, keep every table on the same test. Do not split it into two tests. Put each fixture in its own `!|Script|<Fixture>|` table, and keep the tables in the order the steps need.

```
!|Script|Http|
|setBaseUrl;|https://api.example/items|
|$body=|getResponse;|application/json|post|{"name":"Lamp"}|
|check|getStatusCode;|201|

!|Script|Json|
|check|valueEquals;|$body|$.name|Lamp|

!|Script|UI|
|$driver=|initialize;|chrome|en-US|
|launchBrowser;|https://shop.example/items|$driver|
|closeBrowser;|$driver|
```

The same pattern applies when a later fixture is added. An SSH check after an API call is another `!|Script|...|` table on that test, not a second test.

## Reusable flows

The first test keeps the flow written out in full. Do not create a scenario for a flow that appears on only one test.

When a later test repeats a flow already written on another test in the same suite:

1. Read the other tests in that suite and find the repeated sequence of steps. Match a real flow, such as sign in, open the store, or create an item through the API. Do not extract a single click or wait.
2. Put that flow once on a static page named `ScenarioLibrary`. Use `FrontPage/ScenarioLibrary.wiki` when more than one suite needs it. Use `<Suite>/ScenarioLibrary.wiki` when only that suite needs it.
3. Rewrite the earlier test so it calls the scenario instead of repeating the rows.
4. Write the new test so it calls the same scenario, then adds only the steps that are new.

Leave unrelated tests unchanged. If the repeated rows use different values, keep the flow and pass those values as scenario arguments.

```
---
Static
---
Shared flows for the tests below this page.

|scenario|sign in|email|with password|password|
|launchBrowser;|${STOREURL}/login|$driver|
|sendKeys;|email|id|@email|$driver|
|sendKeys;|password|id|@password|$driver|
|click;|[data-testid="login-submit"]|cssselector|$driver|
```

FitNesse reads a scenario signature as alternating name parts and arguments. A flow with one value can be `|scenario|sign in|email|`. A flow with two values needs a name part between them, such as `with password`.

Call it from a script table of the same fixture:

```
!|Script|UI|
|$driver=|initialize;|chromehd|en-US|
|sign in|${STOREUSER}|with password|${STOREPASS}|
|closeBrowser;|$driver|
```

Keep `initialize` and `closeBrowser` on the test unless every caller needs them inside the flow. FitNesse loads `ScenarioLibrary` automatically. Do not add `!include` for it.

When a selector, wait, or expected value in a shared flow changes, update the scenario. The tests that call it pick up the change.

## Front page table (optional)

```
|'''Suite'''|'''Open'''|'''Run now'''|
|My suite|[[Open][.FrontPage.MySuite]]|[[Run][.FrontPage.MySuite?suite&format=html]]|
```

## Checklist before finishing

- [ ] Imports come from `SetUp` (`utils`); do not duplicate broken import tables on every page unless needed.
- [ ] A flow that appears on two or more tests in the suite lives on `ScenarioLibrary`, and those tests call it.
- [ ] UI tests use `$driver=` and `closeBrowser`.
- [ ] API tests use `setBaseUrl` + `getResponse` + `getStatusCode`.
- [ ] JSON bodies are checked with `|Script|Json|` (`valueEquals`, `jsonContains`, `requirePaths`), not Common substring checks.
- [ ] Symbol names (`$name=`) use letters only.
- [ ] The suite can be run with `run-fitnesse.sh` or `run-fitnesse.sh FrontPage.<Suite>`.

## Skills

The skills live in `automation-core/skills/`, beside the client project. Chat receives that folder separately. Do not copy them into the wiki.