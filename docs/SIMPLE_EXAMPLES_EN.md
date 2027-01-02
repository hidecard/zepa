# Zepa Language Guide — Simple Examples (English)

Zepa (ဇီပါ) is a young programming language. Files end in `.zp`.
This guide teaches one idea at a time: a short explanation, simple
code, and the expected output. Copy each example, run it, then change
one thing and run it again. That is how you learn.

**Honest status (read first):** latest release is **v2.16.0**
(released 2027-01-02, tag `f38ffa2`; Linux+Windows archives
only, macOS archive/signatures/manifest pending). The CLI is a Rust
reference implementation (`self_hosted=false` — Zepa does not
compile itself yet). B4 evidence is **partial: Linux + Windows
(CI #1466 green 22/22), macOS pending** — not full 3-platform B4, not
full green; the last full 3-platform evidence is CI #1303 on
`6a471fa`. The package registry has **79 packages** live. Most
examples below were run against the real `zepa 2.13.0` binary
(that is the tested provenance; version notes in the body refer
to that binary, and re-running every example on v2.16.0 is still
owed); the few that are only example-shape are marked clearly. Do not build production systems on
Zepa yet — learn, experiment, and contribute.

Links: GitHub https://github.com/hidecard/zepa ·
Studio (try in browser) https://zepalang-dev.github.io/zepa-studio/ ·
Docs https://zepalang-dev.github.io/Zepa-Docs/

## 1. Install and quick start

Step by step:

1. Open https://github.com/hidecard/zepa/releases and download the
   asset for your system (Windows `.zip` or Linux; the macOS
   ARM64 asset for v2.16.0 is pending — not yet downloadable).
2. Unzip it. You get one program: `zepa.exe` (Windows) or `zepa`
   (macOS/Linux).
3. On macOS/Linux make it runnable: `chmod +x zepa`
4. Check it works:

```bash
zepa --version
```

Expected output:

```text
zepa 2.16.0 (native)
```

5. Or skip installing: open the Studio link above, pick the Hello
   example, press **Run**. It is the real Zepa evaluator in your
   browser (WebAssembly), not a fake.

6. Create a new project skeleton any time with:

```bash
zepa new my_app
zepa check my_app
zepa run my_app/src/main.zp
```

## 2. Hello, Zepa

`say` prints a line to the screen. Text goes inside double quotes
`"..."`. One line is one statement. `#` starts a comment — the
computer skips it, humans read it.

```zepa
# My first program
say "Hello, Zepa!"
say "မင်္ဂလာပါ"
```

Expected output:

```text
Hello, Zepa!
မင်္ဂလာပါ
```

Save it as `hello.zp` and run: `zepa run hello.zp`

## 3. Variables and types

A variable is a named box that holds a value. `let` creates it.
You do not write the type — Zepa sees it from the value. To change
the value later, write the name again **without** `let`.

```zepa
let name = "Aung"
let age = 20
let height_cm = 170
let is_student = true
say name
say age
age = 21
say age
say is_student
```

Expected output:

```text
Aung
20
21
true
```

The main types in this guide: text (string), whole number, boolean
(`true`/`false`), list, and map. There is no `null` keyword in
v2.13.0 — use an empty string `""` or empty list `[]` for "nothing
yet".

## 4. Strings (text)

Join text with `+`. To join text with a number, first turn the
number into text with `str(...)`. Useful built-ins: `len` (length),
`upper`, `lower`, `trim` (remove spaces at both ends), `contains`,
`starts_with`, `split`, `join`.

```zepa
let name = "Aung"
say "Hello, " + name
say "Age: " + str(20)
say len("hello")
say upper("hi")
say lower("HI")
say trim("  hi  ")
say contains("hello", "ell")
say starts_with("hello", "he")
say split("a,b,c", ",")
say join(["a", "b"], "-")
```

Expected output:

```text
Hello, Aung
Age: 20
5
HI
hi
hi
true
true
[a, b, c]
a-b
```

## 5. Numbers

Whole numbers support `+ - * / %`. `/` is whole-number division in
v2.13.0 (`7 / 2` gives `3`), and `%` gives the remainder. Decimal
literals like `1.5` are **not** accepted by the v2.13.0 parser yet —
keep money as whole kyat, or store hundredths as a whole number.

```zepa
say 2 + 3
say 10 - 4
say 3 * 4
say 7 / 2
say 7 % 2
let price = 1500
let count = 3
say price * count
```

Expected output:

```text
5
6
12
3
1
4500
```

## 6. Booleans (true / false)

A boolean is only `true` or `false`. Comparisons (`== != < > <= >=`)
produce booleans. Combine them with `and`, `or`, `not`.

```zepa
say 5 > 3
say 5 == 3
say true and false
say true or false
say not true
let age = 20
say age >= 18 and age < 60
```

Expected output:

```text
true
false
false
true
false
true
```

## 7. If / elif / else (decisions)

`if` runs its indented block only when the condition is `true`.
`elif` means "else if" — try the next condition. `else` runs when
nothing matched. Indentation (4 spaces) is part of the language:
lines inside a block must line up.

```zepa
let score = 75
if score >= 80:
    say "A"
elif score >= 60:
    say "B"
else:
    say "C"
```

Expected output:

```text
B
```

Try it: change `score` to `95`, run again, see `A`. Change it to
`30`, see `C`.

## 8. Loops: for and while

`for` repeats for each item, or for each number in `range(...)`.
`range(3)` gives `0, 1, 2` — it stops **before** 3. `while` repeats
while its condition stays `true`; make sure something inside changes,
or it never stops. `break` leaves a loop early; `continue` skips to
the next round.

```zepa
for i in range(3):
    say i
let fruits = ["apple", "banana"]
for fruit in fruits:
    say fruit
let n = 0
while n < 2:
    n = n + 1
    say n
for i in range(5):
    if i == 2:
        break
    say i
```

Expected output:

```text
0
1
2
apple
banana
1
2
0
1
```

## 9. Functions

A function is a named, reusable block. `fn name(args):` starts it,
the body is indented, `return` sends a value back to the caller.
Define functions before you call them.

```zepa
fn greet(name):
    return "Hello, " + name

fn add(a, b):
    return a + b

say greet("Aung")
say greet("May")
say add(2, 3)
```

Expected output:

```text
Hello, Aung
Hello, May
5
```

## 10. Lists

A list holds many values in order: `[1, 2, 3]`. The first item is at
index `0`. `len` counts items. Add an item by joining lists with
`+`. `sort` returns a sorted copy.

```zepa
let numbers = [3, 1, 2]
say numbers[0]
say len(numbers)
say sort(numbers)
numbers = numbers + [4]
say numbers
for n in numbers:
    say n
```

Expected output:

```text
3
3
[1, 2, 3]
[3, 1, 2, 4]
3
1
2
4
```

## 11. Maps

A map holds named values: `{"name": "Aung", "age": 20}`. Read with
`person["name"]`, change or add with `person["age"] = 21`.
`keys(map)` lists the names. `get(map, key, fallback)` reads safely:
if the key is missing you get the fallback instead of an error.
Note: printing a whole map shows `{2 keys}`, not its contents —
print the fields you need, or use `json(...)` (section 17).

```zepa
let person = {"name": "Aung", "age": 20}
say person["name"]
person["age"] = 21
say person["age"]
say keys(person)
say get(person, "city", "Yangon")
```

Expected output:

```text
Aung
21
[age, name]
Yangon
```

## 12. Classes and objects

A class bundles data with the functions that belong to it. The
documented shape: methods are `fn` inside the class, the first
parameter is `self` (the object itself), `init` sets up the data,
and you create an object by calling the class name.

> **Honest note:** this shape is in the official docs, but the
> v2.13.0 binary tested for this guide answered
> `NameError: undefined function: Dog` — class runtime support is
> not proven in that build. Treat this as **example-shape only**
> and check your own build before relying on it.

```zepa
class Dog:
    fn init(self, name):
        self.name = name

    fn bark(self):
        say self.name + " says woof"

let dog = Dog("Shwe")
dog.bark()
```

Expected output (when class support is present):

```text
Shwe says woof
```

**What works today:** a map plus functions gives you the same idea.

```zepa
fn make_dog(name):
    return {"name": name}

fn bark(dog):
    say dog["name"] + " says woof"

let dog = make_dog("Shwe")
bark(dog)
```

Expected output:

```text
Shwe says woof
```

## 13. Errors: try / catch

When something goes wrong, Zepa raises an error. `try:` runs risky
code; if an error happens, execution jumps to `catch err:` and `err`
holds the message. (`except err:` is also accepted.) Raise your own
error with `raise "message"`.

```zepa
fn check_age(age):
    if age < 0:
        raise "age must not be negative"
    return "ok"

try:
    say check_age(20)
    say check_age(-1)
    say "never reached"
catch err:
    say "caught an error"
    say err
```

Expected output:

```text
ok
caught an error
age must not be negative
```

Division by zero is also caught the same way: put `say 1 / 0`
inside `try:` and the `catch` block runs instead of crashing.

## 14. Modules and import

Split a big program into files. A helper file holds functions; the
main file loads it with `use "name"` (no `.zp` ending). Keep both
files in the same folder while learning.

File `util.zp`:

```zepa
fn shout(name):
    return upper(name)
```

File `main.zp`:

```zepa
use "util"
say shout("aung")
```

Run `zepa run main.zp`. Expected output:

```text
AUNG
```

For installed registry packages the import shape is
`import "json"` (section 15). Honest note: without the package
installed, the v2.13.0 binary answers
`FileNotFound: module not found: json` — install first, then import.

## 15. Packages

The registry (79 packages) holds ready-made code: `json`, `csv`,
`http`, `sqlite`, and more. Workflow: create a project, add the
package, then import it.

```bash
zepa new my_app
cd my_app
zepa search json
zepa info json
zepa add json
zepa check .
zepa run src/main.zp
```

What each step does: `search` finds packages, `info` shows versions,
`add` records the dependency in `zepa.toml`, resolves it, writes
`zepa.lock`, and installs it. Then in code:

```zepa
import "json"
say "json package ready"
```

Expected output (after `zepa add json` succeeds):

```text
json package ready
```

Note: exact function names differ per package — read the package
page from `zepa info <name>` instead of guessing. For plain JSON
you often need no package at all: see section 17.

## 16. Files

Built-ins: `write_text(path, text)` writes a file,
`read_text(path)` reads it back as one string, `read_lines(path)`
reads it as a list of lines, `exists(path)` checks first. File
access stays inside your project folder.

```zepa
write_text("note.txt", "hello file")
say exists("note.txt")
say read_text("note.txt")
say read_lines("note.txt")
```

Expected output:

```text
true
hello file
[hello file]
```

## 17. JSON

JSON is the text format programs use to exchange data. It is built
in: `json(value)` turns a map/list into JSON text, and
`from_json(text)` turns JSON text back into a map/list.

```zepa
let person = {"name": "Aung", "age": 20}
say json(person)
let parsed = from_json("{\"name\": \"May\"}")
say parsed["name"]
```

Expected output:

```text
{"age":20,"name":"Aung"}
May
```

Combine with files to save data: `write_text("data.json", json(person))`,
then later `from_json(read_text("data.json"))`.

## 18. SQLite (honest guest example)

SQLite is a small database in one file. Honest status: Zepa-side
SQL execution from a `.zp` program is **not proven** in v2.13.0, so
this guide shows no fake database call. What exists today:

- CLI migration tools for web projects: `zepa db check`,
  `zepa db plan`, `zepa db inspect`, `zepa db migrate`
  (add `--dry-run` to preview, `--check` to verify).
- A `sqlite` registry package (`zepa info sqlite`) — check its page
  for the current API before writing code against it.

One idea to learn now, whatever the API: **parameterized queries**.
The SQL contains a `?` placeholder and the value travels separately,
so a value can never rewrite the query (this prevents SQL
injection). Never glue user text into SQL with `+`.

```sql
SELECT name FROM users WHERE role = ?
```

Until the guest API is proven, store small data as JSON in a file
(section 17) — it is simple and it works today.

## 19. Testing

A test checks that code does what you expect. `assert(condition,
"message")` passes silently when the condition is `true` and fails
loudly when it is `false`. Put tests in files ending `_test.zp` and
run them all with `zepa test .` from the project folder.

File `math_test.zp`:

```zepa
fn add(a, b):
    return a + b

assert(add(2, 3) == 5, "2 + 3 is 5")
assert(add(0, 0) == 0, "0 + 0 is 0")
say "all tests passed"
```

Run `zepa run math_test.zp` (or `zepa test .`). Expected output:

```text
all tests passed
```

Try breaking it: change `5` to `6` and watch the assert fail with
your message. That failure message is the test doing its job.

## 20. CLI commands

| Command | What it does |
|---|---|
| `zepa --version` | Show the version |
| `zepa run main.zp` | Run a program |
| `zepa check main.zp` | Check for errors without running (`--json` for machine-readable diagnostics) |
| `zepa fmt main.zp` | Format the file (`--check` only reports) |
| `zepa test .` | Run all `*_test.zp` files in the project |
| `zepa new my_app` | Create a new project (`--template hello\|cli\|api\|library`) |
| `zepa search json` | Search the package registry |
| `zepa info json` | Show a package's versions and metadata |
| `zepa add json` | Add, lock, and install a package |
| `zepa remove json` | Remove a package and re-lock |
| `zepa doctor` | Check runtime and project environment |
| `zepa db plan` | Show the read-only SQLite migration plan |

## 21. Common errors and fixes

**1. Unterminated string** — you forgot the closing quote.

```zepa
say "oops
```

`zepa check` answers:
`SyntaxError ... unterminated string at 1:1`. Read it as
**where** (line 1, column 1) + **what** (string not closed).
Fix: `say "oops"`.

**2. Undefined variable / function** —
`NameError: undefined variable: null` or
`undefined function: Dog`. The name does not exist: check spelling,
check you created it with `let` / `fn` first, and remember there is
no `null` in v2.13.0.

**3. Module not found** —
`FileNotFound: module not found: json`. The package is not installed
yet: run `zepa add json` inside your project first (section 15).
For your own files use `use "util"`, not `import "util.zp"`.

**4. Decimal number rejected** — `let x = 1.5` fails with
`expected member name after '.'`. v2.13.0 numbers are whole numbers;
store `150` for 1.50, or keep amounts in whole kyat.

**5. Indentation** — blocks (`if`, `for`, `fn`, …) need their body
indented, all lines lined up (4 spaces). Run `zepa fmt file.zp` to
tidy formatting, and `zepa check file.zp` before every run while
learning.

## 22. Mini projects

Three complete programs. Type them, run them, then change them.

### Project 1: Calculator

```zepa
fn calc(a, op, b):
    if op == "+":
        return a + b
    elif op == "-":
        return a - b
    elif op == "*":
        return a * b
    elif op == "/":
        if b == 0:
            raise "cannot divide by zero"
        return a / b
    raise "unknown operator: " + op

say calc(10, "+", 5)
say calc(10, "*", 5)
try:
    say calc(10, "/", 0)
catch err:
    say err
```

Expected output:

```text
15
50
cannot divide by zero
```

### Project 2: Todo list

```zepa
let todos = []

fn add_task(task):
    return todos + [task]

todos = add_task("Buy rice")
todos = add_task("Study Zepa")
for i in range(len(todos)):
    say str(i + 1) + ". " + todos[i]
say "Total: " + str(len(todos))
```

Expected output:

```text
1. Buy rice
2. Study Zepa
Total: 2
```

Next step for you: save the todos with `write_text("todos.json",
json(todos))` and load them back with `from_json` (sections 16–17).

### Project 3: Grade checker

```zepa
fn grade(score):
    if score >= 80:
        return "A"
    elif score >= 60:
        return "B"
    elif score >= 40:
        return "C"
    else:
        return "Fail"

let scores = [95, 72, 45, 30]
for score in scores:
    say str(score) + " -> " + grade(score)
```

Expected output:

```text
95 -> A
72 -> B
45 -> C
30 -> Fail
```

You now know the core of Zepa: `say`, `let`, strings, numbers,
booleans, decisions, loops, functions, lists, maps, errors, modules,
packages, files, JSON, tests, and the CLI. Next: rebuild these
projects your own way, then explore the registry with
`zepa search <word>`.
