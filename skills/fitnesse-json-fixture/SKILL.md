---
name: fitnesse-json-fixture
description: Author FitNesse Slim script tables for JSON parse, read, validation, and build steps using utils.Json. Use when an API body, file, or saved string must be checked as JSON rather than as a substring.
---
# FitNesse JSON fixture (`utils.Json`)

## When to use

- Check a JSON body from `utils.Http`, a `.json` file, or a saved string.
- Read fields, types, arrays, and nested objects.
- Validate required paths, types, lengths, allowed values, or a JSON Schema.
- Build or change a JSON request body before `getResponse`.
- Do **not** put JSON steps in an Http, UI, or Common table. Add `|Script|Json|` on the same page.

Prefer `utils.Json` over `|Script|Common|` substring checks such as `"id": 1`. Substring checks miss types, missing fields, and nested paths.

## Prerequisites

- `FrontPage/SetUp.wiki` imports `utils`.

## Paths

Paths are JSONPath:

| Path | Meaning |
|------|---------|
| `$` | the whole document |
| `$.id` or `id` | top-level field |
| `$.user.name` | nested field |
| `$.items[0].price` | first array item |
| `$.items[*].sku` | every `sku` (`getValues`) |

`getValue`, `getString`, `hasPath`, and the other readers need a path that matches **one** value. Use `getValues` when the path can match many.

## Script table shape

```
!|Script|Http|
|setBaseUrl;|<url>|
|$body=|getResponse;|application/json|get||
|check|getStatusCode;|200|

!|Script|Json|
|check|isValidJson;|$body|true|
|check|valueEquals;|$body|$.id|1|
|$title=|getString;|$body|$.title|
```

`|check|...|true|` is the usual assertion form. Methods that return text or a number can also be checked directly: `|check|getValue;|$body|$.id|1|`.

## Parse and format

| Intent | Row |
|--------|-----|
| Valid JSON | `\|check\|isValidJson;\|$body\|true\|` |
| Compact JSON | `\|$json=\|parse;\|$body\|` |
| Pretty JSON | `\|$pretty=\|prettyPrint;\|$body\|` |
| Minify | `\|$json=\|minify;\|$body\|` |
| Parse error | `\|$error=\|getParseError;\|$body\|` |
| Load file | `\|$body=\|loadJsonFile;\|<path>\|` |
| Save file | `\|saveJsonFile;\|$body\|<path>\|` |

## Read values

| Intent | Row |
|--------|-----|
| Any value as text | `\|$id=\|getValue;\|$body\|$.id\|` |
| String | `\|$name=\|getString;\|$body\|$.name\|` |
| Number | `\|$id=\|getNumber;\|$body\|$.id\|` |
| Boolean | `\|check\|getBoolean;\|$body\|$.active\|true\|` |
| Object | `\|$user=\|getObject;\|$body\|$.user\|` |
| Array | `\|$items=\|getArray;\|$body\|$.items\|` |
| Type | `\|check\|getType;\|$body\|$.id\|number\|` |
| Many matches | `\|$skus=\|getValues;\|$body\|$.items[*].sku\|` |

Types are `object`, `array`, `string`, `number`, `boolean`, `null`. `getValue` returns strings unquoted (`Lamp`) and other values as compact JSON (`101`, `true`, `null`).

## Presence and type

```
|check|hasPath;|$body|$.user.email|true|
|check|hasKey;|$body|id|true|
|check|isNull;|$body|$.note|true|
|check|isObject;|$body|$.user|true|
|check|isArray;|$body|$.items|true|
|check|isString;|$body|$.name|true|
|check|isNumber;|$body|$.id|true|
|check|isBoolean;|$body|$.active|true|
|check|isEmpty;|$body|$.tags|false|
```

## Value checks

```
|check|valueEquals;|$body|$.name|Lamp|
|check|valueEqualsIgnoreCase;|$body|$.name|lamp|
|check|valueContains;|$body|$.email|@example.com|
|check|valueMatches;|$body|$.email|.+@example\\.com|
|check|numberEquals;|$body|$.id|101|
|check|numberCompare;|$body|$.id|>|100|
|check|booleanEquals;|$body|$.active|true|
|check|jsonEquals;|$left|$right|true|
|check|jsonContains;|$body|{"id":101,"name":"Lamp"}|true|
```

- `numberCompare` operators: `<`, `>`, `<=`, `>=`, `==`, `equal`, `!=`.
- `jsonEquals` ignores key order and spacing.
- `jsonContains` allows extra fields in `$body`. Use it for API bodies that also return timestamps or ids.

## Objects and arrays

```
|$keys=|getKeys;|$body|$.user|
|check|getKeyCount;|$body|$.user|2|
|check|hasKeys;|$body|$|id,name,user|true|
|check|hasOnlyKeys;|$body|$.user|name,email|true|
|$name=|getKeyValue;|$body|$.user|name|
|check|getArrayLength;|$body|$.items|2|
|$first=|getArrayItem;|$body|$.tags|0|
|check|arrayContains;|$body|$.tags|home|true|
|check|arrayContainsObject;|$body|$.items|{"sku":"B2"}|true|
|check|arrayIsEmpty;|$body|$.items|false|
|check|arrayIsSorted;|$prices|$|asc|true|
|check|arrayUnique;|$body|$.tags|true|
|$index=|findIndex;|$body|$.items|sku|B2|
|$matches=|filterArray;|$body|$.items|sku|A1|
```

`hasKeys`, `hasOnlyKeys`, `requirePaths`, `requireTypes`, `requireNonNull`, and `valueIn` take comma-separated lists. `findIndex` returns `-1` when nothing matches. `arrayIsSorted` order is `asc` or `desc`.

## Validation

```
|check|requirePaths;|$body|$.id,$.name,$.items|true|
|check|requireTypes;|$body|$.id=number,$.name=string,$.items=array|true|
|check|requireNonNull;|$body|$.id,$.name|true|
|check|stringMinLength;|$body|$.name|1|true|
|check|stringMaxLength;|$body|$.name|80|true|
|check|numberMin;|$body|$.price|0|true|
|check|numberMax;|$body|$.price|999|true|
|check|arrayMinLength;|$body|$.items|1|true|
|check|arrayMaxLength;|$body|$.items|50|true|
|check|valueIn;|$body|$.status|new,paid,shipped|true|
|check|matchesSchema;|$body|$schema|true|
|$errors=|getSchemaErrors;|$body|$schema|
```

`matchesSchema` accepts schema JSON or a path to a `.json` schema file.

## Build and change JSON

Use these when the test must send a body:

```
|$body=|newObject;|
|$body=|setValue;|$body|$.name|Lamp|
|$body=|setString;|$body|$.code|101|
|$body=|putKey;|$body|active|true|
|$body=|merge;|$body|{"user":{"name":"Ada"}}|
|$body=|appendArrayItem;|$body|$.tags|home|
|$body=|removePath;|$body|$.note|
|$items=|newArray;|
```

- `setValue` parses `101`, `true`, `null`, objects, and arrays as JSON. Other text becomes a string.
- `setString` always stores a string, so `101` stays `"101"`.
- `setValue`, `setString`, `removePath`, and `appendArrayItem` need a definite path (`$.items[0].sku`), not `*`.

## Example

```
!|Script|Http|
|setBaseUrl;|https://jsonplaceholder.typicode.com/posts/1|
|$body=|getResponse;|application/json|get||
|check|getStatusCode;|200|

!|Script|Json|
|check|isValidJson;|$body|true|
|check|requirePaths;|$body|$.userId,$.id,$.title,$.body|true|
|check|valueEquals;|$body|$.id|1|
|check|jsonContains;|$body|{"id":1,"userId":1}|true|
```

## Authoring notes

- Keep Http for the call and status code. Put field checks in the Json table that follows.
- `utils.Http` returns the body as one line. That text is still valid JSON for this fixture.
- Symbol names must be letters only: `$body`, `$title`. `$user1` and `$auth_token` are rejected.
- After an API create, check the response with `jsonContains` or `valueEquals`, then reuse saved fields in later UI steps if needed.
