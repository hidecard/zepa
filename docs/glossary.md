# Zepa glossary

Short definitions of the words used in the Zepa docs, in alphabetical order. The links go to the full explanation. For rules rather than introductions, see the [language specification](LANGUAGE_SPEC_EN.md).

## Annotation

A type written next to a name, such as `text` or `number`. It documents what a value should be, and `zepa check` reports a value that does not fit. [More](LEARN_ZEPA_EN.md#5-values-and-variables)

```zepa
let port: number = 8080
```

## Binding

A name that holds a value. `let` creates it, and a plain `=` changes it later. [More](LEARN_ZEPA_EN.md#5-values-and-variables)

```zepa
let count = 1
count = count + 1
```

## Closure

A function written inside another function that can still use the outer function's names after the outer one has returned. [More](LEARN_ZEPA_EN.md#82-closures)

## Diagnostic

A message from Zepa about a problem: its kind, such as `TypeError`, the file, the line and an explanation. `zepa check --json` gives the same information in a form that programs can read. [More](LEARN_ZEPA_EN.md#13-errors-and-diagnostics)

## Export

Marks a function or value that other modules may use. Leave it out for helpers that should stay private to the module. [More](LEARN_ZEPA_EN.md#11-modules-imports-and-workspaces)

```zepa
export fn square(value: number) -> number:
    return value * value
```

## Future

What an `async` function gives you when you call it: a result that is not ready yet. `await` waits for the value. [More](LEARN_ZEPA_EN.md#19-async-programming)

```zepa
let value = await load()
```

## Lockfile

The file `zepa.lock`. It records the exact dependencies of a project, so that every computer uses the same ones. Zepa writes it; do not edit it by hand, and commit it together with the manifest. [More](LEARN_ZEPA_EN.md#16-project-manifest-and-dependencies)

## Manifest

The file `zepa.toml`. You use it to give the project its name, version, main file and dependencies. [More](LEARN_ZEPA_EN.md#16-project-manifest-and-dependencies)

## Map

A group of values that you look up by key. [More](LEARN_ZEPA_EN.md#9-lists-maps-and-json)

```zepa
let user = {"name": "Developer"}
say user["name"]
```

## Module

A `.zp` file whose exported functions and values can be used from another file with `import`. [More](LEARN_ZEPA_EN.md#11-modules-imports-and-workspaces)

## none

The value that means "nothing here". A function without a `return` gives `none`. [More](LEARN_ZEPA_EN.md#5-values-and-variables)

## Option

A value that is either present, `some(value)`, or missing, `option_none()`. Use it when having no answer is normal, such as a search with no match. [More](LEARN_ZEPA_EN.md#12-result-and-option)

## Package

Zepa code that is published with a name and a version so other projects can use it. `zepa add <name> <version>` adds one to your project, for example `zepa add json-tools 1.2`. [More](PACKAGE_EN.md)

## Registry

The place where packages are listed and downloaded from. Zepa compares each download with its checksum, a fingerprint of the file. [More](PACKAGE_EN.md)

## Result

A value that is either a success, `ok(value)`, or an expected failure, `err("reason")`. After a call, `?` continues with the value or returns the error from the current function. [More](LEARN_ZEPA_EN.md#12-result-and-option)

```zepa
let answer = err("not found")
say unwrap_or(answer, 0)
```
