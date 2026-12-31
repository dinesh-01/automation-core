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
4. Return **open** and **run** links to the user.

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

## Front page table (optional)

```
|'''Suite'''|'''Open'''|'''Run now'''|
|My suite|[[Open][.FrontPage.MySuite]]|[[Run][.FrontPage.MySuite?suite&format=html]]|
```

## Checklist before finishing

- [ ] Imports come from `SetUp` (`utils`); do not duplicate broken import tables on every page unless needed.
- [ ] UI tests use `$driver=` and `closeBrowser`.
- [ ] API tests use `setBaseUrl` + `getResponse` + `getStatusCode`.
- [ ] JSON bodies are checked with `|Script|Json|` (`valueEquals`, `jsonContains`, `requirePaths`), not Common substring checks.
- [ ] Symbol names (`$name=`) use letters only.
- [ ] The suite can be run with `run-fitnesse.sh` or `run-fitnesse.sh FrontPage.<Suite>`.

## Skills

The skills live in `automation-core/skills/`, beside the client project. Chat receives that folder separately. Do not copy them into the wiki.