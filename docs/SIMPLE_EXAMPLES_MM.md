# Zepa Language Guide — ရိုးရှင်းသော ဥပမာများ (မြန်မာ)

Zepa (ဇီပါ) သည် programming language အသစ်တစ်ခုပါ။ File အဆုံးသတ်က
`.zp` ပါ။ ဒီ guide မှာ အကြောင်းအရာတစ်ခုချင်းစီကို အဆင့်ဆင့်
သင်ပေးမယ် — ရှင်းလင်းချက်တိုတို၊ code ရိုးရိုး၊ ထွက်လာမယ့် output။
ဥပမာတစ်ခုချင်းစီကို copy ကူးပြီး run ကြည့်ပါ၊ ပြီးရင် တစ်ခုခု
ပြောင်းပြီး ထပ် run ကြည့်ပါ။ ဒါဟာ လေ့လာနည်းအမှန်ပါ။

**အခြေအနေမှန် (အရင်ဖတ်ပါ):** နောက်ဆုံး release က **v2.15.0** ပါ
(2027-01-02 ထုတ်ပြီး, tag `f38ffa2`; Linux+Windows archive
များသာ, macOS archive/signature/manifest ကျန်သေး)။ CLI က Rust reference
implementation ပါ (`self_hosted=false` — Zepa က သူ့ကိုယ်သူ
compile မလုပ်နိုင်သေးပါ)။ B4 အထောက်အထားက **partial:
Linux + Windows (CI #1466 green 22/22), macOS ကျန်သေး** — full
3-platform B4 မဟုတ်၊ full green မဟုတ်; နောက်ဆုံး full
3-platform အထောက်အထားက CI #1303 (`6a471fa`) ပါ။ Package
registry မှာ **package 79 ခု** live ရှိတယ်။ အောက်က
ဥပမာအများစုကို တကယ့် `zepa 2.13.0` binary နဲ့ run
စမ်းပြီးသား (အဲဒါက စမ်းထားတဲ့ provenance ဖြစ်ပြီး body ထဲက
version မှတ်ချက်တွေက အဲဒီ binary ကို ရည်ညွှန်းတယ်; ဥပမာတိုင်းကို
v2.15.0 ပေါ် ပြန် run စမ်းဖို့ ကျန်သေးတယ်)၊ example-shape သက်သက်ဖြစ်တဲ့
နေရာတွေကို ရှင်းရှင်းလင်းလင်း မှတ်ထားတယ်။ Zepa နဲ့ production
system မဆောက်သေးပါနဲ့ — လေ့လာပါ၊ စမ်းပါ၊ contribute လုပ်ပါ။

Link များ: GitHub https://github.com/hidecard/zepa ·
Studio (browser ထဲမှာ စမ်းရန်) https://zepalang-dev.github.io/zepa-studio/ ·
Docs https://zepalang-dev.github.io/Zepa-Docs/

## 1. Install လုပ်ခြင်းနှင့် အမြန်စတင်ခြင်း

အဆင့်ဆင့် လုပ်ပါ:

1. https://github.com/hidecard/zepa/releases ဖွင့်ပြီး ကိုယ့် system
   အတွက် asset download ပါ (Windows `.zip`၊ macOS၊ Linux)။
2. Zip ဖြည်ပါ။ Program တစ်ခုပဲ ရမယ်: `zepa.exe` (Windows) သို့မဟုတ်
   `zepa` (macOS/Linux)။
3. macOS/Linux မှာ run လို့ရအောင် လုပ်ပါ: `chmod +x zepa`
4. အလုပ်လုပ်လား စစ်ပါ:

```bash
zepa --version
```

ထွက်လာမယ့် output:

```text
zepa 2.15.0 (native)
```

5. Install မလုပ်ချင်ရင် အပေါ်က Studio link ဖွင့်ပါ၊ Hello ဥပမာ
   ရွေးပြီး **Run** နှိပ်ပါ။ ဒါဟာ browser ထဲက တကယ့် Zepa
   evaluator (WebAssembly) ပါ၊ အတုမဟုတ်ပါ။

6. Project အသစ် အချိန်မရွေး ဆောက်နိုင်တယ်:

```bash
zepa new my_app
zepa check my_app
zepa run my_app/src/main.zp
```

## 2. Hello, Zepa

`say` က screen ပေါ်မှာ စာတစ်ကြောင်း ထုတ်ပြတယ်။ စာသားကို double
quote `"..."` ထဲ ထည့်ရတယ်။ တစ်ကြောင်းက statement တစ်ခုပါ။
`#` က comment စတယ် — computer က ကျော်ဖတ်တယ်၊ လူက ဖတ်ဖို့ပါ။

```zepa
# My first program
say "Hello, Zepa!"
say "မင်္ဂလာပါ"
```

ထွက်လာမယ့် output:

```text
Hello, Zepa!
မင်္ဂလာပါ
```

`hello.zp` အဖြစ် save ပြီး run ပါ: `zepa run hello.zp`

## 3. Variable နှင့် type များ

Variable ဆိုတာ တန်ဖိုးတစ်ခုထည့်ထားတဲ့ နာမည်ရှိတဲ့ box ပါ။
`let` နဲ့ ဆောက်တယ်။ Type ရေးစရာမလိုဘူး — တန်ဖိုးကိုကြည့်ပြီး
Zepa က သိတယ်။ နောက်မှ တန်ဖိုးပြောင်းချင်ရင် `let` **မပါဘဲ**
နာမည်ပဲ ပြန်ရေးပါ။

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

ထွက်လာမယ့် output:

```text
Aung
20
21
true
```

ဒီ guide ထဲက အဓိက type များ: စာသား (string)၊ ကိန်းပြည့်၊
boolean (`true`/`false`)၊ list၊ map။ v2.13.0 မှာ `null` keyword
မရှိပါ — "ဘာမှမရှိသေး" အတွက် စာသားလွတ် `""` သို့မဟုတ် list
လွတ် `[]` သုံးပါ။

## 4. String (စာသား)

စာသားဆက်ဖို့ `+` သုံးပါ။ စာသားနဲ့ ဂဏန်းဆက်ချင်ရင် ဂဏန်းကို
`str(...)` နဲ့ စာသားအရင် ပြောင်းပါ။ အသုံးဝင်တဲ့ built-in များ:
`len` (အရှည်)၊ `upper`၊ `lower`၊ `trim` (နှစ်ဖက်က space ဖယ်ခြင်း)၊
`contains`၊ `starts_with`၊ `split`၊ `join`။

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

ထွက်လာမယ့် output:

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

## 5. ဂဏန်းများ

ကိန်းပြည့်တွေမှာ `+ - * / %` သုံးလို့ရတယ်။ v2.13.0 မှာ `/` က
ကိန်းပြည့်စားခြင်း (`7 / 2` ဆိုရင် `3` ရတယ်)၊ `%` က အကြွင်းပေးတယ်။
`1.5` လို ဒသမဂဏန်းကို v2.13.0 parser က လက်မခံသေးပါ — ပိုက်ဆံကို
ကျပ်ကိန်းပြည့်အဖြစ် ထားပါ၊ သို့မဟုတ် ရာပိုင်းကို ကိန်းပြည့်အဖြစ်
သိမ်းပါ။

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

ထွက်လာမယ့် output:

```text
5
6
12
3
1
4500
```

## 6. Boolean (true / false)

Boolean ဆိုတာ `true` သို့မဟုတ် `false` နှစ်ခုထဲက တစ်ခုပဲ။
နှိုင်းယှဉ်ခြင်း (`== != < > <= >=`) က boolean ထုတ်ပေးတယ်။
`and`၊ `or`၊ `not` နဲ့ ပေါင်းစပ်နိုင်တယ်။

```zepa
say 5 > 3
say 5 == 3
say true and false
say true or false
say not true
let age = 20
say age >= 18 and age < 60
```

ထွက်လာမယ့် output:

```text
true
false
false
true
false
true
```

## 7. If / elif / else (ဆုံးဖြတ်ခြင်း)

`if` က condition `true` ဖြစ်မှသာ သူ့ရဲ့ indent လုပ်ထားတဲ့ block
ကို run တယ်။ `elif` ဆိုတာ "else if" — နောက် condition ကို
စမ်းတယ်။ `else` က ဘာမှမကိုက်တဲ့အခါ run တယ်။ Indentation
(space 4 ခု) က language ရဲ့ အစိတ်အပိုင်းပါ: block ထဲက
စာကြောင်းတွေ ညီနေရမယ်။

```zepa
let score = 75
if score >= 80:
    say "A"
elif score >= 60:
    say "B"
else:
    say "C"
```

ထွက်လာမယ့် output:

```text
B
```

စမ်းကြည့်ပါ: `score` ကို `95` ပြောင်းပြီး ထပ် run ရင် `A` မြင်ရမယ်။
`30` ပြောင်းရင် `C` မြင်ရမယ်။

## 8. Loop များ: for နှင့် while

`for` က item တစ်ခုချင်းစီအတွက်၊ သို့မဟုတ် `range(...)` ထဲက
ဂဏန်းတစ်ခုချင်းစီအတွက် ထပ်လုပ်တယ်။ `range(3)` က `0, 1, 2`
ပေးတယ် — 3 **မတိုင်ခင်** ရပ်တယ်။ `while` က condition `true`
ဖြစ်နေသရွေ့ ထပ်လုပ်တယ်; အထဲမှာ တစ်ခုခု ပြောင်းနေအောင်
သေချာလုပ်ပါ၊ မဟုတ်ရင် ဘယ်တော့မှ မရပ်ဘူး။ `break` က loop ကနေ
စောစောထွက်တယ်; `continue` က နောက်တစ်ပတ်ကို ကျော်သွားတယ်။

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

ထွက်လာမယ့် output:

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

## 9. Function များ

Function ဆိုတာ နာမည်ရှိပြီး ပြန်သုံးလို့ရတဲ့ block ပါ။
`fn name(args):` နဲ့ စတယ်၊ body ကို indent လုပ်တယ်၊ `return` က
တန်ဖိုးကို ခေါ်တဲ့သူဆီ ပြန်ပို့တယ်။ Function ကို မခေါ်ခင်
အရင် သတ်မှတ်ပါ။

```zepa
fn greet(name):
    return "Hello, " + name

fn add(a, b):
    return a + b

say greet("Aung")
say greet("May")
say add(2, 3)
```

ထွက်လာမယ့် output:

```text
Hello, Aung
Hello, May
5
```

## 10. List များ

List က တန်ဖိုးအများကြီးကို အစဉ်လိုက် သိမ်းတယ်: `[1, 2, 3]`။
ပထမ item က index `0` မှာ ရှိတယ်။ `len` က item အရေအတွက်
ရေတွက်တယ်။ Item ထပ်ထည့်ဖို့ list တွေကို `+` နဲ့ ဆက်ပါ။
`sort` က စီပြီးသား copy ပြန်ပေးတယ်။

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

ထွက်လာမယ့် output:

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

## 11. Map များ

Map က နာမည်ရှိတဲ့ တန်ဖိုးတွေ သိမ်းတယ်:
`{"name": "Aung", "age": 20}`။ `person["name"]` နဲ့ ဖတ်ပါ၊
`person["age"] = 21` နဲ့ ပြောင်း/ထည့်ပါ။ `keys(map)` က
နာမည်တွေ စာရင်းပေးတယ်။ `get(map, key, fallback)` က လုံခြုံစွာ
ဖတ်တယ်: key မရှိရင် error အစား fallback ရတယ်။
သတိပြုရန်: map တစ်ခုလုံး print ရင် အထဲကအရာတွေ မဟုတ်ဘဲ
`{2 keys}` ပဲ ပြတယ် — လိုတဲ့ field တွေ print ပါ၊ သို့မဟုတ်
`json(...)` သုံးပါ (အပိုင်း 17)။

```zepa
let person = {"name": "Aung", "age": 20}
say person["name"]
person["age"] = 21
say person["age"]
say keys(person)
say get(person, "city", "Yangon")
```

ထွက်လာမယ့် output:

```text
Aung
21
[age, name]
Yangon
```

## 12. Class နှင့် object များ

Class က data ကို သူနဲ့ဆိုင်တဲ့ function တွေနဲ့ တစ်စုတည်း
ထုပ်ထားတယ်။ Document ထဲက ပုံစံ: method တွေက class ထဲက `fn`
တွေ၊ ပထမ parameter က `self` (object ကိုယ်တိုင်)၊ `init` က data
ပြင်ဆင်တယ်၊ object ဆောက်ဖို့ class နာမည်ကို ခေါ်တယ်။

> **အမှန်အတိုင်း မှတ်ချက်:** ဒီပုံစံက official docs ထဲမှာ ရှိတယ်၊
> ဒါပေမယ့် ဒီ guide အတွက် စမ်းခဲ့တဲ့ v2.13.0 binary က
> `NameError: undefined function: Dog` လို့ ပြန်ဖြေတယ် — အဲဒီ
> build မှာ class runtime support မသေချာသေးပါ။ ဒါကို
> **example-shape သက်သက်** လို့ သဘောထားပြီး ကိုယ့် build မှာ
> အရင် စစ်ပါ။

```zepa
class Dog:
    fn init(self, name):
        self.name = name

    fn bark(self):
        say self.name + " says woof"

let dog = Dog("Shwe")
dog.bark()
```

ထွက်လာမယ့် output (class support ရှိတဲ့အခါ):

```text
Shwe says woof
```

**ဒီနေ့ အလုပ်လုပ်တာ:** map + function နဲ့ အတူတူ အကြံရတယ်။

```zepa
fn make_dog(name):
    return {"name": name}

fn bark(dog):
    say dog["name"] + " says woof"

let dog = make_dog("Shwe")
bark(dog)
```

ထွက်လာမယ့် output:

```text
Shwe says woof
```

## 13. Error များ: try / catch

တစ်ခုခု မှားသွားရင် Zepa က error ထုတ်တယ်။ `try:` က အန္တရာယ်ရှိတဲ့
code ကို run တယ်; error ဖြစ်ရင် `catch err:` ကို ခုန်သွားပြီး
`err` ထဲမှာ message ရှိတယ်။ (`except err:` လည်း လက်ခံတယ်။)
ကိုယ်ပိုင် error ကို `raise "message"` နဲ့ ထုတ်ပါ။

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

ထွက်လာမယ့် output:

```text
ok
caught an error
age must not be negative
```

သုညနဲ့ စားတာကိုလည်း အတူတူ ဖမ်းတယ်: `say 1 / 0` ကို `try:` ထဲ
ထည့်ရင် crash ဖြစ်မယ့်အစား `catch` block run တယ်။

## 14. Module နှင့် import

Program ကြီးကို file တွေ ခွဲပါ။ Helper file ထဲမှာ function တွေ
ထားတယ်; main file က `use "name"` နဲ့ load လုပ်တယ် (`.zp` အဆုံး
မပါဘူး)။ လေ့လာနေတုန်း file နှစ်ခုလုံး folder တစ်ခုတည်းမှာ
ထားပါ။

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

`zepa run main.zp` run ပါ။ ထွက်လာမယ့် output:

```text
AUNG
```

Install လုပ်ပြီးသား registry package တွေအတွက် import ပုံစံက
`import "json"` ပါ (အပိုင်း 15)။ အမှန်အတိုင်း မှတ်ချက်: package
install မလုပ်ရသေးရင် v2.13.0 binary က
`FileNotFound: module not found: json` လို့ ပြန်ဖြေတယ် — အရင်
install လုပ်ပါ၊ ပြီးမှ import လုပ်ပါ။

## 15. Package များ

Registry (package 79 ခု) ထဲမှာ အဆင်သင့် code တွေ ရှိတယ်: `json`၊
`csv`၊ `http`၊ `sqlite` နဲ့ တခြားတွေ။ လုပ်ငန်းစဉ်: project
ဆောက်ပါ၊ package ထည့်ပါ၊ ပြီးရင် import လုပ်ပါ။

```bash
zepa new my_app
cd my_app
zepa search json
zepa info json
zepa add json
zepa check .
zepa run src/main.zp
```

အဆင့်တစ်ခုချင်းစီ ဘာလုပ်လဲ: `search` က package ရှာတယ်၊ `info` က
version တွေ ပြတယ်၊ `add` က dependency ကို `zepa.toml` ထဲ
မှတ်တယ်၊ resolve လုပ်တယ်၊ `zepa.lock` ရေးတယ်၊ install လုပ်တယ်။
ပြီးရင် code ထဲမှာ:

```zepa
import "json"
say "json package ready"
```

ထွက်လာမယ့် output (`zepa add json` အောင်မြင်ပြီးနောက်):

```text
json package ready
```

မှတ်ချက်: function နာမည်အတိအကျက package တစ်ခုနဲ့တစ်ခု မတူဘူး —
မှန်းမရေးဘဲ `zepa info <name>` က package page ကို ဖတ်ပါ။
JSON သက်သက်အတွက်ဆိုရင် package မလိုတာ များတယ်: အပိုင်း 17 ကြည့်ပါ။

## 16. File များ

Built-in များ: `write_text(path, text)` က file ရေးတယ်၊
`read_text(path)` က စာသားတစ်ခုအဖြစ် ပြန်ဖတ်တယ်၊
`read_lines(path)` က စာကြောင်း list အဖြစ် ဖတ်တယ်၊
`exists(path)` က အရင် စစ်တယ်။ File access က ကိုယ့် project
folder ထဲမှာပဲ ရှိတယ်။

```zepa
write_text("note.txt", "hello file")
say exists("note.txt")
say read_text("note.txt")
say read_lines("note.txt")
```

ထွက်လာမယ့် output:

```text
true
hello file
[hello file]
```

## 17. JSON

JSON ဆိုတာ program တွေ data အပြန်အလှန် လဲလှယ်တဲ့ စာသား format
ပါ။ Built-in ပါပြီးသား: `json(value)` က map/list ကို JSON စာသား
ပြောင်းတယ်၊ `from_json(text)` က JSON စာသားကို map/list ပြန်
ပြောင်းတယ်။

```zepa
let person = {"name": "Aung", "age": 20}
say json(person)
let parsed = from_json("{\"name\": \"May\"}")
say parsed["name"]
```

ထွက်လာမယ့် output:

```text
{"age":20,"name":"Aung"}
May
```

File နဲ့ ပေါင်းပြီး data သိမ်းပါ:
`write_text("data.json", json(person))`၊ နောက်မှ
`from_json(read_text("data.json"))`။

## 18. SQLite (အမှန်အတိုင်း guest ဥပမာ)

SQLite ဆိုတာ file တစ်ခုထဲက database သေးသေးလေးပါ။ အခြေအနေမှန်:
`.zp` program ကနေ Zepa-side SQL execution က v2.13.0 မှာ
**မသေချာသေးပါ**၊ ဒါကြောင့် ဒီ guide မှာ အတု database call
မပြဘူး။ ဒီနေ့ ရှိတာတွေ:

- Web project တွေအတွက် CLI migration tool များ: `zepa db check`၊
  `zepa db plan`၊ `zepa db inspect`၊ `zepa db migrate`
  (ကြိုကြည့်ဖို့ `--dry-run`၊ စစ်ဖို့ `--check` ထည့်ပါ)။
- `sqlite` registry package (`zepa info sqlite`) — code မရေးခင်
  လက်ရှိ API အတွက် သူ့ page ကို စစ်ပါ။

API ဘာပဲဖြစ်ဖြစ် အခု လေ့လာထားရမယ့် အကြံတစ်ခု:
**parameterized query** များ။ SQL ထဲမှာ `?` placeholder ရှိပြီး
တန်ဖိုးက သီးခြား သွားတယ်၊ ဒါကြောင့် တန်ဖိုးက query ကို
ပြန်ရေးလို့ မရဘူး (ဒါက SQL injection ကို ကာကွယ်တယ်)။
User စာသားကို `+` နဲ့ SQL ထဲ ဘယ်တော့မှ မကပ်ပါနဲ့။

```sql
SELECT name FROM users WHERE role = ?
```

Guest API မသေချာသေးခင် data သေးသေးကို file ထဲမှာ JSON အဖြစ်
သိမ်းပါ (အပိုင်း 17) — ရိုးရှင်းပြီး ဒီနေ့ အလုပ်လုပ်တယ်။

## 19. Testing (စမ်းသပ်ခြင်း)

Test ဆိုတာ code က မျှော်လင့်ထားတဲ့အတိုင်း လုပ်လား စစ်တာပါ။
`assert(condition, "message")` က condition `true` ဆိုရင် တိတ်တိတ်
အောင်တယ်၊ `false` ဆိုရင် အသံကျယ်ကျယ် ကျတယ်။ Test တွေကို
`_test.zp` နဲ့ ဆုံးတဲ့ file တွေထဲ ထည့်ပြီး project folder ကနေ
`zepa test .` နဲ့ အကုန် run ပါ။

File `math_test.zp`:

```zepa
fn add(a, b):
    return a + b

assert(add(2, 3) == 5, "2 + 3 is 5")
assert(add(0, 0) == 0, "0 + 0 is 0")
say "all tests passed"
```

`zepa run math_test.zp` run ပါ (သို့မဟုတ် `zepa test .`)။
ထွက်လာမယ့် output:

```text
all tests passed
```

ဖျက်ကြည့်ပါ: `5` ကို `6` ပြောင်းပြီး assert က ကိုယ့် message နဲ့
ကျတာကို ကြည့်ပါ။ အဲဒီ failure message က test က သူ့အလုပ်
လုပ်နေတာပါ။

## 20. CLI command များ

| Command | ဘာလုပ်လဲ |
|---|---|
| `zepa --version` | Version ပြတယ် |
| `zepa run main.zp` | Program run တယ် |
| `zepa check main.zp` | မ run ဘဲ error စစ်တယ် (`--json` ဆိုရင် machine ဖတ်နိုင်တဲ့ diagnostics) |
| `zepa fmt main.zp` | File format လုပ်တယ် (`--check` ဆိုရင် report ပဲ) |
| `zepa test .` | Project ထဲက `*_test.zp` file အကုန် run တယ် |
| `zepa new my_app` | Project အသစ် ဆောက်တယ် (`--template hello\|cli\|api\|library`) |
| `zepa search json` | Package registry မှာ ရှာတယ် |
| `zepa info json` | Package ရဲ့ version နဲ့ metadata ပြတယ် |
| `zepa add json` | Package ထည့်၊ lock လုပ်၊ install လုပ်တယ် |
| `zepa remove json` | Package ဖယ်ပြီး ပြန် lock လုပ်တယ် |
| `zepa doctor` | Runtime နဲ့ project environment စစ်တယ် |
| `zepa db plan` | Read-only SQLite migration plan ပြတယ် |

## 21. အဖြစ်များတဲ့ error နှင့် ပြင်နည်း

**1. Unterminated string** — ပိတ်တဲ့ quote မေ့ထားတယ်။

```zepa
say "oops
```

`zepa check` က ပြန်ဖြေတယ်:
`SyntaxError ... unterminated string at 1:1`။ ဒါကို
**ဘယ်နေရာ** (line 1, column 1) + **ဘာမှား** (string မပိတ်ရသေး)
လို့ ဖတ်ပါ။ ပြင်နည်း: `say "oops"`။

**2. Undefined variable / function** —
`NameError: undefined variable: null` သို့မဟုတ်
`undefined function: Dog`။ အဲဒီနာမည် မရှိဘူး: စာလုံးပေါင်း စစ်ပါ၊
`let` / `fn` နဲ့ အရင် ဆောက်ထားလား စစ်ပါ၊ v2.13.0 မှာ `null`
မရှိတာ သတိရပါ။

**3. Module not found** —
`FileNotFound: module not found: json`။ Package install မလုပ်ရသေးဘူး:
project ထဲမှာ `zepa add json` အရင် run ပါ (အပိုင်း 15)။
ကိုယ့် file တွေအတွက်ဆိုရင် `import "util.zp"` မဟုတ်ဘဲ
`use "util"` သုံးပါ။

**4. ဒသမဂဏန်း ပယ်ချခံရခြင်း** — `let x = 1.5` က
`expected member name after '.'` နဲ့ ကျတယ်။ v2.13.0 ဂဏန်းတွေက
ကိန်းပြည့်တွေပါ; 1.50 အတွက် `150` သိမ်းပါ၊ သို့မဟုတ် ပမာဏကို
ကျပ်ကိန်းပြည့်နဲ့ ထားပါ။

**5. Indentation** — block တွေ (`if`၊ `for`၊ `fn`၊ …) က body ကို
indent လုပ်ထားဖို့ လိုတယ်၊ စာကြောင်းအကုန် ညီနေရမယ် (space 4 ခု)။
Formatting သပ်ရပ်ဖို့ `zepa fmt file.zp` run ပါ၊ လေ့လာနေတုန်း
run တိုင်းမတိုင်ခင် `zepa check file.zp` လုပ်ပါ။

## 22. Mini project များ

Program အပြည့်အစုံ သုံးခု။ ရိုက်ထည့်ပါ၊ run ပါ၊ ပြီးရင် ပြောင်းပါ။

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

ထွက်လာမယ့် output:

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

ထွက်လာမယ့် output:

```text
1. Buy rice
2. Study Zepa
Total: 2
```

ကိုယ့်အတွက် နောက်တစ်ဆင့်: todo တွေကို
`write_text("todos.json", json(todos))` နဲ့ သိမ်းပြီး `from_json`
နဲ့ ပြန် load ပါ (အပိုင်း 16–17)။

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

ထွက်လာမယ့် output:

```text
95 -> A
72 -> B
45 -> C
30 -> Fail
```

အခု Zepa ရဲ့ အဓိကအပိုင်းကို သိပြီ: `say`၊ `let`၊ string၊ ဂဏန်း၊
boolean၊ ဆုံးဖြတ်ခြင်း၊ loop၊ function၊ list၊ map၊ error၊ module၊
package၊ file၊ JSON၊ test၊ CLI။ နောက်တစ်ဆင့်: ဒီ project တွေကို
ကိုယ့်နည်းနဲ့ ပြန်ဆောက်ပါ၊ ပြီးရင် `zepa search <word>` နဲ့
registry ကို လေ့လာပါ။
