#![forbid(unsafe_code)]
#![allow(clippy::type_complexity)]

mod ast;
mod async_runtime;
#[cfg(feature = "host")]
mod bootstrap;
mod bytecode;
#[cfg(all(test, feature = "host"))]
mod corpus;
mod diagnostics;
mod env_compat;
mod lexer;

use diagnostics::ZepaError;
use lexer::Token;
mod value;

use value::{collect_bounded_values, EnvFrame, Function, Param, StaticSignature, Value};
#[cfg(feature = "host")]
mod database;
mod parser;
#[cfg(feature = "host")]
mod project;
#[cfg(feature = "host")]
mod registry;
#[cfg(feature = "host")]
mod registry_index;

use parser::{
    annotation_matches, generic_parts, generic_type, is_allowed_annotation,
    is_allowed_annotation_with_type_params, matching_paren,
    parse_function_name_type_parameters_and_defaults, parse_signature, split_static_args,
    split_type_args, static_literal_type,
};
#[cfg(feature = "host")]
mod cli;
#[cfg(feature = "host")]
mod new_project;

mod evaluator;
#[cfg(feature = "host")]
mod lsp;
mod runtime_state;
mod stdlib;
mod stdlib_catalog;
mod stdlib_db;
mod stdlib_tcp;

use evaluator::{
    bounded_range_values, call_function_with_context, call_method_with_context,
    check_method_visibility, constructor_delegates_to_parent, direct_builtin_with_context,
    duration_value, initialize_object_fields, operate, utc_now_value, validate_source_layout,
    value_to_json, value_type_name, Flow,
};

#[cfg(feature = "host")]
use project::{resolve_module, run_zepa_tests, validate_project};
#[cfg(not(feature = "host"))]
fn resolve_module(_base: &Path, _raw: &str) -> Option<PathBuf> {
    None // Browser: no filesystem module loading; imports fail closed.
}
#[cfg(not(feature = "host"))]
fn validate_project(_dir: &Path) -> Result<String, String> {
    Err("project validation is not available in the browser build".into())
}

use runtime_state::ExecutionContext;

pub use ast::parse_program;
pub use evaluator::{execute_ast_program_with_context, json_to_value};
#[cfg(feature = "host")]
pub use project::parse_resolved_lockfile;
#[cfg(feature = "host")]
pub use project::{manifest_permissions, FilesystemPermission, ManifestPermissions};
#[cfg(feature = "host")]
pub use registry::parse_index_bytes;

use std::{
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
    process,
    rc::Rc,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
pub(crate) const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
pub(crate) type ZepaResult<T> = Result<T, ZepaError>;

pub(crate) fn run_checked(source: &str, base: &Path) -> ZepaResult<()> {
    run(source, base).map_err(ZepaError::from_message)
}

pub(crate) fn read_limited_text(path: &Path, operation: &str) -> Result<String, String> {
    let metadata = fs::metadata(path).map_err(|e| format!("{operation} failed: {e}"))?;
    if metadata.len() > MAX_FILE_BYTES {
        return Err(format!(
            "{operation} failed: file exceeds the {MAX_FILE_BYTES} byte limit"
        ));
    }
    fs::read_to_string(path).map_err(|e| format!("{operation} failed: {e}"))
}

pub(crate) fn write_limited_text(
    path: &Path,
    content: &str,
    operation: &str,
) -> Result<(), String> {
    if content.len() as u64 > MAX_FILE_BYTES {
        return Err(format!(
            "{operation} failed: content exceeds the {MAX_FILE_BYTES} byte limit"
        ));
    }
    fs::write(path, content).map_err(|e| format!("{operation} failed: {e}"))
}

struct ExprParser<'a> {
    tokens: &'a [Token],
    pos: usize,
    vars: &'a HashMap<String, Value>,
    funcs: &'a HashMap<String, Rc<Function>>,
    context: &'a mut ExecutionContext,
}
impl<'a> ExprParser<'a> {
    fn new(
        t: &'a [Token],
        v: &'a HashMap<String, Value>,
        f: &'a HashMap<String, Rc<Function>>,
        context: &'a mut ExecutionContext,
    ) -> Self {
        Self {
            tokens: t,
            pos: 0,
            vars: v,
            funcs: f,
            context,
        }
    }
    fn call_args(&mut self) -> Result<Vec<Value>, String> {
        let mut args = Vec::new();
        if *self.peek() != Token::RParen {
            loop {
                args.push(self.parse(0)?);
                if *self.peek() == Token::RParen {
                    break;
                }
                if self.take() != Token::Comma {
                    return Err("expected comma in call".into());
                }
            }
        }
        if self.take() != Token::RParen {
            return Err("expected ) after call".into());
        }
        Ok(args)
    }
    fn peek(&self) -> &Token {
        let last = self.tokens.len().saturating_sub(1);
        &self.tokens[self.pos.min(last)]
    }
    fn take(&mut self) -> Token {
        let token = self.peek().clone();
        self.pos = self.pos.saturating_add(1);
        token
    }
    fn parse_complete(&mut self) -> Result<Value, String> {
        let value = self.parse(0)?;
        if *self.peek() != Token::End {
            return Err(format!(
                "unexpected token after expression: {:?}",
                self.peek()
            ));
        }
        Ok(value)
    }
    fn parse(&mut self, min: u8) -> Result<Value, String> {
        let mut left = match self.take() {
            Token::Number(n) => Value::Number(n),
            Token::Text(s) => Value::Text(s),
            Token::Minus => match self.parse(4)? {
                Value::Number(n) => Value::Number(-n),
                _ => return Err("unary - expects a number".into()),
            },
            Token::Name(n) if n == "true" => Value::Bool(true),
            Token::Name(n) if n == "false" => Value::Bool(false),
            Token::Name(n) if n == "not" => Value::Bool(!self.parse(4)?.truthy()),
            Token::Name(n) if n == "none" => Value::None,
            Token::Name(n) if n == "len" && *self.peek() == Token::LParen => {
                self.take();
                let v = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after len".into());
                }
                match v {
                    Value::List(x) => Value::Number(x.len() as i64),
                    Value::Text(x) => Value::Number(x.chars().count() as i64),
                    _ => return Err("len expects a list or text".into()),
                }
            }
            Token::Name(n) if n == "str" && *self.peek() == Token::LParen => {
                self.take();
                let v = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after str".into());
                }
                Value::Text(v.show())
            }
            Token::Name(n) if n == "now" && *self.peek() == Token::LParen => {
                self.take();
                if self.take() != Token::RParen {
                    return Err("expected ) after now".into());
                }
                Value::Number(
                    SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map_err(|_| "system clock is before Unix epoch".to_string())?
                        .as_secs() as i64,
                )
            }
            Token::Name(n)
                if (n == "log_record" || n == "log_json") && *self.peek() == Token::LParen =>
            {
                self.take();
                let level = self.parse(0)?;
                if self.take() != Token::Comma {
                    return Err(format!("expected comma in {n}"));
                }
                let message = self.parse(0)?;
                if self.take() != Token::Comma {
                    return Err(format!("expected second comma in {n}"));
                }
                let fields = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err(format!("expected ) after {n}"));
                }
                direct_builtin_with_context(
                    n.as_str(),
                    vec![level, message, fields],
                    Some(&mut *self.context),
                )?
                .ok_or_else(|| format!("unknown standard function: {n}"))?
            }
            Token::Name(n) if n == "task_join_timeout" && *self.peek() == Token::LParen => {
                self.take();
                let value = self.parse(0)?;
                if self.take() != Token::Comma {
                    return Err(format!("expected comma in {n}"));
                }
                let poll_budget = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err(format!("expected ) after {n}"));
                }
                direct_builtin_with_context(
                    n.as_str(),
                    vec![value, poll_budget],
                    Some(&mut *self.context),
                )?
                .ok_or_else(|| format!("unknown standard function: {n}"))?
            }
            Token::Name(n)
                if (n == "spawn"
                    || n == "task_join"
                    || n == "task_is_ready"
                    || n == "task_cancel")
                    && *self.peek() == Token::LParen =>
            {
                self.take();
                let value = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err(format!("expected ) after {n}"));
                }
                direct_builtin_with_context(n.as_str(), vec![value], Some(&mut *self.context))?
                    .ok_or_else(|| format!("unknown standard function: {n}"))?
            }
            Token::Name(n) if n == "sleep" && *self.peek() == Token::LParen => {
                self.take();
                let v = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after sleep".into());
                }
                match v {
                    Value::Number(ms) if ms >= 0 => {
                        if ms > stdlib::MAX_SLEEP_MILLISECONDS {
                            return Err(format!(
                                "sleep exceeds the {} millisecond limit",
                                stdlib::MAX_SLEEP_MILLISECONDS
                            ));
                        }
                        thread::sleep(Duration::from_millis(ms as u64));
                        Value::None
                    }
                    _ => return Err("sleep expects a non-negative number of milliseconds".into()),
                }
            }
            Token::Name(n) if n == "env" && *self.peek() == Token::LParen => {
                self.take();
                let key = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after env".into());
                }
                match key {
                    Value::Text(k) => Value::Text(env_compat::env_var(&k).unwrap_or_default()),
                    _ => return Err("env expects a text key".into()),
                }
            }
            Token::Name(n) if n == "has_env" && *self.peek() == Token::LParen => {
                self.take();
                let key = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after has_env".into());
                }
                match key {
                    Value::Text(k) => Value::Bool(env_compat::env_var_os(&k).is_some()),
                    _ => return Err("has_env expects a text key".into()),
                }
            }
            Token::Name(n) if n == "env_get" && *self.peek() == Token::LParen => {
                self.take();
                let key = self.parse(0)?;
                if self.take() != Token::Comma {
                    return Err("expected comma in env_get".into());
                }
                let default = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after env_get".into());
                }
                match (key, default) {
                    (Value::Text(key), Value::Text(default)) => {
                        Value::Text(env_compat::env_var(&key).unwrap_or(default))
                    }
                    _ => return Err("env_get expects two text arguments".into()),
                }
            }
            Token::Name(n) if n == "config_dir" && *self.peek() == Token::LParen => {
                self.take();
                if self.take() != Token::RParen {
                    return Err("expected ) after config_dir".into());
                }
                Value::Text(legacy_configuration_directory())
            }
            Token::Name(n) if n == "config_path" && *self.peek() == Token::LParen => {
                self.take();
                let name = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after config_path".into());
                }
                let Value::Text(name) = name else {
                    return Err("config_path expects a text file name".into());
                };
                Value::Text(legacy_configuration_path(&name)?)
            }
            Token::Name(n) if n == "exists" && *self.peek() == Token::LParen => {
                self.take();
                let path = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after exists".into());
                }
                match path {
                    Value::Text(p) => Value::Bool(Path::new(&p).exists()),
                    _ => return Err("exists expects a text path".into()),
                }
            }
            Token::Name(n) if n == "path_join" && *self.peek() == Token::LParen => {
                self.take();
                let mut parts = Vec::new();
                if *self.peek() != Token::RParen {
                    loop {
                        parts.push(match self.parse(0)? {
                            Value::Text(p) => p,
                            _ => return Err("path_join expects text parts".into()),
                        });
                        if *self.peek() == Token::RParen {
                            break;
                        }
                        if self.take() != Token::Comma {
                            return Err("expected comma in path_join".into());
                        }
                    }
                }
                self.take();
                Value::Text(
                    parts
                        .into_iter()
                        .fold(PathBuf::new(), |mut path, part| {
                            path.push(part);
                            path
                        })
                        .to_string_lossy()
                        .into(),
                )
            }
            Token::Name(n) if n == "basename" && *self.peek() == Token::LParen => {
                self.take();
                let path = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after basename".into());
                }
                match path {
                    Value::Text(p) => Value::Text(
                        Path::new(&p)
                            .file_name()
                            .and_then(|x| x.to_str())
                            .unwrap_or("")
                            .into(),
                    ),
                    _ => return Err("basename expects a text path".into()),
                }
            }
            Token::Name(n) if n == "dirname" && *self.peek() == Token::LParen => {
                self.take();
                let path = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after dirname".into());
                }
                match path {
                    Value::Text(p) => Value::Text(
                        Path::new(&p)
                            .parent()
                            .and_then(|x| x.to_str())
                            .unwrap_or("")
                            .into(),
                    ),
                    _ => return Err("dirname expects a text path".into()),
                }
            }
            Token::Name(n)
                if ["pow", "min", "max"].contains(&n.as_str()) && *self.peek() == Token::LParen =>
            {
                self.take();
                let left = self.parse(0)?;
                if self.take() != Token::Comma {
                    return Err(format!("expected comma in {n}"));
                }
                let right = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err(format!("expected ) after {n}"));
                }
                stdlib::binary(&n, left, right)?
                    .ok_or_else(|| format!("unknown standard function: {n}"))?
            }
            Token::Name(n)
                if ["sqrt", "abs", "upper", "lower", "trim"].contains(&n.as_str())
                    && *self.peek() == Token::LParen =>
            {
                self.take();
                let value = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err(format!("expected ) after {n}"));
                }
                stdlib::unary(&n, value)?
                    .ok_or_else(|| format!("unknown standard function: {n}"))?
            }
            Token::Name(n) if n == "split" && *self.peek() == Token::LParen => {
                self.take();
                let text = self.parse(0)?;
                if self.take() != Token::Comma {
                    return Err("expected comma in split".into());
                }
                let separator = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after split".into());
                }
                match (text, separator) {
                    (Value::Text(x), Value::Text(sep)) => Value::List(collect_bounded_values(
                        x.split(&sep).map(|part| Value::Text(part.into())),
                        "split",
                    )?),
                    _ => return Err("split expects text and separator".into()),
                }
            }
            Token::Name(n) if n == "utc_now" && *self.peek() == Token::LParen => {
                self.take();
                if self.take() != Token::RParen {
                    return Err("utc_now expects no arguments".into());
                }
                utc_now_value()?
            }
            Token::Name(n) if n == "duration_parts" && *self.peek() == Token::LParen => {
                self.take();
                let milliseconds = match self.parse(0)? {
                    Value::Number(value) => value,
                    _ => return Err("duration_parts expects milliseconds as a number".into()),
                };
                if self.take() != Token::RParen {
                    return Err("expected ) after duration_parts".into());
                }
                duration_value(milliseconds)?
            }
            Token::Name(n) if n == "duration_between" && *self.peek() == Token::LParen => {
                self.take();
                let start = match self.parse(0)? {
                    Value::Number(value) => value,
                    _ => return Err("duration_between expects two millisecond numbers".into()),
                };
                if self.take() != Token::Comma {
                    return Err("expected comma in duration_between".into());
                }
                let end = match self.parse(0)? {
                    Value::Number(value) => value,
                    _ => return Err("duration_between expects two millisecond numbers".into()),
                };
                if self.take() != Token::RParen {
                    return Err("expected ) after duration_between".into());
                }
                let milliseconds = end
                    .checked_sub(start)
                    .ok_or_else(|| "duration_between integer overflow".to_string())?;
                duration_value(milliseconds)?
            }
            Token::Name(n) if n == "type" && *self.peek() == Token::LParen => {
                self.take();
                let v = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after type".into());
                }
                Value::Text(
                    match v {
                        Value::Text(_) => "text",
                        Value::Number(_) => "number",
                        Value::Bool(_) => "bool",
                        Value::List(_) => "list",
                        Value::Map(_) => "map",
                        Value::Object { .. } => "object",
                        Value::Callable(_) => "function",
                        Value::ResultOk(_) | Value::ResultErr(_) => "result",
                        Value::OptionSome(_) | Value::OptionNone => "option",
                        Value::Future(_) | Value::ScheduledFuture(_) => "future",
                        Value::None => "none",
                    }
                    .into(),
                )
            }
            Token::Name(n) if n == "keys" && *self.peek() == Token::LParen => {
                self.take();
                let v = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after keys".into());
                }
                match v {
                    Value::Map(m) => {
                        // Sort like the AST evaluator's `keys` (and
                        // `entries` below): HashMap iteration order
                        // varies between runs, so the legacy
                        // expression path must not leak it.
                        let mut keys = m.keys().cloned().collect::<Vec<_>>();
                        keys.sort();
                        Value::List(keys.into_iter().map(Value::Text).collect())
                    }
                    _ => return Err("keys expects a map".into()),
                }
            }
            Token::Name(n) if n == "entries" && *self.peek() == Token::LParen => {
                self.take();
                let v = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after entries".into());
                }
                match v {
                    Value::Map(m) => {
                        let mut keys = m.keys().cloned().collect::<Vec<_>>();
                        keys.sort();
                        Value::List(
                            keys.into_iter()
                                .map(|key| {
                                    let mut entry = HashMap::new();
                                    entry.insert("key".into(), Value::Text(key.clone()));
                                    entry.insert(
                                        "value".into(),
                                        m.get(&key).cloned().unwrap_or(Value::None),
                                    );
                                    Value::Map(entry)
                                })
                                .collect(),
                        )
                    }
                    _ => return Err("entries expects a map".into()),
                }
            }
            Token::Name(n) if n == "enumerate" && *self.peek() == Token::LParen => {
                self.take();
                let v = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after enumerate".into());
                }
                match v {
                    Value::List(values) => Value::List(
                        values
                            .into_iter()
                            .enumerate()
                            .map(|(index, value)| {
                                let mut entry = HashMap::new();
                                entry.insert("index".into(), Value::Number(index as i64));
                                entry.insert("value".into(), value);
                                Value::Map(entry)
                            })
                            .collect(),
                    ),
                    _ => return Err("enumerate expects a list".into()),
                }
            }
            Token::Name(n) if n == "contains" && *self.peek() == Token::LParen => {
                self.take();
                let collection = self.parse(0)?;
                if self.take() != Token::Comma {
                    return Err("expected comma in contains".into());
                }
                let item = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after contains".into());
                }
                Value::Bool(match collection {
                    Value::List(xs) => xs.contains(&item),
                    Value::Text(s) => match item {
                        Value::Text(q) => s.contains(&q),
                        _ => false,
                    },
                    Value::Map(m) => match item {
                        Value::Text(k) => m.contains_key(&k),
                        _ => false,
                    },
                    _ => false,
                })
            }
            Token::Name(n) if n == "join" && *self.peek() == Token::LParen => {
                self.take();
                let values = self.parse(0)?;
                if self.take() != Token::Comma {
                    return Err("expected comma in join".into());
                }
                let separator = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after join".into());
                }
                match (values, separator) {
                    (Value::List(xs), Value::Text(sep)) => {
                        Value::Text(xs.iter().map(Value::show).collect::<Vec<_>>().join(&sep))
                    }
                    _ => return Err("join expects a list and text separator".into()),
                }
            }
            Token::Name(n) if n == "is_empty" && *self.peek() == Token::LParen => {
                self.take();
                let v = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after is_empty".into());
                }
                Value::Bool(match v {
                    Value::Text(x) => x.is_empty(),
                    Value::List(x) => x.is_empty(),
                    Value::Map(x) => x.is_empty(),
                    Value::None => true,
                    _ => false,
                })
            }
            Token::Name(n) if n == "sum" && *self.peek() == Token::LParen => {
                self.take();
                let v = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after sum".into());
                }
                match v {
                    Value::List(xs) => {
                        let mut total = 0i64;
                        for item in xs {
                            if let Value::Number(n) = item {
                                total = total.checked_add(n).ok_or("sum overflow".to_string())?;
                            } else {
                                return Err("sum expects a list of numbers".into());
                            }
                        }
                        Value::Number(total)
                    }
                    _ => return Err("sum expects a list".into()),
                }
            }
            Token::Name(n) if n == "reverse" && *self.peek() == Token::LParen => {
                self.take();
                let v = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after reverse".into());
                }
                match v {
                    Value::Text(x) => Value::Text(x.chars().rev().collect()),
                    Value::List(mut x) => {
                        x.reverse();
                        Value::List(x)
                    }
                    _ => return Err("reverse expects text or list".into()),
                }
            }
            Token::Name(n) if n == "sort" && *self.peek() == Token::LParen => {
                self.take();
                let v = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after sort".into());
                }
                match v {
                    Value::List(mut x) => {
                        if x.iter().all(|v| matches!(v, Value::Number(_))) {
                            x.sort_by_key(|v| if let Value::Number(n) = v { *n } else { 0 });
                        } else if x.iter().all(|v| matches!(v, Value::Text(_))) {
                            x.sort_by_key(|v| {
                                if let Value::Text(s) = v {
                                    s.clone()
                                } else {
                                    String::new()
                                }
                            });
                        } else {
                            return Err("sort expects a list of numbers or text".into());
                        }
                        Value::List(x)
                    }
                    _ => return Err("sort expects a list".into()),
                }
            }
            Token::Name(n) if n == "get" && *self.peek() == Token::LParen => {
                self.take();
                let map = self.parse(0)?;
                if self.take() != Token::Comma {
                    return Err("expected comma in get".into());
                }
                let key = self.parse(0)?;
                if self.take() != Token::Comma {
                    return Err("expected default value in get".into());
                }
                let default = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after get".into());
                }
                match (map, key) {
                    (Value::Map(m), Value::Text(k)) => m.get(&k).cloned().unwrap_or(default),
                    _ => return Err("get expects a map, text key, and default value".into()),
                }
            }
            Token::Name(n) if n == "assert" && *self.peek() == Token::LParen => {
                self.take();
                let condition = self.parse(0)?;
                let message = if *self.peek() == Token::Comma {
                    self.take();
                    self.parse(0)?
                } else {
                    Value::Text("assertion failed".into())
                };
                if self.take() != Token::RParen {
                    return Err("expected ) after assert".into());
                }
                if condition.truthy() {
                    Value::None
                } else {
                    return Err(format!(
                        "{}: expected true, got {}",
                        message.show(),
                        condition.show()
                    ));
                }
            }
            Token::Name(n) if n == "json" && *self.peek() == Token::LParen => {
                self.take();
                let v = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after json".into());
                }
                Value::Text(
                    serde_json::to_string(&value_to_json(&v)?)
                        .map_err(|e| format!("json encode failed: {e}"))?,
                )
            }
            Token::Name(n) if n == "from_json" && *self.peek() == Token::LParen => {
                self.take();
                let v = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after from_json".into());
                }
                match v {
                    Value::Text(s) => json_to_value(
                        serde_json::from_str(&s).map_err(|e| format!("from_json failed: {e}"))?,
                    )?,
                    _ => return Err("from_json expects text".into()),
                }
            }
            Token::Name(n) if n == "from_json_typed" && *self.peek() == Token::LParen => {
                self.take();
                let source = self.parse(0)?;
                if self.take() != Token::Comma {
                    return Err("expected comma in from_json_typed".into());
                }
                let expected = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after from_json_typed".into());
                }
                let (Value::Text(source), Value::Text(expected)) = (source, expected) else {
                    return Err("from_json_typed expects text and type name".into());
                };
                let value = json_to_value(
                    serde_json::from_str(&source)
                        .map_err(|error| format!("from_json_typed failed: {error}"))?,
                )?;
                let actual = value_type_name(&value);
                if actual != expected {
                    return Err(format!(
                        "from_json_typed failed: expected {expected}, got {actual}"
                    ));
                }
                value
            }
            Token::Name(n) if n == "char_at" && *self.peek() == Token::LParen => {
                self.take();
                let value = self.parse(0)?;
                if self.take() != Token::Comma {
                    return Err("expected comma in char_at".into());
                }
                let index = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after char_at".into());
                }
                let (Value::Text(value), Value::Number(index)) = (value, index) else {
                    return Err("char_at expects text and non-negative index".into());
                };
                let index = usize::try_from(index)
                    .map_err(|_| "char_at expects a non-negative index".to_string())?;
                value
                    .chars()
                    .nth(index)
                    .map(|character| Value::Text(character.to_string()))
                    .ok_or_else(|| "char_at index out of range".to_string())?
            }
            Token::Name(n) if n == "substring" && *self.peek() == Token::LParen => {
                self.take();
                let value = self.parse(0)?;
                if self.take() != Token::Comma {
                    return Err("expected first index in substring".into());
                }
                let start = self.parse(0)?;
                if self.take() != Token::Comma {
                    return Err("expected second index in substring".into());
                }
                let end = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after substring".into());
                }
                let (Value::Text(value), Value::Number(start), Value::Number(end)) =
                    (value, start, end)
                else {
                    return Err("substring expects text and non-negative start/end indices".into());
                };
                let start = usize::try_from(start)
                    .map_err(|_| "substring expects non-negative indices".to_string())?;
                let end = usize::try_from(end)
                    .map_err(|_| "substring expects non-negative indices".to_string())?;
                if start > end {
                    return Err("substring start must not exceed end".into());
                }
                Value::Text(value.chars().skip(start).take(end - start).collect())
            }
            Token::Name(n) if n == "codepoints" && *self.peek() == Token::LParen => {
                self.take();
                let value = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after codepoints".into());
                }
                let Value::Text(value) = value else {
                    return Err("codepoints expects text".into());
                };
                Value::List(collect_bounded_values(
                    value
                        .chars()
                        .map(|character| Value::Number(i64::from(u32::from(character)))),
                    "codepoints",
                )?)
            }
            Token::Name(n) if n == "new" && *self.peek() == Token::LParen => {
                self.take();
                let class = self.parse(0)?;
                let mut ctor_args = Vec::new();
                let mut fields = HashMap::new();
                while *self.peek() == Token::Comma {
                    self.take();
                    let value = self.parse(0)?;
                    if ctor_args.is_empty() {
                        if let Value::Map(m) = value {
                            fields = m;
                            continue;
                        }
                    }
                    ctor_args.push(value);
                }
                if self.take() != Token::RParen {
                    return Err("expected ) after new".into());
                }
                match class {
                    Value::Text(class_name) => {
                        if !self.funcs.contains_key(&format!("{class_name}.__class__")) {
                            return Err(format!("unknown class: {class_name}"));
                        }
                        let explicit_fields = fields;
                        self.context
                            .state_mut()
                            .memory_budget_mut()
                            .reserve_object(class_name.len(), explicit_fields.len())?;
                        let object = Value::object_with_store(
                            class_name.clone(),
                            Some(self.context.state().object_store().clone()),
                        );
                        initialize_object_fields(
                            &class_name,
                            &object,
                            self.vars,
                            None,
                            self.funcs,
                            self.context,
                        )?;
                        if let Value::Object { fields, .. } = &object {
                            fields.try_borrow_mut()?.extend(explicit_fields);
                        }
                        if self
                            .funcs
                            .get(&format!("{class_name}.init"))
                            .is_some_and(|init| !constructor_delegates_to_parent(init))
                            && self
                                .funcs
                                .contains_key(&format!("{class_name}.__own_init__"))
                        {
                            if let Some(parent_meta) =
                                self.funcs.get(&format!("{class_name}.__parent__"))
                            {
                                if let Some(parent_name) = parent_meta.body.first() {
                                    if let Some(parent_init) =
                                        self.funcs.get(&format!("{parent_name}.init")).cloned()
                                    {
                                        check_method_visibility(
                                            &parent_init,
                                            parent_name,
                                            self.vars,
                                            self.funcs,
                                        )?;
                                        call_method_with_context(
                                            &parent_init,
                                            ctor_args.clone(),
                                            object.clone(),
                                            self.funcs,
                                            self.context,
                                        )?;
                                    }
                                }
                            }
                        }
                        if let Some(init) = self.funcs.get(&format!("{class_name}.init")).cloned() {
                            check_method_visibility(&init, &class_name, self.vars, self.funcs)?;
                            call_method_with_context(
                                &init,
                                ctor_args,
                                object.clone(),
                                self.funcs,
                                self.context,
                            )?;
                        }
                        object
                    }
                    _ => return Err("new expects a text class name".into()),
                }
            }
            Token::Name(n) if n == "range" && *self.peek() == Token::LParen => {
                self.take();
                let first = self.parse(0)?;
                let (start, end) = if *self.peek() == Token::Comma {
                    self.take();
                    (first, self.parse(0)?)
                } else {
                    (Value::Number(0), first)
                };
                if self.take() != Token::RParen {
                    return Err("expected ) after range".into());
                }
                match (start, end) {
                    (Value::Number(a), Value::Number(b)) if a <= b => {
                        Value::List(bounded_range_values(a, b)?)
                    }
                    _ => return Err("range expects numeric bounds".into()),
                }
            }
            Token::Name(n) if n == "read_text" && *self.peek() == Token::LParen => {
                self.take();
                let path = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after read_text".into());
                }
                match path {
                    Value::Text(p) => Value::Text(read_limited_text(
                        &evaluator::confined_path(
                            Path::new(&p),
                            "read_text",
                            Some(&*self.context),
                        )?,
                        "read_text",
                    )?),
                    _ => return Err("read_text expects a text path".into()),
                }
            }
            Token::Name(n) if n == "write_text" && *self.peek() == Token::LParen => {
                self.take();
                let path = self.parse(0)?;
                if self.take() != Token::Comma {
                    return Err("expected comma in write_text".into());
                }
                let content = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after write_text".into());
                }
                match (path, content) {
                    (Value::Text(p), Value::Text(c)) => {
                        write_limited_text(
                            &evaluator::confined_path(
                                Path::new(&p),
                                "write_text",
                                Some(&*self.context),
                            )?,
                            &c,
                            "write_text",
                        )?;
                        Value::None
                    }
                    _ => return Err("write_text expects text path and content".into()),
                }
            }
            Token::Name(n) if n == "read_lines" && *self.peek() == Token::LParen => {
                self.take();
                let path = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after read_lines".into());
                }
                match path {
                    Value::Text(p) => Value::List(collect_bounded_values(
                        read_limited_text(
                            &evaluator::confined_path(
                                Path::new(&p),
                                "read_lines",
                                Some(&*self.context),
                            )?,
                            "read_lines",
                        )?
                        .lines()
                        .map(|line| Value::Text(line.to_string())),
                        "read_lines",
                    )?),
                    _ => return Err("read_lines expects a text path".into()),
                }
            }
            Token::Name(n) if n == "write_lines" && *self.peek() == Token::LParen => {
                self.take();
                let path = self.parse(0)?;
                if self.take() != Token::Comma {
                    return Err("expected comma in write_lines".into());
                }
                let lines = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after write_lines".into());
                }
                match (path, lines) {
                    (Value::Text(p), Value::List(xs)) => {
                        let mut out = String::new();
                        for (i, v) in xs.iter().enumerate() {
                            let Value::Text(s) = v else {
                                return Err("write_lines expects a list of text".into());
                            };
                            let next_len = out
                                .len()
                                .checked_add(usize::from(i > 0))
                                .and_then(|length| length.checked_add(s.len()))
                                .ok_or_else(|| {
                                    "write_lines failed: content length overflow".to_string()
                                })?;
                            if next_len > MAX_FILE_BYTES as usize {
                                return Err(format!(
                                    "write_lines failed: content exceeds the {MAX_FILE_BYTES} byte limit"
                                ));
                            }
                            if i > 0 {
                                out.push('\n');
                            }
                            out.push_str(s);
                        }
                        write_limited_text(
                            &evaluator::confined_path(
                                Path::new(&p),
                                "write_lines",
                                Some(&*self.context),
                            )?,
                            &out,
                            "write_lines",
                        )?;
                        Value::None
                    }
                    _ => return Err("write_lines expects a text path and list".into()),
                }
            }
            Token::Name(n) if n == "ok" && *self.peek() == Token::LParen => {
                self.take();
                let value = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after ok".into());
                }
                Value::ResultOk(Box::new(value))
            }
            Token::Name(n) if n == "err" && *self.peek() == Token::LParen => {
                self.take();
                let value = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after err".into());
                }
                Value::ResultErr(Box::new(value))
            }
            Token::Name(n) if n == "some" && *self.peek() == Token::LParen => {
                self.take();
                let value = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after some".into());
                }
                Value::OptionSome(Box::new(value))
            }
            Token::Name(n) if n == "option_none" && *self.peek() == Token::LParen => {
                self.take();
                if self.take() != Token::RParen {
                    return Err("expected ) after option_none".into());
                }
                Value::OptionNone
            }
            Token::Name(n) if n == "is_ok" && *self.peek() == Token::LParen => {
                self.take();
                let value = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after is_ok".into());
                }
                Value::Bool(matches!(value, Value::ResultOk(_)))
            }
            Token::Name(n) if n == "is_err" && *self.peek() == Token::LParen => {
                self.take();
                let value = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after is_err".into());
                }
                Value::Bool(matches!(value, Value::ResultErr(_)))
            }
            Token::Name(n) if n == "is_some" && *self.peek() == Token::LParen => {
                self.take();
                let value = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after is_some".into());
                }
                Value::Bool(matches!(value, Value::OptionSome(_)))
            }
            Token::Name(n) if n == "is_option_none" && *self.peek() == Token::LParen => {
                self.take();
                let value = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after is_option_none".into());
                }
                Value::Bool(matches!(value, Value::OptionNone))
            }
            Token::Name(n) if n == "unwrap" && *self.peek() == Token::LParen => {
                self.take();
                let value = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after unwrap".into());
                }
                match value {
                    Value::ResultOk(x) | Value::OptionSome(x) => *x,
                    Value::ResultErr(x) => return Err(format!("unwrap failed: {}", x.show())),
                    Value::OptionNone => return Err("unwrap failed: option is none".into()),
                    _ => return Err("unwrap expects a result or option".into()),
                }
            }
            Token::Name(n) if n == "unwrap_or" && *self.peek() == Token::LParen => {
                self.take();
                let value = self.parse(0)?;
                if self.take() != Token::Comma {
                    return Err("expected comma in unwrap_or".into());
                }
                let fallback = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected ) after unwrap_or".into());
                }
                match value {
                    Value::ResultOk(x) | Value::OptionSome(x) => *x,
                    Value::ResultErr(_) | Value::OptionNone => fallback,
                    _ => return Err("unwrap_or expects a result or option".into()),
                }
            }
            Token::Name(n) if *self.peek() == Token::LParen => {
                self.take();
                let mut args = Vec::new();
                if *self.peek() != Token::RParen {
                    loop {
                        args.push(self.parse(0)?);
                        if *self.peek() == Token::RParen {
                            break;
                        }
                        if self.take() != Token::Comma {
                            return Err("expected comma in call".into());
                        }
                    }
                }
                self.take();
                if let Some(value) =
                    direct_builtin_with_context(&n, args.clone(), Some(&mut *self.context))?
                {
                    value
                } else if let Some(value) = evaluator::direct_external_builtin_with_context(
                    &n,
                    &args,
                    Some(&mut *self.context),
                )? {
                    value
                } else if let Some(Value::Callable(function)) = self.vars.get(&n) {
                    call_function_with_context(function, args, self.funcs, self.context)?
                } else {
                    let f = self
                        .funcs
                        .get(&n)
                        .ok_or(format!("undefined function: {n}"))?
                        .clone();
                    call_function_with_context(&f, args, self.funcs, self.context)?
                }
            }
            Token::Name(n) => self
                .vars
                .get(&n)
                .cloned()
                .or_else(|| {
                    self.funcs
                        .get(&n)
                        .map(|function| Value::Callable(function.clone()))
                })
                .ok_or(format!("undefined variable: {n}"))?,
            Token::LParen => {
                let v = self.parse(0)?;
                if self.take() != Token::RParen {
                    return Err("expected )".into());
                }
                v
            }
            Token::LBracket => {
                let mut x = Vec::new();
                if *self.peek() != Token::RBracket {
                    loop {
                        x.push(self.parse(0)?);
                        if *self.peek() == Token::RBracket {
                            break;
                        }
                        if self.take() != Token::Comma {
                            return Err("expected comma".into());
                        }
                    }
                }
                self.take();
                Value::List(x)
            }
            Token::LBrace => {
                let mut m = HashMap::new();
                if *self.peek() != Token::RBrace {
                    loop {
                        let k = match self.take() {
                            Token::Text(s) | Token::Name(s) => s,
                            _ => return Err("map key must be text or name".into()),
                        };
                        if self.take() != Token::Colon {
                            return Err("expected : in map".into());
                        }
                        m.insert(k, self.parse(0)?);
                        if *self.peek() == Token::RBrace {
                            break;
                        }
                        if self.take() != Token::Comma {
                            return Err("expected comma in map".into());
                        }
                    }
                }
                self.take();
                Value::Map(m)
            }
            x => return Err(format!("unexpected token: {x:?}")),
        };
        loop {
            if *self.peek() == Token::Dot {
                self.take();
                let member = match self.take() {
                    Token::Name(name) => name,
                    _ => return Err("expected a property or method name after .".into()),
                };
                if *self.peek() == Token::LParen {
                    self.take();
                    let args = self.call_args()?;
                    let (dispatch_class, receiver) = match &left {
                        Value::Object { class_name, .. } => (class_name.clone(), left.clone()),
                        Value::Text(class_name)
                            if self.vars.contains_key("self")
                                && self.funcs.contains_key(&format!("{class_name}.__class__")) =>
                        {
                            let receiver = self
                                .vars
                                .get("self")
                                .cloned()
                                .ok_or("super calls require a method receiver".to_string())?;
                            (class_name.clone(), receiver)
                        }
                        _ => return Err("methods can only be called on objects".into()),
                    };
                    let f = self
                        .funcs
                        .get(&format!("{dispatch_class}.{member}"))
                        .ok_or(format!("undefined method: {dispatch_class}.{member}"))?
                        .clone();
                    left = call_method_with_context(&f, args, receiver, self.funcs, self.context)?;
                } else {
                    left = match left {
                        Value::Object { fields, .. } => fields
                            .try_borrow()?
                            .get(&member)
                            .cloned()
                            .ok_or(format!("property not found: {member}"))?,
                        Value::Map(m) => m
                            .get(&member)
                            .cloned()
                            .ok_or(format!("key not found: {member}"))?,
                        _ => return Err("property access expects an object or map".into()),
                    };
                }
                continue;
            }
            if *self.peek() == Token::LBracket {
                self.take();
                let idx = self.parse(0)?;
                if self.take() != Token::RBracket {
                    return Err("expected ]".into());
                }
                left = match (left, idx) {
                    (Value::List(x), Value::Number(n)) if n >= 0 => x
                        .get(n as usize)
                        .cloned()
                        .ok_or("index out of range".to_string())?,
                    (Value::Map(m), Value::Text(k)) => {
                        m.get(&k).cloned().ok_or("key not found".to_string())?
                    }
                    _ => return Err("invalid index operation".into()),
                };
                continue;
            }
            let op = self.peek().clone();
            let p = match op {
                Token::EqEq
                | Token::NotEq
                | Token::Less
                | Token::Greater
                | Token::LessEq
                | Token::GreaterEq
                | Token::And
                | Token::Or => 1,
                Token::Plus | Token::Minus => 2,
                Token::Star | Token::Slash | Token::Percent => 3,
                _ => 0,
            };
            if p == 0 || p < min {
                break;
            }
            self.take();
            left = operate(left, op, self.parse(p + 1)?)?;
        }
        Ok(left)
    }
}
fn run(source: &str, base: &Path) -> Result<(), String> {
    run_inner(source, base, None)
}

/// Like `run`, but captures `say` output instead of writing it to stdout,
/// returning the output emitted before any error alongside the result.
/// Used by `zepa test --json` so stdout stays exactly one JSON value.
#[cfg(feature = "host")]
pub(crate) fn run_captured(source: &str, base: &Path) -> (String, Result<(), String>) {
    let sink = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let result = run_inner(source, base, Some(sink.clone()));
    let output = sink.borrow().clone();
    (output, result)
}

fn run_inner(
    source: &str,
    base: &Path,
    sink: Option<std::rc::Rc<std::cell::RefCell<String>>>,
) -> Result<(), String> {
    let mut context = ExecutionContext::new();
    context.reset_for_run();
    if let Some(sink) = sink {
        context.state_mut().set_output_sink(sink);
    }
    let mut vars = HashMap::new();
    vars.insert("__zepa_module".into(), Value::Text("__main__".into()));
    let mut funcs = HashMap::new();
    validate_source_layout(source)?;
    let program = ast::parse_program(source).map_err(|error| format!("syntax error: {error}"))?;
    match execute_ast_program_with_context(&program, &mut vars, &mut funcs, &mut context, base)? {
        Flow::Continue => Ok(()),
        // parse_program already rejects a literal top-level `return`;
        // this also covers a propagated Result/Option (`expr?`) at
        // module top level instead of silently exiting 0.
        Flow::Return(_) => Err("return is not allowed at module top level".into()),
        Flow::Break | Flow::LoopContinue => Err("break/continue must be inside a loop".into()),
        Flow::Raise(value) => Err(format!("raised error: {}", value.show())),
    }
}

/// Run Zepa source in-process and capture `say` output.
/// This is the embedding entry point used by the WASM playground:
/// host capabilities (filesystem, network, process, environment) are
/// capability-blocked in the non-host build, and the normal memory /
/// output / depth budgets still apply. Returns captured output on
/// success; on error returns the error message (output emitted before
/// the error is lost — callers that need it should use a sink).
pub fn run_source(source: &str) -> Result<String, String> {
    let (output, error) = run_source_captured(source);
    match error {
        None => Ok(output),
        Some(message) => Err(message),
    }
}

/// Like `run_source`, but always returns the output captured before any
/// error alongside the optional error message.
pub fn run_source_captured(source: &str) -> (String, Option<String>) {
    let sink = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let mut context = ExecutionContext::new();
    context.state_mut().set_output_sink(sink.clone());
    let mut vars = HashMap::new();
    vars.insert("__zepa_module".into(), Value::Text("__main__".into()));
    let mut funcs = HashMap::new();
    let result = (|| -> Result<(), String> {
        validate_source_layout(source)?;
        let program =
            ast::parse_program(source).map_err(|error| format!("syntax error: {error}"))?;
        match execute_ast_program_with_context(
            &program,
            &mut vars,
            &mut funcs,
            &mut context,
            Path::new("."),
        )? {
            Flow::Continue => Ok(()),
            Flow::Return(_) => Err("return is not allowed at module top level".into()),
            Flow::Break | Flow::LoopContinue => Err("break/continue must be inside a loop".into()),
            Flow::Raise(value) => Err(format!("raised error: {}", value.show())),
        }
    })();
    let output = sink.borrow().clone();
    (output, result.err())
}

#[cfg(test)]
mod run_source_tests {
    use super::run_source;

    #[test]
    fn while_else_runs_on_condition_false_and_skips_on_break() {
        // Owned parser + seed lowering semantics (LANG-021): the
        // else block runs when the condition goes false, and
        // `break` jumps past it.
        let output = run_source(
            "let count = 0\nwhile count < 3:\n    count = count + 1\nelse:\n    say \"done\"\nsay count\n",
        )
        .expect("while/else must run");
        assert_eq!(output, "done\n3\n");
        let output = run_source(
            "let count = 0\nwhile count < 3:\n    count = count + 1\n    break\nelse:\n    say \"done\"\nsay count\n",
        )
        .expect("while/else with break must run");
        assert_eq!(output, "1\n");
        // Initially-false condition still runs else; return inside
        // else exits the function.
        let output = run_source(
            "fn probe() -> text:\n    while false:\n        say \"body\"\n    else:\n        return \"else\"\n    return \"after\"\nsay probe()\n",
        )
        .expect("while/else return must run");
        assert_eq!(output, "else\n");
        // `break` in a nested while/else targets the enclosing loop.
        let output = run_source(
            "let outer = 0\nwhile outer < 3:\n    outer = outer + 1\n    while false:\n        say \"inner\"\n    else:\n        break\n    say \"unreachable\"\nsay outer\n",
        )
        .expect("nested while/else break must run");
        assert_eq!(output, "1\n");
    }

    #[test]
    fn explicit_generic_call_runs_like_plain_call() {
        // Owned-parser parity (type_args): the Rust reference
        // previously parsed `identity<number>(42)` as comparisons.
        let output = run_source(
            "fn identity<T>(value: T) -> T:\n    return value\nsay identity<number>(42)\nsay identity<text>(\"hi\")\n",
        )
        .expect("explicit generic call must run");
        assert_eq!(output, "42\nhi\n");
    }

    #[test]
    fn captures_say_output() {
        assert_eq!(
            super::run_source("say \"hi\"\nsay 1 + 2").unwrap(),
            "hi\n3\n"
        );
    }

    #[test]
    fn error_keeps_prior_output() {
        let (output, error) = super::run_source_captured("say \"a\"\nsay missing_name");
        assert_eq!(output, "a\n");
        assert!(error.is_some());
    }

    #[cfg(not(feature = "host"))]
    #[test]
    fn host_capabilities_fail_closed() {
        for source in [
            "say env(\"HOME\")",
            "let x = read_text(\"a.txt\")",
            "say now()",
            "sleep(1)",
        ] {
            let (_, error) = super::run_source_captured(source);
            assert!(error.is_some(), "expected fail-closed for {source}");
        }
    }
}

fn format_source(source: &str) -> String {
    let mut out = String::new();
    for line in source.lines() {
        let normalized = line.replace('\t', "    ").trim_end().to_string();
        out.push_str(&normalized);
        out.push('\n');
    }
    out
}
#[cfg(test)]
mod stdlib_catalog_tests {
    use super::stdlib_catalog::{contains, PUBLIC_BUILTINS};

    #[test]
    fn public_builtin_catalog_is_unique_and_domain_grouped() {
        for (index, builtin) in PUBLIC_BUILTINS.iter().enumerate() {
            assert!(!builtin.name.is_empty());
            assert!(!builtin.domain.is_empty());
            assert!(!PUBLIC_BUILTINS[index + 1..]
                .iter()
                .any(|other| other.name == builtin.name));
            assert!(contains(builtin.name));
        }
    }
}

fn manifest_value(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') || !line.starts_with(key) {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            if k.trim() == key {
                return Some(v.trim().trim_matches('"').to_string());
            }
        }
    }
    None
}
pub(crate) fn parse_static_function_header(
    rest: &str,
) -> Result<
    (
        String,
        Vec<String>,
        Vec<Option<String>>,
        Vec<Param>,
        Option<String>,
    ),
    String,
> {
    let head = rest.trim_end_matches(':').trim();
    let (raw_name, args) = head
        .split_once('(')
        .ok_or("function signature requires parentheses".to_string())?;
    let (name, type_params, type_defaults) =
        parse_function_name_type_parameters_and_defaults(raw_name)?;
    let (params, return_annotation) = parse_signature(args)?;
    Ok((name, type_params, type_defaults, params, return_annotation))
}

/// Rest of a function/method header after its keyword prefixes, or
/// `None` when the line declares no function. Mirrors the AST
/// parser's accepted prefixes (`export`, visibility, `async`) so
/// generic methods and exported/async functions are visible to the
/// static checker instead of only plain `fn`/`def` declarations.
fn static_function_header_rest(trimmed: &str) -> Option<&str> {
    let header = trimmed.strip_prefix("export ").unwrap_or(trimmed);
    for prefix in [
        "public async fn ",
        "private async fn ",
        "protected async fn ",
        "async fn ",
        "public fn ",
        "private fn ",
        "protected fn ",
        "fn ",
        "def ",
    ] {
        if let Some(rest) = header.strip_prefix(prefix) {
            return Some(rest);
        }
    }
    None
}

/// Class header as the static checker sees it: `(name, parent)`.
/// Mirrors the AST forms `class Name:`, `class Name extends Base:`,
/// and `class Name(Base):` (with an optional `export` prefix).
fn static_class_header(trimmed: &str) -> Option<(String, Option<String>)> {
    let header = trimmed.strip_prefix("export ").unwrap_or(trimmed);
    let declaration = header
        .strip_prefix("class ")?
        .trim()
        .strip_suffix(':')?
        .trim();
    let (name, parent) = if let Some((name, parent)) = declaration.split_once(" extends ") {
        (name.trim(), Some(parent.trim()))
    } else if let Some(open) = declaration.find('(') {
        let close = declaration.rfind(')')?;
        if close <= open || !declaration[close + 1..].trim().is_empty() {
            return None;
        }
        (
            declaration[..open].trim(),
            Some(declaration[open + 1..close].trim()),
        )
    } else {
        (declaration, None)
    };
    let valid = |value: &str| {
        !value.is_empty()
            && value.chars().enumerate().all(|(index, ch)| {
                ch == '_' || ch.is_ascii_alphanumeric() && (index > 0 || ch.is_ascii_alphabetic())
            })
    };
    valid(name).then(|| {
        (
            name.to_string(),
            parent.filter(|value| valid(value)).map(str::to_string),
        )
    })
}

/// A direct class-body field declaration: `(name, annotation,
/// initializer)`. Accepts `[visibility] [let] name [: type] [= expr]`
/// and the bare `name = expr` form; anything else is not a field.
fn static_field_declaration(trimmed: &str) -> Option<(String, Option<String>, Option<String>)> {
    let mut rest = trimmed;
    for prefix in ["public ", "private ", "protected "] {
        if let Some(stripped) = rest.strip_prefix(prefix) {
            rest = stripped;
            break;
        }
    }
    let rest = rest.strip_prefix("let ").unwrap_or(rest);
    let (left, initializer) = match rest.split_once('=') {
        Some((left, right)) if !right.starts_with('=') => {
            (left.trim(), Some(right.trim().to_string()))
        }
        _ => (rest.trim(), None),
    };
    let (name, annotation) = match left.split_once(':') {
        Some((name, annotation)) => (name.trim(), Some(annotation.trim().to_string())),
        None => (left, None),
    };
    let valid = !name.is_empty()
        && name.chars().enumerate().all(|(index, ch)| {
            ch == '_' || ch.is_ascii_alphanumeric() && (index > 0 || ch.is_ascii_alphabetic())
        });
    // A bare name with neither annotation nor initializer is a
    // statement (e.g. `pass`-like or a name expression), not a field.
    (valid && (annotation.is_some() || initializer.is_some())).then(|| {
        (
            name.to_string(),
            annotation.filter(|value| !value.is_empty()),
            initializer.filter(|value| !value.is_empty()),
        )
    })
}

fn static_signatures_equal(left: &StaticSignature, right: &StaticSignature) -> bool {
    left.type_params == right.type_params
        && left.type_defaults == right.type_defaults
        && left.return_annotation == right.return_annotation
        && left.params.len() == right.params.len()
        && left.params.iter().zip(&right.params).all(|(a, b)| {
            a.name == b.name
                && a.annotation == b.annotation
                && a.default.is_some() == b.default.is_some()
        })
}

/// Collect function/method/field signatures for the static checker.
///
/// Methods and fields are stored class-qualified (`Class::method`,
/// `Class::field#field`, plus `Class::@parent` for inheritance
/// lookup) so a receiver whose class is known (`let p =
/// new("Point")`, or `self` inside a method) resolves against its
/// own class. The legacy name-only key is kept only when it is
/// unambiguous: one distinct signature for the name, or a top-level
/// function shadowing same-named methods for plain calls. Two
/// classes declaring different same-named methods no longer
/// silently overwrite each other (last-one-wins), which used to
/// validate a call against the wrong class and reject valid code.
fn collect_static_signatures(
    source: &str,
    imported: &HashMap<String, StaticSignature>,
) -> Result<HashMap<String, StaticSignature>, (usize, String)> {
    // (owning class, name, signature); `None` class = top-level.
    let mut entries: Vec<(Option<String>, String, StaticSignature)> = imported
        .iter()
        .map(|(name, signature)| (None, name.clone(), signature.clone()))
        .collect();
    let mut fields: Vec<(String, String, Option<String>, Option<String>)> = Vec::new();
    let mut classes: Vec<(usize, String, Option<String>)> = Vec::new();
    let mut functions: Vec<usize> = Vec::new();
    for (line_index, line) in source.lines().enumerate() {
        let line = code_before_comment(line);
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let indent = line.chars().take_while(|ch| *ch == ' ').count();
        while classes
            .last()
            .is_some_and(|(class_indent, ..)| indent <= *class_indent)
        {
            classes.pop();
        }
        while functions
            .last()
            .is_some_and(|fn_indent| indent <= *fn_indent)
        {
            functions.pop();
        }
        if let Some((name, parent)) = static_class_header(trimmed) {
            classes.push((indent, name, parent));
            continue;
        }
        if let Some(rest) = static_function_header_rest(trimmed) {
            let (name, type_params, type_defaults, params, return_annotation) =
                parse_static_function_header(rest).map_err(|error| (line_index + 1, error))?;
            let owner = classes.last().map(|(_, class, _)| class.clone());
            entries.push((
                owner,
                name,
                StaticSignature {
                    params,
                    type_params,
                    type_defaults,
                    return_annotation,
                },
            ));
            functions.push(indent);
            continue;
        }
        // Direct class-body field: inside a class, not inside a
        // method body.
        if functions.is_empty() {
            if let Some((_, class, _)) = classes.last() {
                if let Some((name, annotation, initializer)) = static_field_declaration(trimmed) {
                    fields.push((class.clone(), name, annotation, initializer));
                }
            }
        }
    }
    let mut signatures: HashMap<String, StaticSignature> = HashMap::new();
    for (class, name, signature) in &entries {
        if let Some(class) = class {
            signatures.insert(format!("{class}::{name}"), signature.clone());
        }
    }
    // Parent links for inherited method/field lookup.
    let mut seen_classes: Vec<String> = Vec::new();
    for line in source.lines() {
        if let Some((name, Some(parent))) = static_class_header(line.trim()) {
            if !seen_classes.contains(&name) {
                seen_classes.push(name.clone());
                signatures.insert(
                    format!("{name}::@parent"),
                    StaticSignature {
                        params: Vec::new(),
                        type_params: Vec::new(),
                        type_defaults: Vec::new(),
                        return_annotation: Some(parent),
                    },
                );
            }
        }
    }
    // Name-only keys, ambiguity-aware (see doc comment above).
    let mut names: Vec<&str> = Vec::new();
    for (_, name, _) in &entries {
        if !names.contains(&name.as_str()) {
            names.push(name);
        }
    }
    for name in names {
        let matching: Vec<&(Option<String>, String, StaticSignature)> = entries
            .iter()
            .filter(|(_, entry, _)| entry == name)
            .collect();
        let top_level: Vec<_> = matching
            .iter()
            .filter(|(owner, ..)| owner.is_none())
            .collect();
        let chosen = if matching
            .iter()
            .all(|(_, _, signature)| static_signatures_equal(signature, &matching[0].2))
        {
            Some(&matching[0].2)
        } else if top_level.len() == 1 {
            Some(&top_level[0].2)
        } else {
            None
        };
        if let Some(signature) = chosen {
            signatures.insert(name.to_string(), signature.clone());
        }
    }
    // Fields last: the initializer may call a function/method whose
    // signature was collected above.
    for (class, name, annotation, initializer) in fields {
        let kind = annotation.or_else(|| {
            initializer
                .as_deref()
                .and_then(|expr| static_expr_type(expr, &HashMap::new(), &signatures))
        });
        if let Some(kind) = kind {
            signatures.insert(
                format!("{class}::{name}#field"),
                StaticSignature {
                    params: Vec::new(),
                    type_params: Vec::new(),
                    type_defaults: Vec::new(),
                    return_annotation: Some(kind),
                },
            );
        }
    }
    Ok(signatures)
}

/// Class-qualified signature lookup with inheritance: `Point::get_x`
/// (method) or `Point::x#field` (field), walking `@parent` links.
fn qualified_static_signature<'a>(
    signatures: &'a HashMap<String, StaticSignature>,
    class: &str,
    member_key: &str,
) -> Option<&'a StaticSignature> {
    let mut current = class.to_string();
    for _ in 0..32 {
        if let Some(signature) = signatures.get(&format!("{current}::{member_key}")) {
            return Some(signature);
        }
        let parent = signatures
            .get(&format!("{current}::@parent"))
            .and_then(|signature| signature.return_annotation.clone())?;
        if parent == current {
            return None;
        }
        current = parent;
    }
    None
}

/// Byte ranges of explicit type-argument lists (`<...>` in
/// `name<...>(` / `box.id<...>(`), outermost span only, so
/// comparison/operator scans can tell them from `<`/`>`.
fn explicit_type_arg_ranges(value: &str) -> Vec<(usize, usize)> {
    let bytes = value.as_bytes();
    let mut ranges = Vec::new();
    let mut index = 0usize;
    let mut quote = None;
    while index < bytes.len() {
        let ch = bytes[index] as char;
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            index += 1;
            continue;
        }
        if ch == '"' || ch == '\'' {
            quote = Some(ch);
            index += 1;
            continue;
        }
        if ch == '<'
            && index > 0
            && (bytes[index - 1].is_ascii_alphanumeric() || bytes[index - 1] == b'_')
        {
            let mut depth = 0i32;
            let mut cursor = index;
            while cursor < bytes.len() {
                match bytes[cursor] {
                    b'<' => depth += 1,
                    b'>' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    b'(' | b')' | b'[' | b']' | b'{' | b'}' | b';' => break,
                    _ => {}
                }
                cursor += 1;
            }
            if depth == 0
                && cursor < bytes.len()
                && bytes[cursor] == b'>'
                && value[cursor + 1..].trim_start().starts_with('(')
                && split_type_args(&value[index + 1..cursor]).is_some()
            {
                ranges.push((index, cursor));
                index = cursor + 1;
                continue;
            }
        }
        index += 1;
    }
    ranges
}

/// Split an explicit generic callee (`identity<number>`,
/// `box.id<text>`) into the plain callee and its type arguments.
/// `None` type arguments means an ordinary call; a malformed
/// `<...>` tail is not a callee this checker recognizes, so the
/// whole text stays the name (and simply finds no signature),
/// mirroring the AST parser's speculative scan: only a
/// well-formed type-argument list before the call parens commits.
fn split_explicit_callee(callee: &str) -> (&str, Option<Vec<String>>) {
    let callee = callee.trim();
    let Some(open) = callee.find('<') else {
        return (callee, None);
    };
    let base = callee[..open].trim();
    if base.is_empty() || !callee.ends_with('>') || base.contains(char::is_whitespace) {
        return (callee, None);
    }
    match split_type_args(&callee[open + 1..callee.len() - 1]) {
        Some(args) => (
            base,
            Some(
                args.iter()
                    .map(|arg| arg.chars().filter(|ch| !ch.is_whitespace()).collect())
                    .collect(),
            ),
        ),
        None => (callee, None),
    }
}

/// Seed generic bindings from explicit type arguments
/// (`identity<number>(42)`): each argument must be a writable
/// annotation and pins its parameter; argument inference then has
/// to agree instead of overriding. A partial list is accepted only
/// when every remaining parameter has a default, which fills the
/// rest left-to-right (a default may reference earlier parameters,
/// already bound by then). Otherwise the arity error keeps the
/// established wording.
fn explicit_type_bindings(
    name: &str,
    type_params: &[String],
    type_defaults: &[Option<String>],
    explicit: &[String],
) -> Result<HashMap<String, String>, String> {
    let fillable = explicit.len() <= type_params.len()
        && type_params[explicit.len()..]
            .iter()
            .enumerate()
            .all(|(offset, _)| {
                type_defaults
                    .get(explicit.len() + offset)
                    .is_some_and(Option::is_some)
            });
    if !fillable {
        return Err(format!(
            "function '{name}' expects {} type arguments, got {}",
            type_params.len(),
            explicit.len()
        ));
    }
    let mut bindings = HashMap::new();
    for (parameter, actual) in type_params.iter().zip(explicit.iter()) {
        if !is_allowed_annotation(actual) {
            return Err(format!("unknown type annotation '{actual}'"));
        }
        bindings.insert(parameter.clone(), actual.clone());
    }
    fill_generic_defaults(type_params, type_defaults, &mut bindings);
    Ok(bindings)
}

/// Fill still-unbound parameters from their defaults, in declaration
/// order so a default referencing an earlier parameter sees that
/// parameter's explicit/inferred/defaulted binding. Inference and
/// explicit arguments always win: only absent bindings are filled.
fn fill_generic_defaults(
    type_params: &[String],
    type_defaults: &[Option<String>],
    bindings: &mut HashMap<String, String>,
) {
    for (parameter, default) in type_params.iter().zip(type_defaults.iter()) {
        if bindings.contains_key(parameter) {
            continue;
        }
        if let Some(default) = default {
            let references_bound = type_params.iter().all(|referenced| {
                !default
                    .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
                    .any(|token| token == referenced)
                    || bindings.contains_key(referenced)
            });
            if references_bound {
                if let Some(resolved) = substitute_generic_annotation(default, bindings, 0) {
                    bindings.insert(parameter.clone(), resolved);
                }
            }
        }
    }
}

/// Return type of a call against a known signature, substituting
/// generic type parameters from the argument types. `skip_self`
/// drops a leading `self` parameter for method calls.
fn static_call_return_type(
    signature: &StaticSignature,
    args: &[String],
    skip_self: bool,
    vars: &HashMap<String, String>,
    signatures: &HashMap<String, StaticSignature>,
    explicit: Option<&[String]>,
) -> Option<String> {
    let return_annotation = signature.return_annotation.as_deref()?;
    if signature.type_params.is_empty() {
        // Explicit type arguments on a non-generic callee are an
        // arity error at the diagnostic surface; here the call
        // simply has no trustworthy static type.
        return explicit.is_none().then(|| return_annotation.to_string());
    }
    let params = if skip_self
        && signature
            .params
            .first()
            .is_some_and(|param| param.name == "self")
    {
        &signature.params[1..]
    } else {
        &signature.params[..]
    };
    let seed = match explicit {
        Some(explicit) => explicit_type_bindings(
            "",
            &signature.type_params,
            &signature.type_defaults,
            explicit,
        )
        .ok()?,
        None => HashMap::new(),
    };
    let mut bindings =
        infer_static_call_bindings(args, params, &signature.type_params, vars, signatures, seed)?;
    fill_generic_defaults(
        &signature.type_params,
        &signature.type_defaults,
        &mut bindings,
    );
    if !signature
        .type_params
        .iter()
        .all(|parameter| bindings.contains_key(parameter))
    {
        return None;
    }
    substitute_generic_annotation(return_annotation, &bindings, 0)
}

fn validate_function_signatures(source: &str, file: &Path) -> Result<(), String> {
    for (index, line) in source.lines().enumerate() {
        let trimmed = line.trim();
        // Diagnostics point at the header itself, not column 1:
        // a method header is indented, and pinning 1:1-style
        // columns made CLI JSON/LSP disagree with the source.
        let column = line.len() - line.trim_start().len() + 1;
        if let Some(rest) = static_function_header_rest(trimmed) {
            let (name, type_params, _type_defaults, params, return_annotation) =
                parse_static_function_header(rest).map_err(|error| {
                    format!(
                        "SyntaxError at {}:{}:{column}: {error}",
                        file.display(),
                        index + 1
                    )
                })?;
            let valid_annotation =
                |annotation: &str| is_allowed_annotation_with_type_params(annotation, &type_params);
            for param in &params {
                if let Some(annotation) = &param.annotation {
                    if !valid_annotation(annotation) {
                        return Err(format!(
                            "TypeError at {}:{}:{column}: unknown type annotation '{}'",
                            file.display(),
                            index + 1,
                            annotation
                        ));
                    }
                }
            }
            if let Some(annotation) = return_annotation {
                if !valid_annotation(&annotation) {
                    return Err(format!(
                        "TypeError at {}:{}:{column}: unknown return type annotation '{}'",
                        file.display(),
                        index + 1,
                        annotation
                    ));
                }
            }
            let _ = name;
        }
    }
    Ok(())
}
fn validate_function_returns(source: &str, file: &Path) -> Result<(), String> {
    let signatures = collect_static_signatures(source, &HashMap::new())
        .map_err(|(_, error)| format!("SyntaxError at {}: {error}", file.display()))?;
    // Enclosing class per line, so `self` inside a method types as
    // its class and `self.field` / `self.method()` resolve.
    let mut class_stack: Vec<(usize, String)> = Vec::new();
    // Scope stack so a nested function (closure) inherits the typed
    // names it captures from enclosing functions instead of typing
    // captured parameters as `any`.
    let mut active: Vec<(usize, String, Option<String>, HashMap<String, String>)> = Vec::new();
    for (line_index, line) in source.lines().enumerate() {
        let trimmed = line.trim();
        let indent = line
            .chars()
            .take_while(|character| *character == ' ')
            .count();
        if !trimmed.is_empty() {
            while active
                .last()
                .is_some_and(|(function_indent, ..)| indent <= *function_indent)
            {
                active.pop();
            }
            while class_stack
                .last()
                .is_some_and(|(class_indent, _)| indent <= *class_indent)
            {
                class_stack.pop();
            }
        }
        if let Some((class_name, _)) = static_class_header(trimmed) {
            class_stack.push((indent, class_name));
            continue;
        }
        if let Some(rest) = static_function_header_rest(trimmed) {
            let (name, _type_params, _type_defaults, params, return_annotation) =
                parse_static_function_header(rest).map_err(|error| {
                    format!(
                        "SyntaxError at {}:{}: {error}",
                        file.display(),
                        line_index + 1
                    )
                })?;
            let mut vars = active
                .last()
                .map(|(.., enclosing)| enclosing.clone())
                .unwrap_or_default();
            for param in &params {
                if let Some(annotation) = &param.annotation {
                    vars.insert(param.name.clone(), annotation.clone());
                } else {
                    vars.remove(&param.name);
                }
            }
            if let Some((_, class_name)) = class_stack.last() {
                vars.insert("self".to_string(), class_name.clone());
            }
            active.push((indent, name, return_annotation, vars));
            continue;
        }
        let Some((_, function_name, return_annotation, vars)) = active.last_mut() else {
            continue;
        };
        if let Some(rest) = trimmed.strip_prefix("let ") {
            if let Some((left, right)) = rest.split_once('=') {
                let (name, annotation) = left
                    .trim()
                    .split_once(':')
                    .map(|(n, ty)| (n.trim(), Some(ty.trim())))
                    .unwrap_or((left.trim(), None));
                let kind = annotation
                    .map(str::to_string)
                    .or_else(|| static_expr_type(right, vars, &signatures));
                if let Some(kind) = kind {
                    vars.insert(name.to_string(), kind);
                }
            }
            continue;
        }
        let Some(return_value) = trimmed.strip_prefix("return") else {
            continue;
        };
        let Some(expected) = return_annotation.as_deref() else {
            continue;
        };
        let expression = return_value.trim();
        let actual = if expression.is_empty() {
            "none".to_string()
        } else {
            static_expr_type(expression, vars, &signatures).unwrap_or_else(|| "any".into())
        };
        if !annotation_matches_expression(expected, &actual, expression) {
            return Err(format!(
                "TypeError at {}:{}: return from '{}' expects {}, got {}",
                file.display(),
                line_index + 1,
                function_name,
                expected,
                actual
            ));
        }
    }
    Ok(())
}
fn split_static_conditional(value: &str) -> Option<(&str, &str, &str)> {
    let rest = value.strip_prefix("if ")?;
    let then_index = rest.find(" then ")?;
    let after_then = &rest[then_index + 6..];
    let else_index = after_then.rfind(" else ")?;
    let condition = rest[..then_index].trim();
    let then_branch = after_then[..else_index].trim();
    let else_branch = after_then[else_index + 6..].trim();
    (!condition.is_empty() && !then_branch.is_empty() && !else_branch.is_empty()).then_some((
        condition,
        then_branch,
        else_branch,
    ))
}

/// Last top-level (depth 0, outside strings) occurrence of any of
/// `operators` in `value`, as `(byte_index, operator)`. Word
/// operators (`and`/`or`) need surrounding whitespace; `+`/`-` only
/// count as binary when the previous non-space character can end an
/// operand, so `-x`, `a - -b`, and `f(-1)` do not split on a unary
/// minus. Longest operators win at a position (`<=` over `<`).
fn find_top_level_operator<'a>(value: &str, operators: &[&'a str]) -> Option<(usize, &'a str)> {
    let bytes = value.as_bytes();
    let mut depth = 0i32;
    let mut quote = None;
    let mut found = None;
    let mut index = 0usize;
    while index < bytes.len() {
        let ch = bytes[index] as char;
        if let Some(q) = quote {
            if ch == q && (index == 0 || bytes[index - 1] != b'\\') {
                quote = None;
            }
            index += 1;
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ if depth == 0 => {
                for operator in operators {
                    if !value.is_char_boundary(index) || !value[index..].starts_with(operator) {
                        continue;
                    }
                    let word = operator.chars().all(|c| c.is_ascii_alphabetic());
                    if word {
                        let before_ok = index == 0
                            || !(bytes[index - 1] as char).is_ascii_alphanumeric()
                                && bytes[index - 1] != b'_';
                        let after = index + operator.len();
                        let after_ok = after >= bytes.len()
                            || !(bytes[after] as char).is_ascii_alphanumeric()
                                && bytes[after] != b'_';
                        if !before_ok || !after_ok || index == 0 {
                            continue;
                        }
                    }
                    if *operator == "+" || *operator == "-" {
                        // Backward byte scan only: trim_end().chars().last()
                        // walks the whole prefix per operator, making a
                        // flat 2000-term chain O(n^2) per recursion level
                        // (parser fuzz timeout). Non-ASCII prev byte is
                        // never an operand-ending ASCII char.
                        let prev = value[..index]
                            .bytes()
                            .rev()
                            .find(|byte| !byte.is_ascii_whitespace())
                            .map(char::from);
                        let binary = prev.is_some_and(|c| {
                            c.is_ascii_alphanumeric()
                                || matches!(c, '_' | ')' | ']' | '}' | '"' | '\'' | '?')
                        });
                        if !binary {
                            continue;
                        }
                    }
                    // Do not split `==`/`<=`/`>=`/`!=` on their
                    // single-character prefixes at the same spot.
                    if operator.len() == 1
                        && matches!(*operator, "<" | ">")
                        && value[index..].starts_with(&format!("{operator}="))
                    {
                        continue;
                    }
                    found = Some((index, *operator));
                    index += operator.len().saturating_sub(1);
                    break;
                }
            }
            _ => {}
        }
        index += 1;
    }
    found
}

/// Result type of `left operator right` for known operand types,
/// mirroring the runtime `operate`: `+` is number/text/list
/// concatenation, ordering is number/text, `-`/`*`/`/`/`%` are
/// number-only,
/// `and`/`or` are bool-only, equality accepts any pair. `None`
/// means the combination is invalid (or an operand is `any`, which
/// the caller treats as unknowable rather than invalid).
fn binary_result_type(operator: &str, left: &str, right: &str) -> Option<String> {
    match operator {
        "and" | "or" => (left == "bool" && right == "bool").then(|| "bool".to_string()),
        "==" | "!=" => Some("bool".to_string()),
        "<" | ">" | "<=" | ">=" => ((left == "number" && right == "number")
            || (left == "text" && right == "text"))
            .then(|| "bool".to_string()),
        "+" => {
            if left == "number" && right == "number" {
                Some("number".to_string())
            } else if left == "text" && right == "text" {
                Some("text".to_string())
            } else if left.starts_with("list<") && right.starts_with("list<") {
                if left == right {
                    Some(left.to_string())
                } else {
                    Some("list<any>".to_string())
                }
            } else {
                None
            }
        }
        "-" | "*" | "/" | "%" => {
            (left == "number" && right == "number").then(|| "number".to_string())
        }
        _ => None,
    }
}

const STATIC_OPERATOR_LEVELS: &[&[&str]] = &[
    &["or"],
    &["and"],
    &["==", "!=", "<=", ">=", "<", ">"],
    &["+", "-"],
    &["*", "/", "%"],
];

/// First known operand-type mismatch inside an expression, as a
/// diagnostic message (`operator '+' cannot be applied to number
/// and text`). Recurses through nested calls, collections, index
/// and member receivers, conditionals, and unary operators so a
/// mismatch buried in an argument is still reported. Unknown/`any`
/// operands never produce a diagnostic: only combinations the
/// runtime would reject with `invalid operation` are flagged.
fn static_operand_mismatch(
    raw: &str,
    vars: &HashMap<String, String>,
    signatures: &HashMap<String, StaticSignature>,
    depth: usize,
) -> Option<String> {
    if depth > 64 || raw.len() > 4096 {
        // Very long flat expressions are diagnosed by the parser
        // chain cap; static operand scan is superlinear on them.
        return None;
    }
    let value = raw.trim().trim_end_matches(':').trim();
    if value.is_empty() {
        return None;
    }
    if let Some((condition, then_branch, else_branch)) = split_static_conditional(value) {
        return static_operand_mismatch(condition, vars, signatures, depth + 1)
            .or_else(|| static_operand_mismatch(then_branch, vars, signatures, depth + 1))
            .or_else(|| static_operand_mismatch(else_branch, vars, signatures, depth + 1));
    }
    for operators in STATIC_OPERATOR_LEVELS {
        if let Some((index, operator)) = find_top_level_operator(value, operators) {
            let left = &value[..index];
            let right = &value[index + operator.len()..];
            if let Some(mismatch) = static_operand_mismatch(left, vars, signatures, depth + 1) {
                return Some(mismatch);
            }
            if let Some(mismatch) = static_operand_mismatch(right, vars, signatures, depth + 1) {
                return Some(mismatch);
            }
            let left_type = static_expr_type(left, vars, signatures)?;
            let right_type = static_expr_type(right, vars, signatures)?;
            if left_type == "any" || right_type == "any" {
                return None;
            }
            // A bare identifier type may be a generic parameter
            // (`T + T` can be valid at instantiation) or a class;
            // only flag combinations of types whose runtime
            // behaviour is fully known.
            if !is_known_operand_type(&left_type) || !is_known_operand_type(&right_type) {
                return None;
            }
            if binary_result_type(operator, &left_type, &right_type).is_none() {
                return Some(format!(
                    "operator '{operator}' cannot be applied to {left_type} and {right_type}"
                ));
            }
            return None;
        }
    }
    if let Some(rest) = value.strip_prefix('-') {
        let rest = rest.trim();
        if !rest.is_empty() && !rest.starts_with('-') {
            if let Some(mismatch) = static_operand_mismatch(rest, vars, signatures, depth + 1) {
                return Some(mismatch);
            }
            if let Some(kind) = static_expr_type(rest, vars, signatures) {
                if kind != "number" && kind != "any" {
                    return Some(format!("operator '-' cannot be applied to {kind}"));
                }
            }
            return None;
        }
    }
    if let Some(rest) = value.strip_prefix("not ") {
        if let Some(mismatch) = static_operand_mismatch(rest, vars, signatures, depth + 1) {
            return Some(mismatch);
        }
        if let Some(kind) = static_expr_type(rest, vars, signatures) {
            if kind != "bool" && kind != "any" && is_known_operand_type(&kind) {
                return Some(format!("operator 'not' cannot be applied to {kind}"));
            }
        }
        return None;
    }
    if let Some(rest) = value.strip_prefix("await ") {
        return static_operand_mismatch(rest, vars, signatures, depth + 1);
    }
    if let Some(inner) = value.strip_suffix('?') {
        return static_operand_mismatch(inner, vars, signatures, depth + 1);
    }
    // Primary forms: recurse into sub-expressions.
    if value.len() >= 2
        && value.starts_with('(')
        && value.ends_with(')')
        && matching_paren(value, 0) == Some(value.len() - 1)
    {
        return static_operand_mismatch(&value[1..value.len() - 1], vars, signatures, depth + 1);
    }
    if value.len() >= 2
        && ((value.starts_with('[') && value.ends_with(']'))
            || (value.starts_with('{') && value.ends_with('}')))
        && matching_delimiter(value, 0) == Some(value.len() - 1)
    {
        for item in split_static_args(&value[1..value.len() - 1]) {
            let item = item.trim();
            // Map entries: check key and value separately.
            let parts: Vec<&str> = if value.starts_with('{') {
                match item.split_once(':') {
                    Some((key, entry_value)) => vec![key, entry_value],
                    None => vec![item],
                }
            } else {
                vec![item]
            };
            for part in parts {
                if let Some(mismatch) = static_operand_mismatch(part, vars, signatures, depth + 1) {
                    return Some(mismatch);
                }
            }
        }
        return None;
    }
    if let Some(open) = value.find('(') {
        if let Some(close) = matching_paren(value, open) {
            if close == value.len() - 1 {
                let callee = value[..open].trim();
                if let Some((receiver, _)) = callee.rsplit_once('.') {
                    if let Some(mismatch) =
                        static_operand_mismatch(receiver, vars, signatures, depth + 1)
                    {
                        return Some(mismatch);
                    }
                }
                for arg in split_static_args(&value[open + 1..close]) {
                    let arg = split_named_static_arg(&arg)
                        .map(|(_, named_value)| named_value.to_string())
                        .unwrap_or(arg);
                    if let Some(mismatch) =
                        static_operand_mismatch(&arg, vars, signatures, depth + 1)
                    {
                        return Some(mismatch);
                    }
                }
                return None;
            }
        }
    }
    if value.ends_with(']') {
        if let Some(open) = matching_open_bracket(value) {
            return static_operand_mismatch(&value[..open], vars, signatures, depth + 1).or_else(
                || {
                    static_operand_mismatch(
                        &value[open + 1..value.len() - 1],
                        vars,
                        signatures,
                        depth + 1,
                    )
                },
            );
        }
    }
    if let Some((receiver, member)) = value.rsplit_once('.') {
        if !receiver.is_empty()
            && !member.is_empty()
            && member
                .chars()
                .all(|ch| ch == '_' || ch.is_ascii_alphanumeric())
        {
            return static_operand_mismatch(receiver, vars, signatures, depth + 1);
        }
    }
    None
}

/// Byte index of the delimiter matching the one at `open`
/// (`(`/`[`/`{`), respecting strings and nesting of all kinds.
fn matching_delimiter(value: &str, open: usize) -> Option<usize> {
    let bytes = value.as_bytes();
    let mut stack: Vec<u8> = Vec::new();
    let mut quote = None;
    let mut index = open;
    while index < bytes.len() {
        let ch = bytes[index];
        if let Some(q) = quote {
            if ch == q && bytes[index - 1] != b'\\' {
                quote = None;
            }
            index += 1;
            continue;
        }
        match ch {
            b'"' | b'\'' => quote = Some(ch),
            b'(' | b'[' | b'{' => stack.push(ch),
            b')' | b']' | b'}' => {
                let expected = match ch {
                    b')' => b'(',
                    b']' => b'[',
                    _ => b'{',
                };
                if stack.pop() != Some(expected) {
                    return None;
                }
                if stack.is_empty() {
                    return Some(index);
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

/// Byte index of the `[` whose match is the final `]` of `value`.
fn matching_open_bracket(value: &str) -> Option<usize> {
    (0..value.len())
        .filter(|index| value.as_bytes()[*index] == b'[')
        .find(|index| matching_delimiter(value, *index) == Some(value.len() - 1))
}

/// Types whose operator behaviour is fully known statically.
/// Bare identifiers (generic parameters, classes) are excluded so
/// `T + T` is never flagged.
fn is_known_operand_type(kind: &str) -> bool {
    matches!(kind, "number" | "text" | "bool" | "none" | "any")
        || ["list<", "map<", "option<", "result<", "future<"]
            .iter()
            .any(|prefix| kind.starts_with(prefix))
}

fn static_expr_type(
    raw: &str,
    vars: &HashMap<String, String>,
    signatures: &HashMap<String, StaticSignature>,
) -> Option<String> {
    static_expr_type_depth(raw, vars, signatures, 0)
}

fn static_expr_type_depth(
    raw: &str,
    vars: &HashMap<String, String>,
    signatures: &HashMap<String, StaticSignature>,
    expr_depth: usize,
) -> Option<String> {
    // Flat chains (1 + 1 + ... x2000) recurse once per term when
    // split at the last operator; cap like static_operand_mismatch
    // so check stays prompt and stack-safe (parser fuzz gate).
    if expr_depth > 64 || raw.len() > 4096 {
        return None;
    }
    let value = raw.trim();
    if let Some(inner) = value.strip_suffix('?') {
        let result_type = static_expr_type_depth(inner.trim(), vars, signatures, expr_depth + 1)?;
        return ["result<", "option<"].iter().find_map(|prefix| {
            // `result<T, E>?` unwraps to the ok payload `T`, not the
            // whole `T, E` argument list.
            result_type
                .strip_prefix(prefix)
                .and_then(|rest| rest.strip_suffix('>'))
                .and_then(split_type_args)
                .and_then(|args| args.first().map(|arg| arg.to_string()))
        });
    }
    if let Some((condition, then_branch, else_branch)) = split_static_conditional(value) {
        if static_expr_type_depth(condition, vars, signatures, expr_depth + 1).as_deref()
            != Some("bool")
        {
            return None;
        }
        let then_type = static_expr_type_depth(then_branch, vars, signatures, expr_depth + 1)?;
        let else_type = static_expr_type_depth(else_branch, vars, signatures, expr_depth + 1)?;
        return (then_type == else_type).then_some(then_type);
    }
    if let Some(open) = value.rfind('[') {
        if open > 0 && value.ends_with(']') {
            let base = value[..open].trim();
            let index = value[open + 1..value.len() - 1].trim();
            if let Some(base_type) = static_expr_type_depth(base, vars, signatures, expr_depth + 1)
            {
                let index_type = static_expr_type_depth(index, vars, signatures, expr_depth + 1);
                if base_type.starts_with("list<") {
                    if index_type.as_deref() != Some("number") {
                        return None;
                    }
                    if let Some(element) = base_type.strip_prefix("list<") {
                        return element.strip_suffix('>').map(str::to_string);
                    }
                }
                if base_type.starts_with("map<") {
                    if index_type.as_deref() != Some("text") {
                        return None;
                    }
                    // Split respecting nested `<>`: a plain
                    // `split_once(',')` truncates the value type of
                    // `map<text,map<text,number>>` to `map<text`.
                    if let Some(args) = base_type
                        .strip_prefix("map<")
                        .and_then(|rest| rest.strip_suffix('>'))
                        .and_then(split_type_args)
                    {
                        if args.len() == 2 {
                            return Some(args[1].to_string());
                        }
                    }
                }
            }
        }
    }
    if value.len() >= 2
        && value.starts_with('[')
        && value.ends_with(']')
        && matching_delimiter(value, 0) == Some(value.len() - 1)
    {
        let inner = &value[1..value.len() - 1];
        let mut item_type: Option<String> = None;
        for item in split_static_args(inner) {
            let Some(kind) = static_expr_type_depth(&item, vars, signatures, expr_depth + 1) else {
                continue;
            };
            if let Some(current) = &item_type {
                if current != &kind {
                    item_type = Some("any".into());
                    break;
                }
            } else {
                item_type = Some(kind);
            }
        }
        return Some(generic_type("list", item_type.as_deref().unwrap_or("any")));
    }
    if value.len() >= 2
        && value.starts_with('{')
        && value.ends_with('}')
        && matching_delimiter(value, 0) == Some(value.len() - 1)
    {
        let inner = &value[1..value.len() - 1];
        // Mirror list literals: every entry counts. Taking only
        // the first entry typed `{"a": 1, "b": "x"}` as
        // `map<text,number>`; a heterogeneous map is
        // `map<text,any>` and only `{}` may take a context type.
        let mut value_type: Option<String> = None;
        for entry in split_static_args(inner) {
            if let Some((_, raw_value)) = entry.split_once(':') {
                let Some(kind) =
                    static_expr_type_depth(raw_value, vars, signatures, expr_depth + 1)
                else {
                    continue;
                };
                if let Some(current) = &value_type {
                    if current != &kind {
                        value_type = Some("any".into());
                        break;
                    }
                } else {
                    value_type = Some(kind);
                }
            }
        }
        return Some(format!(
            "map<text,{}>",
            value_type.as_deref().unwrap_or("any")
        ));
    }
    if let Some(rest) = value.strip_prefix("not ") {
        return (static_expr_type_depth(rest, vars, signatures, expr_depth + 1).as_deref()
            == Some("bool"))
        .then(|| "bool".to_string());
    }
    if let Some(rest) = value.strip_prefix('-') {
        // Unary minus only: `-1`, `-x`. A binary `a - b` does not
        // start with `-`, and `--` is not a Zepa operator.
        let rest = rest.trim();
        if !rest.is_empty() && !rest.starts_with('-') {
            return (static_expr_type_depth(rest, vars, signatures, expr_depth + 1).as_deref()
                == Some("number"))
            .then(|| "number".to_string());
        }
    }
    // Top-level comparison of two known, comparable types is
    // `bool` (`return 1 < 2` previously typed as `any` and was
    // rejected). Angle brackets of an explicit generic call
    // (`identity<number>(42)`, also nested `list<number>`) are
    // type arguments, not comparisons: skipping their span lets
    // the call branch below type the call, and a real comparison
    // after it (`identity<number>(42) < 100`) still scans.
    let type_arg_ranges = explicit_type_arg_ranges(value);
    {
        let mut depth = 0i32;
        let mut quote = None;
        let bytes = value.as_bytes();
        let mut index = 0usize;
        while index < bytes.len() {
            let ch = bytes[index] as char;
            if let Some(q) = quote {
                if ch == q {
                    quote = None;
                }
                index += 1;
                continue;
            }
            if ch == '"' || ch == '\'' {
                quote = Some(ch);
                index += 1;
                continue;
            }
            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth -= 1,
                _ if depth == 0
                    && !type_arg_ranges
                        .iter()
                        .any(|(start, end)| index >= *start && index <= *end) =>
                {
                    for operator in ["==", "!=", "<=", ">=", "<", ">"] {
                        if value.is_char_boundary(index) && value[index..].starts_with(operator) {
                            let left = static_expr_type_depth(
                                &value[..index],
                                vars,
                                signatures,
                                expr_depth + 1,
                            );
                            let right = static_expr_type_depth(
                                &value[index + operator.len()..],
                                vars,
                                signatures,
                                expr_depth + 1,
                            );
                            if let (Some(left), Some(right)) = (left, right) {
                                let comparable = left == right
                                    || matches!(
                                        (left.as_str(), right.as_str()),
                                        ("number", "number") | ("text", "text")
                                    );
                                if comparable {
                                    return Some("bool".into());
                                }
                            }
                            return None;
                        }
                    }
                }
                _ => {}
            }
            index += 1;
        }
    }
    for operator in ["and", "or"] {
        let terms = split_boolean_terms(value, operator);
        if terms.len() > 1
            && terms.iter().all(|term| {
                static_expr_type_depth(term, vars, signatures, expr_depth + 1).as_deref()
                    == Some("bool")
            })
        {
            return Some("bool".into());
        }
    }
    // Top-level arithmetic before the literal shortcut below:
    // `[1] + [2]` starts with `[`, so the literal check would
    // type the whole concatenation as bare `list` and lose the
    // element type. Additive binds looser than multiplicative.
    for operators in [&["+", "-"][..], &["*", "/", "%"][..]] {
        if let Some((index, operator)) = find_top_level_operator(value, operators) {
            let left = static_expr_type_depth(&value[..index], vars, signatures, expr_depth + 1)?;
            let right = static_expr_type_depth(
                &value[index + operator.len()..],
                vars,
                signatures,
                expr_depth + 1,
            )?;
            if left == "any" || right == "any" {
                return Some("any".into());
            }
            return binary_result_type(operator, &left, &right);
        }
    }
    if let Some(kind) = static_literal_type(value) {
        return Some(kind.to_string());
    }
    if let Some(kind) = vars.get(value) {
        return Some(kind.clone());
    }
    if value.len() >= 2
        && value.starts_with('(')
        && value.ends_with(')')
        && matching_paren(value, 0) == Some(value.len() - 1)
    {
        return static_expr_type_depth(
            &value[1..value.len() - 1],
            vars,
            signatures,
            expr_depth + 1,
        );
    }
    if let Some(open) = value.find('(') {
        if value.ends_with(')') {
            let name = value[..open].trim();
            let close = matching_paren(value, open)?;
            let args = split_static_args(&value[open + 1..close]);
            if name == "ok" || name == "err" {
                let payload = args
                    .first()
                    .and_then(|arg| static_expr_type_depth(arg, vars, signatures, expr_depth + 1))
                    .unwrap_or_else(|| "any".into());
                return Some(generic_type("result", &payload));
            }
            if name == "some" {
                let payload = args
                    .first()
                    .and_then(|arg| static_expr_type_depth(arg, vars, signatures, expr_depth + 1))
                    .unwrap_or_else(|| "any".into());
                return Some(generic_type("option", &payload));
            }
            if name == "option_none" {
                return Some("option<any>".into());
            }
            if name == "new" {
                // `new("Point")` has the nominal class type, so
                // `p.x` / `p.get_x()` resolve against Point and an
                // instance reassigned from another class mismatches.
                let class = args.first()?.trim().trim_matches('"').trim_matches('\'');
                let valid = !class.is_empty()
                    && class.chars().enumerate().all(|(index, ch)| {
                        ch == '_'
                            || ch.is_ascii_alphanumeric() && (index > 0 || ch.is_ascii_alphabetic())
                    });
                if valid {
                    return Some(class.to_string());
                }
                return None;
            }
            // Explicit generic call (`identity<number>(42)`,
            // `box.id<text>("s")`): the type arguments pin the
            // substitution; without splitting them the callee
            // text found no signature and the call typed as
            // unknown, bypassing every downstream check.
            let (name, explicit) = split_explicit_callee(name);
            if let Some((receiver, method)) = name.rsplit_once('.') {
                // Method-call return inference (next-17 residual):
                // resolve against the receiver's class when known,
                // else the unambiguous name-only signature. Generic
                // methods substitute from argument types, skipping
                // the implicit `self`.
                let signature = static_expr_type_depth(receiver, vars, signatures, expr_depth + 1)
                    .and_then(|class| qualified_static_signature(signatures, &class, method))
                    .or_else(|| signatures.get(method))?;
                return static_call_return_type(
                    signature,
                    &args,
                    true,
                    vars,
                    signatures,
                    explicit.as_deref(),
                );
            }
            if let Some(signature) = signatures.get(name) {
                return static_call_return_type(
                    signature,
                    &args,
                    false,
                    vars,
                    signatures,
                    explicit.as_deref(),
                );
            }
        }
    }
    // Member access: `p.x` types from the field annotation (or
    // initializer) of the receiver's class, inherited fields
    // included; `table.a` types from the map value type. Only a
    // plain receiver chain qualifies, so `a + b.c` still reaches
    // the binary scan below and floats (`1.5`) stay literals.
    if let Some((receiver, field)) = value.rsplit_once('.') {
        let plain_receiver = !receiver.is_empty()
            && receiver
                .chars()
                .all(|ch| ch == '_' || ch == '.' || ch.is_ascii_alphanumeric());
        let plain_field = !field.is_empty()
            && field.chars().enumerate().all(|(index, ch)| {
                ch == '_' || ch.is_ascii_alphanumeric() && (index > 0 || ch.is_ascii_alphabetic())
            });
        if plain_receiver && plain_field {
            if let Some(receiver_type) =
                static_expr_type_depth(receiver, vars, signatures, expr_depth + 1)
            {
                if let Some(signature) = qualified_static_signature(
                    signatures,
                    &receiver_type,
                    &format!("{field}#field"),
                ) {
                    return signature.return_annotation.clone();
                }
                if receiver_type.starts_with("map<") {
                    if let Some(args) = receiver_type
                        .strip_prefix("map<")
                        .and_then(|rest| rest.strip_suffix('>'))
                        .and_then(split_type_args)
                    {
                        if args.len() == 2 {
                            return Some(args[1].to_string());
                        }
                    }
                }
            }
        }
    }
    let mut depth = 0i32;
    let mut quote = None;
    for (index, ch) in value.char_indices() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            quote = Some(ch);
            continue;
        }
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '+' | '-' | '*' | '/' | '%' if depth == 0 => {
                let left =
                    static_expr_type_depth(&value[..index], vars, signatures, expr_depth + 1);
                let right = static_expr_type_depth(
                    &value[index + ch.len_utf8()..],
                    vars,
                    signatures,
                    expr_depth + 1,
                );
                if ch == '+' && left.as_deref() == Some("text") && right.as_deref() == Some("text")
                {
                    return Some("text".into());
                }
                if ch == '+' {
                    if let (Some(left), Some(right)) = (&left, &right) {
                        if left.starts_with("list<") && right.starts_with("list<") {
                            // `[1] + [2]` is `list<number>`; mixed
                            // element types widen to `list<any>`,
                            // mirroring list-literal inference.
                            return Some(if left == right {
                                left.clone()
                            } else {
                                "list<any>".into()
                            });
                        }
                    }
                }
                if left.as_deref() == Some("number") && right.as_deref() == Some("number") {
                    return Some("number".into());
                }
                return None;
            }
            _ => {}
        }
    }
    None
}

fn infer_generic_substitution(
    expected: &str,
    actual: &str,
    type_params: &[String],
    bindings: &mut HashMap<String, String>,
    depth: usize,
) -> bool {
    if depth > 32 {
        return false;
    }
    let expected = expected.trim();
    let actual = actual.trim();
    if type_params.iter().any(|parameter| parameter == expected) {
        // `any` is the inference result for a value with no element
        // type yet (`option_none()` -> `option<any>`, `[]` ->
        // `list<any>`), so it binds tentatively: a later concrete
        // actual overwrites it, and it never displaces one.
        if let Some(bound) = bindings.get(expected) {
            if bound == actual || actual == "any" {
                return true;
            }
            if bound != "any" {
                return false;
            }
        }
        bindings.insert(expected.to_string(), actual.to_string());
        return true;
    }
    if expected == "any" || expected == actual {
        return true;
    }
    let (Some((expected_base, expected_inner)), Some((actual_base, actual_inner))) =
        (generic_parts(expected), generic_parts(actual))
    else {
        return false;
    };
    if expected_base != actual_base {
        return false;
    }
    let (Some(expected_args), Some(actual_args)) = (
        split_type_args(expected_inner),
        split_type_args(actual_inner),
    ) else {
        return false;
    };
    // `result<T>` and `result<T, E>` describe the same wrapper at
    // different arities; bind type parameters from the arguments both
    // forms share (an unshared parameter stays unbound and is reported
    // as an incomplete substitution by the caller).
    let arity_ok = expected_args.len() == actual_args.len()
        || (expected_base == "result" && expected_args.len() <= 2 && actual_args.len() <= 2);
    arity_ok
        && expected_args
            .iter()
            .zip(actual_args)
            .all(|(expected, actual)| {
                infer_generic_substitution(expected, actual, type_params, bindings, depth + 1)
            })
}

fn substitute_generic_annotation(
    annotation: &str,
    bindings: &HashMap<String, String>,
    depth: usize,
) -> Option<String> {
    if depth > 32 {
        return None;
    }
    let annotation = annotation.trim();
    if let Some(bound) = bindings.get(annotation) {
        return Some(bound.clone());
    }
    let Some((base, inner)) = generic_parts(annotation) else {
        return Some(annotation.to_string());
    };
    let args = split_type_args(inner)?;
    let substituted = args
        .into_iter()
        .map(|arg| substitute_generic_annotation(arg, bindings, depth + 1))
        .collect::<Option<Vec<_>>>()?;
    Some(format!("{base}<{}>", substituted.join(",")))
}

/// Split a static call argument into `(name, value)` when it is a
/// named argument (`name = value` with a top-level single `=`).
/// Comparisons (`==`, `<=`, `>=`, `!=`) and `=` inside nested
/// brackets/strings are positional expressions, not named args.
fn split_named_static_arg(arg: &str) -> Option<(&str, &str)> {
    let mut depth = 0i32;
    let mut quote = None;
    let bytes = arg.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        let ch = bytes[index] as char;
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            index += 1;
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '=' if depth == 0 => {
                let prev = if index == 0 {
                    None
                } else {
                    Some(bytes[index - 1])
                };
                let next = bytes.get(index + 1).copied();
                if matches!(prev, Some(b'=' | b'<' | b'>' | b'!')) || next == Some(b'=') {
                    return None;
                }
                let name = arg[..index].trim();
                let valid = !name.is_empty()
                    && name.chars().enumerate().all(|(i, c)| {
                        c == '_' || c.is_ascii_alphanumeric() && (i > 0 || !c.is_ascii_digit())
                    });
                return valid.then(|| (name, arg[index + 1..].trim()));
            }
            _ => {}
        }
        index += 1;
    }
    None
}

/// Map static call arguments onto parameters the way the runtime
/// binder does: positional args fill parameters in order, named
/// args fill by name (any order, defaults may be skipped), and
/// duplicate / unknown / positional-after-named / missing-required
/// are errors with the runtime's wording. Returns supplied
/// `(param, arg-expression)` pairs in parameter order.
fn map_static_call_args<'a>(
    args: &'a [String],
    params: &'a [Param],
) -> Result<Vec<(&'a Param, &'a str)>, String> {
    let mut supplied: HashMap<&str, &str> = HashMap::new();
    let mut positional_index = 0usize;
    let mut saw_named = false;
    for arg in args {
        if let Some((name, value)) = split_named_static_arg(arg) {
            saw_named = true;
            if supplied.insert(name, value).is_some() {
                return Err(format!("duplicate named argument: {name}"));
            }
        } else {
            if saw_named {
                return Err("positional argument cannot follow a named argument".into());
            }
            let Some(param) = params.get(positional_index) else {
                return Err(format!(
                    "function expects at most {} arguments",
                    params.len()
                ));
            };
            supplied.insert(param.name.as_str(), arg.trim());
            positional_index += 1;
        }
    }
    // Sorted so the reported unknown argument is deterministic,
    // matching the runtime binder.
    let mut unknown = supplied
        .keys()
        .filter(|name| !params.iter().any(|param| param.name == **name))
        .collect::<Vec<_>>();
    unknown.sort();
    if let Some(name) = unknown.first() {
        return Err(format!("unknown named argument: {name}"));
    }
    let mut mapped = Vec::new();
    for param in params {
        if let Some(value) = supplied.get(param.name.as_str()) {
            mapped.push((param, *value));
        } else if param.default.is_none() {
            return Err(format!("missing required argument: {}", param.name));
        }
    }
    Ok(mapped)
}

fn infer_static_call_bindings(
    args: &[String],
    params: &[Param],
    type_params: &[String],
    vars: &HashMap<String, String>,
    signatures: &HashMap<String, StaticSignature>,
    seed: HashMap<String, String>,
) -> Option<HashMap<String, String>> {
    let seeded = !seed.is_empty();
    let mut bindings = seed;
    // Named arguments bind by parameter name, not position, so a
    // reordered generic call still infers the same substitution.
    let mapped = map_static_call_args(args, params).ok()?;
    for (param, arg) in mapped {
        let Some(expected) = param.annotation.as_deref() else {
            continue;
        };
        let Some(actual) = static_expr_type(arg, vars, signatures) else {
            continue;
        };
        // A concrete annotation that mismatches is the call
        // validator's argument error, not a generic substitution
        // failure; only annotations mentioning a type parameter
        // participate in inference.
        let mentions_type_param = type_params.iter().any(|parameter| {
            expected
                .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
                .any(|token| token == parameter)
        });
        if !mentions_type_param {
            continue;
        }
        if !infer_generic_substitution(expected, &actual, type_params, &mut bindings, 0) {
            // With explicit type arguments every parameter is
            // already pinned, so a disagreeing argument is the
            // call validator's argument error against the pinned
            // expectation, not an inconsistent substitution.
            // Keep the pinned bindings and let that check report.
            if seeded {
                continue;
            }
            return None;
        }
    }
    Some(bindings)
}

/// `annotation_matches`, plus the empty collection literals:
/// `[]`/`{}` and heterogeneous literals both infer
/// `list<any>`/`map<text,any>`, but only the empty literal has
/// no element that could disagree with the element type its
/// context fixes, so only it may take that type. A heterogeneous
/// literal stays `any`-element and is rejected against
/// `list<T>`/`map<text,T>` by the plain check above.
fn annotation_matches_expression(expected: &str, actual: &str, expression: &str) -> bool {
    if annotation_matches(expected, actual) {
        return true;
    }
    let expression = expression.trim();
    let empty_literal = |open: char, close: char| {
        expression.starts_with(open)
            && expression.ends_with(close)
            && expression[1..expression.len() - 1].trim().is_empty()
    };
    (expected.trim().starts_with("list<") && empty_literal('[', ']'))
        || (expected.trim().starts_with("map<") && empty_literal('{', '}'))
}

#[allow(clippy::too_many_arguments)]
fn validate_static_call(
    name: &str,
    args: &[String],
    params: &[Param],
    type_params: &[String],
    type_defaults: &[Option<String>],
    explicit: Option<&[String]>,
    vars: &HashMap<String, String>,
    signatures: &HashMap<String, StaticSignature>,
    file: &Path,
    line: usize,
    column: usize,
) -> Result<(), String> {
    // Explicit type arguments pin the substitution first (owned
    // typechecker parity, including its arity wording); argument
    // inference below must agree or the argument check reports
    // the pinned expectation. This also covers explicit
    // arguments on a non-generic callee (expects 0).
    let seed = match explicit {
        Some(explicit) => explicit_type_bindings(name, type_params, type_defaults, explicit)
            .map_err(|error| format!("TypeError at {}:{line}:{column}: {error}", file.display()))?,
        None => HashMap::new(),
    };
    let required = params
        .iter()
        .filter(|param| param.default.is_none())
        .count();
    if args.len() < required || args.len() > params.len() {
        return Err(format!(
            "TypeError at {}:{}:{}: function '{}' expects {} to {} arguments, got {}",
            file.display(),
            line,
            column,
            name,
            required,
            params.len(),
            args.len()
        ));
    }
    let mapped = map_static_call_args(args, params).map_err(|error| {
        format!(
            "TypeError at {}:{}:{}: {error}",
            file.display(),
            line,
            column
        )
    })?;
    let bindings = infer_static_call_bindings(args, params, type_params, vars, signatures, seed)
        .map(|mut bindings| {
            fill_generic_defaults(type_params, type_defaults, &mut bindings);
            bindings
        });
    let bindings = if type_params.is_empty() {
        HashMap::new()
    } else {
        let Some(bindings) = bindings.filter(|bindings| {
            type_params
                .iter()
                .all(|parameter| bindings.contains_key(parameter))
        }) else {
            return Err(format!(
                "TypeError at {}:{}:{}: generic argument substitution for '{}' is inconsistent",
                file.display(),
                line,
                column,
                name
            ));
        };
        bindings
    };
    for (param, arg) in mapped {
        if let Some(expected) = param.annotation.as_deref() {
            if expected == "any" {
                continue;
            }
            if let Some(actual) = static_expr_type(arg, vars, signatures) {
                let expected = substitute_generic_annotation(expected, &bindings, 0)
                    .unwrap_or_else(|| expected.to_string());
                if !annotation_matches_expression(&expected, &actual, arg) {
                    return Err(format!(
                        "TypeError at {}:{}:{}: argument '{}' for '{}' expects {}, got {}",
                        file.display(),
                        line,
                        column,
                        param.name,
                        name,
                        expected,
                        actual
                    ));
                }
            }
        }
    }
    Ok(())
}

fn split_boolean_terms(condition: &str, operator: &str) -> Vec<String> {
    let mut terms = Vec::new();
    let mut start = 0usize;
    let mut depth = 0i32;
    let mut quote = None;
    let bytes = condition.as_bytes();
    let token = format!(" {operator} ");
    let mut index = 0usize;
    while index < bytes.len() {
        let ch = bytes[index] as char;
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            index += 1;
            continue;
        }
        if ch == '"' || ch == '\'' {
            quote = Some(ch);
            index += 1;
            continue;
        }
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth == 0 && condition.is_char_boundary(index) && condition[index..].starts_with(&token)
        {
            terms.push(condition[start..index].trim().to_string());
            index += token.len();
            start = index;
        } else {
            index += 1;
        }
    }
    terms.push(condition[start..].trim().to_string());
    terms
}

/// First argument of a generic type argument list, respecting nested
/// `<>` (e.g. `result<list<number>, text>` -> `list<number>`).
fn first_type_argument(inner: &str) -> Option<&str> {
    let mut depth = 0usize;
    for (index, character) in inner.char_indices() {
        match character {
            '<' => depth += 1,
            '>' => depth = depth.checked_sub(1)?,
            ',' if depth == 0 => return Some(&inner[..index]),
            _ => {}
        }
    }
    Some(inner)
}

fn single_narrowed_type(
    condition: &str,
    vars: &HashMap<String, String>,
) -> Option<(String, String)> {
    let condition = condition.trim();
    let condition = if condition.starts_with('(') && condition.ends_with(')') {
        &condition[1..condition.len() - 1]
    } else {
        condition
    };
    // `is_err` deliberately does not narrow: the error branch keeps
    // the result wrapper type so `if is_err(checked): return checked`
    // propagates the `ResultErr` itself. `is_some` / `is_ok` narrow
    // statically to the payload; at runtime the wrapper is kept and
    // typed boundaries (typed let/parameter/return) unwrap it, so
    // `if is_ok(checked): return checked` likewise propagates the
    // `ResultOk` itself.
    let (guard, argument) = ["is_some", "is_ok"].iter().find_map(|guard| {
        let prefix = format!("{guard}(");
        let argument = condition.strip_prefix(&prefix)?.strip_suffix(')')?;
        Some((*guard, argument.trim()))
    })?;
    if argument.is_empty() || argument.contains('(') || argument.contains(' ') {
        return None;
    }
    let kind = vars.get(argument)?;
    let prefix = if guard == "is_some" {
        "option<"
    } else {
        "result<"
    };
    let inner = kind.strip_prefix(prefix)?.strip_suffix('>')?;
    // `result<T, E>` narrows to the ok payload `T` only; taking the
    // whole `T, E` text would type the branch variable as neither.
    let payload = if guard == "is_ok" {
        first_type_argument(inner)?
    } else {
        inner
    };
    Some((argument.to_string(), payload.trim().to_string()))
}

fn else_narrowed_branch_type(
    condition: &str,
    vars: &HashMap<String, String>,
) -> Option<(String, String)> {
    let condition = condition.trim();
    let argument = condition
        .strip_prefix("is_option_none(")?
        .strip_suffix(')')?
        .trim();
    if argument.is_empty() || argument.contains('(') || argument.contains(' ') {
        return None;
    }
    let kind = vars.get(argument)?;
    let payload = kind.strip_prefix("option<")?.strip_suffix('>')?;
    Some((argument.to_string(), payload.to_string()))
}

fn narrowed_branch_types(condition: &str, vars: &HashMap<String, String>) -> Vec<(String, String)> {
    let condition = condition.trim();
    let conjunction = split_boolean_terms(condition, "and");
    if conjunction.len() > 1 {
        return conjunction
            .iter()
            .filter_map(|term| single_narrowed_type(term, vars))
            .collect();
    }
    if let Some(single) = single_narrowed_type(condition, vars) {
        return vec![single];
    }
    let disjunction = split_boolean_terms(condition, "or");
    if disjunction.len() > 1 {
        let candidates = disjunction
            .iter()
            .filter_map(|term| single_narrowed_type(term, vars))
            .collect::<Vec<_>>();
        // Every disjunct must narrow identically: in
        // `is_some(m) or flag` the branch can be entered with
        // `m` still `option_none()`, so narrowing there is
        // unsound.
        if candidates.len() == disjunction.len()
            && candidates
                .iter()
                .all(|candidate| candidate == &candidates[0])
        {
            return candidates;
        }
    }
    Vec::new()
}

/// The code portion of a line: everything before a `#` comment that
/// starts outside a string literal. The lexer already discards
/// comments, but the line-based static checker below scans raw text,
/// so without this a comment mentioning `route()` was type-checked
/// as a real zero-argument call. A `#` inside a string is data and
/// does not start a comment.
fn code_before_comment(line: &str) -> &str {
    let mut in_string = false;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
        } else if ch == '"' {
            in_string = true;
        } else if ch == '#' {
            return &line[..index];
        }
    }
    line
}

/// True when the byte at `index` sits inside a string literal, so a
/// `(` there is text, not a call.
fn inside_string_literal(line: &str, index: usize) -> bool {
    let mut in_string = false;
    let mut escaped = false;
    for (position, ch) in line.char_indices() {
        if position >= index {
            break;
        }
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
        } else if ch == '"' {
            in_string = true;
        }
    }
    in_string
}

/// The expression a statement line evaluates, for operand
/// diagnostics: let/assignment right-hand sides, conditions,
/// `return`/`say`/`raise` values, `for` iterables, and bare
/// expression/call statements. Headers and declarations that do
/// not evaluate an expression on this line return `None`.
fn line_operand_expression(trimmed: &str) -> Option<&str> {
    for keyword in ["if ", "elif ", "while "] {
        if let Some(condition) = trimmed.strip_prefix(keyword) {
            return Some(condition.trim().trim_end_matches(':').trim());
        }
    }
    for keyword in ["return ", "say ", "raise ", "yield "] {
        if let Some(value) = trimmed.strip_prefix(keyword) {
            return Some(value.trim());
        }
    }
    if trimmed == "return" || trimmed == "else:" || trimmed == "try:" {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("for ") {
        let (_, iterable) = rest.split_once(" in ")?;
        return Some(iterable.trim().trim_end_matches(':').trim());
    }
    if let Some(rest) = trimmed.strip_prefix("let ") {
        let (_, right) = rest.split_once('=')?;
        return (!right.starts_with('=')).then(|| right.trim());
    }
    for keyword in [
        "import ",
        "export ",
        "class ",
        "fn ",
        "async fn ",
        "catch ",
        "break",
        "continue",
        "pass",
    ] {
        if trimmed.starts_with(keyword) {
            return None;
        }
    }
    // Assignment (`x = expr`, `a.b = expr`, `xs[0] = expr`): the
    // first top-level single `=` outside strings/brackets. A `:`
    // or `(` on the left means an annotation or a call, not an
    // assignment target.
    let bytes = trimmed.as_bytes();
    let mut depth = 0i32;
    let mut quote = None;
    let mut index = 0usize;
    while index < bytes.len() {
        let ch = bytes[index] as char;
        if let Some(q) = quote {
            if ch == q && (index == 0 || bytes[index - 1] != b'\\') {
                quote = None;
            }
        } else {
            match ch {
                '"' | '\'' => quote = Some(ch),
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth -= 1,
                '=' if depth == 0
                    && (index == 0 || !matches!(bytes[index - 1], b'=' | b'<' | b'>' | b'!'))
                    && bytes.get(index + 1) != Some(&b'=') =>
                {
                    let left = trimmed[..index].trim();
                    if left.contains(':') || left.contains('(') {
                        return None;
                    }
                    return Some(trimmed[index + 1..].trim());
                }
                _ => {}
            }
        }
        index += 1;
    }
    Some(trimmed)
}

fn validate_function_calls(
    source: &str,
    file: &Path,
    imported_signatures: &HashMap<String, StaticSignature>,
) -> Result<(), String> {
    let signatures = collect_static_signatures(source, imported_signatures)
        .map_err(|(line, error)| format!("SyntaxError at {}:{line}:1: {error}", file.display()))?;
    let mut class_stack: Vec<(usize, String)> = Vec::new();
    let mut vars: HashMap<String, String> = HashMap::new();
    let mut branch_scopes: Vec<(usize, HashMap<String, String>)> = Vec::new();
    let mut pending_else: Option<(usize, String)> = None;
    for (line_index, raw_line) in source.lines().enumerate() {
        // Comments are not code: never type-check `fnname()` mentions
        // inside them (full-line or trailing).
        let line = code_before_comment(raw_line);
        let indent = line.chars().take_while(|ch| *ch == ' ').count();
        let trimmed = line.trim();
        // Blank/comment-only lines have indent 0 but do not end a
        // scope.
        while !trimmed.is_empty()
            && branch_scopes
                .last()
                .is_some_and(|(scope_indent, _)| indent <= *scope_indent)
        {
            if let Some((_, previous)) = branch_scopes.pop() {
                vars = previous;
            }
        }
        while !trimmed.is_empty()
            && class_stack
                .last()
                .is_some_and(|(class_indent, _)| indent <= *class_indent)
        {
            class_stack.pop();
        }
        if let Some((class_name, _)) = static_class_header(trimmed) {
            class_stack.push((indent, class_name));
        }
        if trimmed == "else:" {
            if let Some((if_indent, condition)) = pending_else.take() {
                if if_indent == indent {
                    if let Some((name, kind)) = else_narrowed_branch_type(&condition, &vars) {
                        let previous = vars.clone();
                        vars.insert(name, kind);
                        branch_scopes.push((indent, previous));
                    }
                }
            }
        } else if pending_else
            .as_ref()
            .is_some_and(|(if_indent, _)| indent <= *if_indent)
        {
            pending_else = None;
        }
        if let Some(rest) = static_function_header_rest(trimmed) {
            // Parameters are in scope for call checking inside the
            // body (mirrors validate_function_returns): without
            // this, `id(n)` for a `number` parameter typed as
            // unknown and generic substitution falsely failed,
            // while plain mismatches were silently skipped.
            if let Ok((_, _, _, params, _)) = parse_static_function_header(rest) {
                let previous = vars.clone();
                for param in &params {
                    if let Some(annotation) = &param.annotation {
                        vars.insert(param.name.clone(), annotation.clone());
                    } else {
                        vars.remove(&param.name);
                    }
                }
                if let Some((_, class_name)) = class_stack.last() {
                    vars.insert("self".to_string(), class_name.clone());
                }
                branch_scopes.push((indent, previous));
            }
            continue;
        }
        // Operand diagnostics: flag only combinations the runtime
        // would reject with `invalid operation`, using the types
        // in scope on this line (before this line's own `let` or
        // branch narrowing is applied).
        let operand_expression = if !class_stack.is_empty() {
            static_field_declaration(trimmed).and_then(|(_, _, initializer)| initializer)
        } else {
            None
        };
        let operand_expression = operand_expression
            .as_deref()
            .or_else(|| line_operand_expression(trimmed));
        if let Some(expression) = operand_expression {
            if let Some(mismatch) = static_operand_mismatch(expression, &vars, &signatures, 0) {
                return Err(format!(
                    "TypeError at {}:{}:1: {mismatch}",
                    file.display(),
                    line_index + 1
                ));
            }
        }
        if let Some(condition) = trimmed
            .strip_prefix("if ")
            .or_else(|| trimmed.strip_prefix("while "))
        {
            let condition = condition.trim_end_matches(':').trim();
            if let Some(kind) = static_expr_type(condition, &vars, &signatures) {
                if kind != "bool" {
                    return Err(format!(
                        "TypeError at {}:{}:1: control-flow condition expects bool, got {}",
                        file.display(),
                        line_index + 1,
                        kind
                    ));
                }
            }
            if trimmed.starts_with("if ") || trimmed.starts_with("while ") {
                if trimmed.starts_with("if ") {
                    pending_else = Some((indent, condition.to_string()));
                }
                let narrowed = narrowed_branch_types(condition, &vars);
                if !narrowed.is_empty() {
                    let previous = vars.clone();
                    for (name, kind) in narrowed {
                        vars.insert(name, kind);
                    }
                    branch_scopes.push((indent, previous));
                }
            }
        }
        if let Some(rest) = trimmed.strip_prefix("let ") {
            if let Some((left, right)) = rest.split_once('=') {
                let (name, annotation) = left
                    .trim()
                    .split_once(':')
                    .map(|(n, ty)| (n.trim(), Some(ty.trim())))
                    .unwrap_or((left.trim(), None));
                if let Some((condition, then_branch, else_branch)) =
                    split_static_conditional(right.trim())
                {
                    let condition_type = static_expr_type(condition, &vars, &signatures);
                    if condition_type.as_deref() != Some("bool") {
                        return Err(format!(
                            "TypeError at {}:{}:1: conditional expression expects bool condition",
                            file.display(),
                            line_index + 1
                        ));
                    }
                    let then_type = static_expr_type(then_branch, &vars, &signatures);
                    let else_type = static_expr_type(else_branch, &vars, &signatures);
                    if then_type.is_some() && else_type.is_some() && then_type != else_type {
                        return Err(format!(
                            "TypeError at {}:{}:1: conditional branches must have compatible types, got {} and {}",
                            file.display(),
                            line_index + 1,
                            then_type.unwrap_or_default(),
                            else_type.unwrap_or_default()
                        ));
                    }
                }
                if let Some(kind) = static_expr_type(right, &vars, &signatures) {
                    if let Some(expected) = annotation {
                        if !is_allowed_annotation(expected) {
                            return Err(format!(
                                "TypeError at {}:{}:1: unknown type annotation '{}'",
                                file.display(),
                                line_index + 1,
                                expected
                            ));
                        }
                        if !annotation_matches_expression(expected, &kind, right) {
                            return Err(format!(
                                "TypeError at {}:{}:1: variable '{}' expects {}, got {}",
                                file.display(),
                                line_index + 1,
                                name,
                                expected,
                                kind
                            ));
                        }
                        vars.insert(name.to_string(), expected.to_string());
                    } else {
                        vars.insert(name.to_string(), kind);
                    }
                }
            }
        } else if !trimmed.contains("==")
            && !trimmed.contains("!=")
            && !trimmed.contains("<=")
            && !trimmed.contains(">=")
        {
            if let Some((name, right)) = trimmed.split_once('=') {
                let name = name.trim();
                if !name.contains(' ') && !name.contains('(') {
                    if let Some(kind) = static_expr_type(right, &vars, &signatures) {
                        if let Some(expected) = vars.get(name) {
                            if !annotation_matches_expression(expected, &kind, right) {
                                return Err(format!(
                                    "TypeError at {}:{}:1: variable '{}' expects {}, got {}",
                                    file.display(),
                                    line_index + 1,
                                    name,
                                    expected,
                                    kind
                                ));
                            }
                        }
                        vars.insert(name.to_string(), kind);
                    }
                }
            }
        }
        let mut search_from = 0usize;
        while search_from < line.len() {
            let Some(relative) = line[search_from..].find('(') else {
                break;
            };
            let open = search_from + relative;
            if inside_string_literal(line, open) {
                search_from = open + 1;
                continue;
            }
            let prefix = &line[..open];
            // Explicit generic call: the callee ends in a
            // type-argument list (`identity<number>(42)`,
            // `box.id<text>("s")`), so the name sits before the
            // matching '<', not before '('. Without this the
            // scan found an empty name and explicit calls skipped
            // validation entirely (arity, argument types, and
            // the pinned substitution all unchecked).
            let explicit = if prefix.trim_end().ends_with('>') {
                let mut depth = 0i32;
                let mut angle = None;
                for (index, ch) in prefix.char_indices().rev() {
                    match ch {
                        '>' => depth += 1,
                        '<' => {
                            depth -= 1;
                            if depth == 0 {
                                angle = Some(index);
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                angle.and_then(|angle| {
                    split_type_args(&prefix[angle + 1..prefix.trim_end().len() - 1]).map(|args| {
                        (
                            angle,
                            args.iter()
                                .map(|arg| {
                                    arg.chars()
                                        .filter(|ch| !ch.is_whitespace())
                                        .collect::<String>()
                                })
                                .collect::<Vec<String>>(),
                        )
                    })
                })
            } else {
                None
            };
            let callee_end = explicit
                .as_ref()
                .map(|(angle, _)| *angle)
                .unwrap_or(prefix.len());
            let name_start = prefix[..callee_end]
                .char_indices()
                .rev()
                .find(|(_, ch)| !ch.is_ascii_alphanumeric() && *ch != '_')
                .map(|(index, _)| index + 1)
                .unwrap_or(0);
            let name = &prefix[name_start..callee_end];
            // A method call on a receiver of known class validates
            // against that class's method, not a same-named method
            // of another class (name-only collision).
            let qualified = if prefix[..name_start].ends_with('.') {
                let receiver = &prefix[..name_start - 1];
                let receiver_start = receiver
                    .char_indices()
                    .rev()
                    .find(|(_, ch)| !ch.is_ascii_alphanumeric() && *ch != '_' && *ch != '.')
                    .map(|(index, _)| index + 1)
                    .unwrap_or(0);
                static_expr_type(&receiver[receiver_start..], &vars, &signatures)
                    .and_then(|class| qualified_static_signature(&signatures, &class, name))
            } else {
                None
            };
            if let Some(signature) = qualified.or_else(|| signatures.get(name)) {
                if let Some(close) = matching_paren(line, open) {
                    let args_text = &line[open + 1..close];
                    let args = if args_text.trim().is_empty() {
                        Vec::new()
                    } else {
                        split_static_args(args_text)
                    };
                    // A method call (`user.greet()`) supplies the
                    // receiver implicitly, so a leading `self`
                    // parameter is not a call argument.
                    let is_method_call = prefix[..name_start].ends_with('.');
                    let params = if is_method_call
                        && signature
                            .params
                            .first()
                            .is_some_and(|param| param.name == "self")
                    {
                        &signature.params[1..]
                    } else {
                        &signature.params[..]
                    };
                    validate_static_call(
                        name,
                        &args,
                        params,
                        &signature.type_params,
                        &signature.type_defaults,
                        explicit.as_ref().map(|(_, args)| args.as_slice()),
                        &vars,
                        &signatures,
                        file,
                        line_index + 1,
                        name_start + 1,
                    )?;
                }
            }
            search_from = open + 1;
        }
    }
    Ok(())
}

/// Wrap a `parse_program` error in the `Kind at file:line:column:`
/// diagnostic format the CLI JSON and LSP producers classify from.
/// Block-level parser messages carry a real position as
/// `... at line N`; statement/expression errors only carry a
/// statement-local `at 1:C` span, so those point at line 1 rather
/// than inventing a line the parser did not report.
/// An unknown type annotation is a TypeError on every other surface
/// (signature/call validation), so keep that kind here too instead of
/// reporting it as syntax just because the parser found it first.
pub(crate) fn parse_diagnostic(file: &Path, error: &str) -> String {
    let kind = if error.contains("unknown type annotation") {
        "TypeError"
    } else {
        "SyntaxError"
    };
    let mut line = 1usize;
    let mut column = 1usize;
    if let Some((_, rest)) = error.rsplit_once(" at line ") {
        if let Ok(parsed) = rest.trim().parse::<usize>() {
            line = parsed;
        }
    } else if let Some((_, rest)) = error.rsplit_once(" at ") {
        // Embedded `at L:C` span (lexer/parser message): surface the
        // same line/column the message reports instead of pinning
        // 1:1, so CLI JSON and LSP agree with the human message.
        let span = rest.split([':', ' ']).collect::<Vec<_>>();
        if span.len() >= 2 {
            if let (Ok(parsed_line), Ok(parsed_column)) =
                (span[0].parse::<usize>(), span[1].parse::<usize>())
            {
                if parsed_line > 0 && parsed_column > 0 {
                    line = parsed_line;
                    column = parsed_column;
                }
            }
        }
    }
    format!("{kind} at {}:{line}:{column}: {error}", file.display())
}

pub(crate) fn source_diagnostics(source: &str, file: &Path) -> Vec<String> {
    let mut diagnostics = lint_source(source);
    // Same producers, same order as `zepa check` (validate_project):
    // signature annotations, return types, call/let type checks, then
    // parse so syntax errors (e.g. a missing block colon) are reported
    // instead of passing silently. Only the first error is pushed,
    // matching the CLI's single-diagnostic contract.
    let error = validate_function_signatures(source, file)
        .and_then(|()| validate_function_returns(source, file))
        .and_then(|()| validate_function_calls(source, file, &HashMap::new()))
        .and_then(|()| {
            ast::parse_program(source)
                .map(|_| ())
                .map_err(|error| parse_diagnostic(file, &error))
        });
    if let Err(error) = error {
        diagnostics.push(error);
    }
    diagnostics
}
fn json_escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}
fn lint_source(source: &str) -> Vec<String> {
    let mut issues = Vec::new();
    for (index, line) in source.lines().enumerate() {
        let number = index + 1;
        if line.contains('\t') {
            issues.push(format!("line {number}: tabs are not allowed; use spaces"));
        }
        if line.trim_end() != line {
            issues.push(format!("line {number}: trailing whitespace"));
        }
        if line.len() > 120 {
            issues.push(format!("line {number}: line exceeds 120 characters"));
        }
    }
    issues
}

/// Validate one source file (`zepa check file.zp`, with or without
/// `--json`): same chain as validate_project / source_diagnostics —
/// signatures, returns, calls, then parse last via parse_diagnostic
/// so code/kind/line match project check.
pub(crate) fn validate_source_file(path: &Path) -> Result<String, String> {
    let source = read_limited_text(path, "source read")?;
    validate_function_signatures(&source, path)?;
    validate_function_returns(&source, path)?;
    validate_function_calls(&source, path, &HashMap::new())?;
    ast::parse_program(&source).map_err(|error| parse_diagnostic(path, &error))?;
    Ok(path.display().to_string())
}

fn print_project_json(dir: &Path) {
    let result = if dir.is_file() {
        validate_source_file(dir)
    } else {
        validate_project(dir)
    };
    match result {
        Ok(info) => println!(
            "{{\"ok\":true,\"schema\":\"zepa.check\",\"schema_version\":1,\"diagnostics\":[],\"project\":\"{}\"}}",
            json_escape(&info)
        ),
        Err(error) => {
            let diagnostic = ZepaError::from_message(error);
            println!(
                "{{\"ok\":false,\"schema\":\"zepa.check\",\"schema_version\":1,\"diagnostics\":[{}],{}}}",
                diagnostic.json_object(),
                diagnostic.json_fields()
            );
            process::exit(1);
        }
    }
}
fn legacy_configuration_directory() -> String {
    #[cfg(target_os = "windows")]
    {
        env::var("APPDATA")
            .or_else(|_| env::var("LOCALAPPDATA"))
            .unwrap_or_else(|_| ".".into())
    }
    #[cfg(target_os = "macos")]
    {
        env::var("HOME")
            .map(|home| format!("{home}/Library/Application Support"))
            .unwrap_or_else(|_| ".".into())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        env::var("XDG_CONFIG_HOME")
            .or_else(|_| env::var("HOME").map(|home| format!("{home}/.config")))
            .unwrap_or_else(|_| ".".into())
    }
}

fn legacy_configuration_path(name: &str) -> Result<String, String> {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name == "." || name == ".." {
        return Err("config_path expects a single relative file name".into());
    }
    Ok(Path::new(&legacy_configuration_directory())
        .join(name)
        .to_string_lossy()
        .into())
}

#[cfg(feature = "host")]
pub use cli::run_cli;

#[cfg(test)]
mod zepa_error_tests {
    use super::*;

    #[test]
    fn classifies_type_errors_and_preserves_location() {
        let error = ZepaError::from_message("TypeError at main.zp:4:12: expected number, got text");
        assert_eq!(error.kind(), "TypeError");
        assert_eq!(error.parts().1, "main.zp");
        assert_eq!(error.parts().2, 4);
        assert_eq!(error.parts().3, 12);
        assert!(error.to_string().contains("TypeError at main.zp:4:12"));
    }

    #[test]
    fn classifies_io_and_file_errors() {
        assert_eq!(
            ZepaError::from_message("cannot read missing.zp: No such file").kind(),
            "FileNotFound"
        );
        assert_eq!(
            ZepaError::from_message("cannot write output.zp: permission denied").kind(),
            "PermissionError"
        );
        assert_eq!(
            ZepaError::from_message("cannot read config.zp: I/O failure").kind(),
            "IOError"
        );
    }

    #[test]
    fn unknown_errors_use_project_kind_without_losing_message() {
        let error = ZepaError::from_message("module import failed");
        assert_eq!(error.kind(), "ProjectError");
        assert!(error.to_string().contains("module import failed"));
    }

    #[test]
    fn source_diagnostics_match_cli_signature_and_syntax_errors() {
        // Unknown signature annotation: TypeError, like `zepa check`.
        let diagnostics = source_diagnostics(
            "fn bad(value: unknown_type) -> number:\n    return 1\n",
            Path::new("main.zp"),
        );
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        let error = ZepaError::from_message(diagnostics[0].clone());
        assert_eq!(error.kind(), "TypeError");
        assert_eq!(error.code(), "ZEPA-TYPE-001");
        assert_eq!(error.parts().2, 1);

        // Return type mismatch: TypeError, like `zepa check`.
        let diagnostics = source_diagnostics(
            "fn load() -> number:\n    return \"x\"\n",
            Path::new("main.zp"),
        );
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            ZepaError::from_message(diagnostics[0].clone()).kind(),
            "TypeError"
        );

        // Missing block colon: SyntaxError from the full parse.
        let diagnostics = source_diagnostics("if true\n    say \"x\"\n", Path::new("main.zp"));
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        let error = ZepaError::from_message(diagnostics[0].clone());
        assert_eq!(error.kind(), "SyntaxError");
        assert_eq!(error.code(), "ZEPA-SYNTAX-001");

        // Missing colon on the other block headers is caught too.
        for source in [
            "while true\n    break\n",
            "for item in [1]\n    say item\n",
            "fn load()\n    return 1\n",
            "class Box\n    pass\n",
        ] {
            let diagnostics = source_diagnostics(source, Path::new("main.zp"));
            assert!(
                diagnostics
                    .iter()
                    .any(|item| ZepaError::from_message(item.clone()).kind() == "SyntaxError"),
                "accepted {source:?}: {diagnostics:?}"
            );
        }

        // Embedded parser span surfaces as line/column, not pinned 1:1,
        // and lexer failures classify as SyntaxError (not ProjectError).
        for (source, column) in [
            ("let values = [1, 2\n", 6usize),
            ("let value = \"unterminated\n", 1),
            ("let value = 99999999999999999999999999\n", 1),
        ] {
            let diagnostics = source_diagnostics(source, Path::new("main.zp"));
            assert_eq!(diagnostics.len(), 1, "{source:?}: {diagnostics:?}");
            let error = ZepaError::from_message(diagnostics[0].clone());
            assert_eq!(error.kind(), "SyntaxError", "{source:?}");
            assert_eq!(error.code(), "ZEPA-SYNTAX-001", "{source:?}");
            assert_eq!(error.parts().2, 1, "{source:?}");
            assert_eq!(error.parts().3, column, "{source:?}: {diagnostics:?}");
        }

        // Valid source stays clean; style lint stays a lone warning.
        let diagnostics = source_diagnostics(
            "let value: number = 1 + 2\nsay value\n",
            Path::new("main.zp"),
        );
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let diagnostics = source_diagnostics(
            "let value: number = 1   \nsay value\n",
            Path::new("main.zp"),
        );
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(diagnostics[0].contains("trailing whitespace"));
    }

    #[test]
    fn rejects_oversized_user_files_before_reading() {
        let path = std::env::temp_dir().join("zepa_oversized_file_test.zp");
        std::fs::write(&path, vec![b'x'; (MAX_FILE_BYTES + 1) as usize]).unwrap();
        let result = read_limited_text(&path, "test read");
        let _ = std::fs::remove_file(&path);
        let error = result.expect_err("oversized files must be rejected");
        assert!(error.contains("file exceeds"));
    }

    #[test]
    fn normal_programs_do_not_fallback_to_legacy_line_execution() {
        let error = run_checked("use core", Path::new("."))
            .expect_err("AST import semantics should reject an unresolved module");
        assert!(error.message().contains("module not found: core"));
    }

    #[test]
    fn compatibility_expression_supports_callable_aliases() {
        let mut context = ExecutionContext::new();
        let mut vars = HashMap::new();
        let mut funcs = HashMap::new();
        funcs.insert(
            "increment".into(),
            Rc::new(Function {
                visibility: "public".into(),
                params: vec![Param {
                    name: "value".into(),
                    annotation: Some("number".into()),
                    default: None,
                }],
                type_params: Vec::new(),
                return_annotation: Some("number".into()),
                is_async: false,
                body: vec!["return value + 1".into()],
                ast_body: None,
                closure: EnvFrame::from_map(&HashMap::new()),
            }),
        );
        let alias_tokens = lexer::tokenize("increment").expect("alias expression should tokenize");
        let alias = ExprParser::new(&alias_tokens, &vars, &funcs, &mut context)
            .parse_complete()
            .expect("legacy function names should produce callable values");
        assert_eq!(alias.show(), "<callable>");
        vars.insert("alias".into(), alias);
        let call_tokens = lexer::tokenize("alias(4)").expect("call expression should tokenize");
        let result = ExprParser::new(&call_tokens, &vars, &funcs, &mut context)
            .parse_complete()
            .expect("callable aliases should be invokable");
        assert_eq!(result, Value::Number(5));
    }

    #[test]
    fn legacy_keys_expression_is_sorted_like_the_evaluator() {
        // The AST evaluator sorts `keys()`; the legacy expression
        // parser returned raw HashMap order, which varies per run.
        let mut vars = HashMap::new();
        let mut map = HashMap::new();
        for (key, value) in [("z", 1), ("a", 2), ("m", 3), ("b", 4)] {
            map.insert(key.to_string(), Value::Number(value));
        }
        vars.insert("m".into(), Value::Map(map));
        let funcs = HashMap::new();
        let mut context = ExecutionContext::new();
        let tokens = lexer::tokenize("keys(m)").expect("tokenize keys call");
        let result = ExprParser::new(&tokens, &vars, &funcs, &mut context)
            .parse_complete()
            .expect("legacy keys should evaluate");
        assert_eq!(
            result,
            Value::List(vec![
                Value::Text("a".into()),
                Value::Text("b".into()),
                Value::Text("m".into()),
                Value::Text("z".into()),
            ])
        );
    }

    #[test]
    fn closure_return_uses_captured_parameter_types() {
        let source = "fn make_adder(n: number):\n    fn add(x: number) -> number:\n        return x + n\n    return add\n";
        validate_function_returns(source, Path::new("main.zp"))
            .expect("captured typed parameter must not type as any");
    }

    #[test]
    fn method_call_does_not_count_self_as_argument() {
        let source = "class User:\n    fn greet(self):\n        return \"hi\"\nlet user = new(\"User\")\nsay user.greet()\n";
        validate_function_calls(source, Path::new("main.zp"), &HashMap::new())
            .expect("receiver supplies self implicitly");
    }

    #[test]
    fn text_ordering_compares_lexicographically_at_runtime() {
        // The C backend already compared text with `strcmp` and
        // the static checker typed `text < text` as bool, but the
        // Rust runtime rejected it with `invalid operation`.
        let output = run_source(
            "say \"apple\" < \"banana\"\nsay \"banana\" > \"apple\"\nsay \"same\" <= \"same\"\nsay \"same\" >= \"same\"\nsay \"Z\" < \"a\"\nlet word = \"mango\"\nif word > \"apple\" and word < \"zebra\":\n    say \"in range\"\n",
        )
        .expect("text ordering must evaluate");
        assert_eq!(output, "true\ntrue\ntrue\ntrue\ntrue\nin range\n");
        // Mixed ordering still fails at runtime.
        assert!(run_source("say \"a\" < 1\n").is_err());
    }

    #[test]
    fn operand_diagnostics_flag_invalid_combinations() {
        for (source, expected) in [
            (
                "let value = 1 + \"a\"\n",
                "operator '+' cannot be applied to number and text",
            ),
            (
                "let value = \"a\" - \"b\"\n",
                "operator '-' cannot be applied to text and text",
            ),
            (
                "let value = true and 1\n",
                "operator 'and' cannot be applied to bool and number",
            ),
            ("say not 1\n", "operator 'not' cannot be applied to number"),
            (
                "let value = -\"a\"\n",
                "operator '-' cannot be applied to text",
            ),
            (
                "let value = [1] + 2\n",
                "operator '+' cannot be applied to list<number> and number",
            ),
            (
                "fn show(value):\n    return value\nsay show(1 + \"a\")\n",
                "operator '+' cannot be applied to number and text",
            ),
            (
                "if 1 < \"a\":\n    say \"x\"\n",
                "operator '<' cannot be applied to number and text",
            ),
            (
                "fn bad() -> number:\n    return \"a\" * 2\n",
                "operator '*' cannot be applied to text and number",
            ),
            (
                "let count: number = 1\nsay count + \"a\"\n",
                "operator '+' cannot be applied to number and text",
            ),
        ] {
            let error = validate_function_calls(source, Path::new("main.zp"), &HashMap::new())
                .expect_err("invalid operand combination must be diagnosed");
            assert!(error.contains(expected), "{source:?}: {error}");
            assert!(error.starts_with("TypeError at main.zp:"), "{error}");
        }
    }

    #[test]
    fn operand_diagnostics_accept_valid_and_unknown_operands() {
        // Text ordering, list concatenation, unary forms, equality
        // of unlike types, and unknown/generic operands are never
        // flagged: only combinations the runtime rejects.
        let source = "let less = \"apple\" < \"banana\"\nlet xs: list<number> = [1] + [2]\nlet mixed = [1] + [\"a\"]\nlet negated = not true\nlet below = -5\nlet spread = 3 - -2\nlet equal = 1 == \"a\"\nfn add<T>(left: T, right: T):\n    return left + right\nfn combine(left, right):\n    return left + right\nsay xs\n";
        validate_function_calls(source, Path::new("main.zp"), &HashMap::new())
            .expect("valid and unknown operands must not be flagged");
        // List concatenation carries its element type, so a wrong
        // annotation is caught instead of silently skipped.
        let error = validate_function_calls(
            "let words: list<text> = [1] + [2]\n",
            Path::new("main.zp"),
            &HashMap::new(),
        )
        .expect_err("list<number> concatenation must not pass as list<text>");
        assert!(
            error.contains("expects list<text>, got list<number>"),
            "{error}"
        );
    }

    #[test]
    fn comment_and_string_call_mentions_are_not_type_checked() {
        // Regression (api template, 2026-12-25): a comment mentioning
        // `route()` was scanned as a real zero-argument call and
        // failed `zepa check`. Full-line and trailing comments, and
        // string literals, are not calls.
        let source = "# turning requests into route() calls\nfn route(method, path, body):\n    return 200\nlet health = route(\"GET\", \"/health\", {}) # call route() directly\nsay \"route() in a string\"\nsay \"# not a comment\"\n";
        validate_function_calls(source, Path::new("main.zp"), &HashMap::new())
            .expect("comment/string mentions are not calls");
        // A real bad call after a `#` inside a string still errors:
        // the string `#` must not hide the rest of the line.
        let bad = "fn route(method, path, body):\n    return 200\nlet label = \"#\" + route()\n";
        let error = validate_function_calls(bad, Path::new("main.zp"), &HashMap::new())
            .expect_err("real zero-argument call must still fail");
        assert!(error.contains("expects 3 to 3 arguments, got 0"), "{error}");
    }

    #[test]
    fn validate_source_file_accepts_single_file_check() {
        // `zepa check file.zp` without --json must validate the file
        // itself, not look for a project manifest beside it.
        let path = std::env::temp_dir().join("zepa_check_single_file_test.zp");
        std::fs::write(
            &path,
            "# route() mention\nfn route(a, b, c):\n    return a\nsay route(1, 2, 3)\n",
        )
        .unwrap();
        let result = validate_source_file(&path);
        let _ = std::fs::remove_file(&path);
        assert_eq!(
            result.expect("valid single file"),
            path.display().to_string()
        );
    }

    #[test]
    fn option_narrowing_binds_payload_at_runtime() {
        let source = "fn need_number(value: number) -> number:\n    return value\nlet maybe: option<number> = some(7)\nif is_some(maybe):\n    say need_number(maybe)\n";
        run_checked(source, Path::new(".")).expect("narrowed branch sees the payload value");
    }

    #[test]
    fn result_err_branch_keeps_wrapper_for_propagation() {
        // The Web scaffold idiom: `if is_err(checked): return checked`
        // must return the ResultErr itself, not the error payload.
        let source = "fn propagate():\n    let checked = err(\"invalid\")\n    if is_err(checked):\n        return checked\n    return ok(1)\nlet result = propagate()\nassert(is_err(result), \"is_err branch must return the ResultErr wrapper\")\n";
        run_checked(source, Path::new(".")).expect("error branch keeps the result wrapper");
    }

    #[test]
    fn result_ok_branch_keeps_wrapper_for_propagation() {
        // Symmetric with `is_err`: `if is_ok(checked): return checked`
        // must return the ResultOk itself, not the ok payload.
        let source = "fn propagate_ok():\n    let checked = ok(7)\n    if is_ok(checked):\n        return checked\n    return err(\"missing\")\nlet result = propagate_ok()\nassert(is_ok(result), \"is_ok branch must return the ResultOk wrapper\")\nassert(unwrap(result) == 7, \"ResultOk payload must be preserved\")\n";
        run_checked(source, Path::new(".")).expect("ok branch keeps the result wrapper");
    }

    #[test]
    fn result_ok_typed_boundaries_unwrap_payload() {
        // Narrowing still gives payload access where a payload type is
        // explicitly expected: typed parameter and typed let.
        let source = "fn need_number(value: number) -> number:\n    return value\nlet checked: result<number, text> = ok(7)\nif is_ok(checked):\n    let payload: number = checked\n    assert(payload == 7, \"typed let must see the ok payload\")\n    assert(need_number(checked) == 7, \"typed parameter must see the ok payload\")\n";
        run_checked(source, Path::new(".")).expect("typed boundaries unwrap the ok payload");
    }

    #[test]
    fn result_ok_narrowing_types_ok_payload_only() {
        let source = "let checked: result<number, text> = ok(7)\nif is_ok(checked):\n    let payload: number = checked\n    say payload\n";
        validate_function_calls(source, Path::new("main.zp"), &HashMap::new())
            .expect("is_ok narrows result<number, text> to number");
    }

    #[test]
    fn result_two_argument_annotation_in_signatures() {
        // `result<T, E>` must be accepted in parameter and return
        // annotations, not only in `let` annotations.
        let source = "fn load() -> result<number, text>:\n    return ok(7)\nfn describe(value: result<number, text>) -> text:\n    if is_ok(value):\n        return \"ok\"\n    return \"err\"\nlet checked: result<number, text> = load()\nassert(describe(checked) == \"ok\", \"result<number, text> signature must be accepted\")\nlet failed: result<number, text> = err(\"missing\")\nassert(describe(failed) == \"err\", \"error payload must match the second type argument\")\n";
        run_checked(source, Path::new("."))
            .expect("result<number, text> parameter and return annotations");
    }

    #[test]
    fn explicit_generic_call_is_statically_validated() {
        // Explicit type arguments pin the substitution in the
        // Rust static checker (owned b2 parity). Previously the
        // call scan found an empty callee name before '(' and
        // explicit calls skipped validation entirely: conflicts,
        // arity, and argument types all passed `zepa check`.
        let valid = "fn identity<T>(value: T) -> T:\n    return value\nlet result: number = identity<number>(42)\nlet nested: list<number> = identity<list<number>>([1])\n";
        validate_function_calls(valid, Path::new("main.zp"), &HashMap::new())
            .expect("explicit generic call with agreeing argument");
        // Pinned T=text against a number argument.
        let conflict =
            "fn identity<T>(value: T) -> T:\n    return value\nlet result = identity<text>(42)\n";
        let error = validate_function_calls(conflict, Path::new("main.zp"), &HashMap::new())
            .expect_err("explicit conflict must be rejected");
        assert!(
            error.contains("argument 'value' for 'identity' expects text, got number"),
            "{error}"
        );
        assert!(error.contains(":3:14:"), "{error}");
        // Partial explicit list without a default for the
        // remainder: rejected (generic defaults fill only
        // defaulted parameters).
        let partial = "fn pair<T, U>(left: T, right: U) -> T:\n    return left\nlet result = pair<number>(1, \"x\")\n";
        let error = validate_function_calls(partial, Path::new("main.zp"), &HashMap::new())
            .expect_err("partial explicit type arguments must be rejected");
        assert!(
            error.contains("function 'pair' expects 2 type arguments, got 1"),
            "{error}"
        );
        // Explicit arguments on a non-generic callee expect 0.
        let non_generic =
            "fn plain(value: number) -> number:\n    return value\nlet result = plain<number>(1)\n";
        let error = validate_function_calls(non_generic, Path::new("main.zp"), &HashMap::new())
            .expect_err("explicit arguments on non-generic callee must be rejected");
        assert!(
            error.contains("function 'plain' expects 0 type arguments, got 1"),
            "{error}"
        );
        // Unknown explicit type name.
        let unknown =
            "fn identity<T>(value: T) -> T:\n    return value\nlet result = identity<banana>(42)\n";
        let error = validate_function_calls(unknown, Path::new("main.zp"), &HashMap::new())
            .expect_err("unknown explicit type argument must be rejected");
        assert!(
            error.contains("unknown type annotation 'banana'"),
            "{error}"
        );
        // The pinned return type flows into let checking.
        let signatures = collect_static_signatures(
            "fn identity<T>(value: T) -> T:\n    return value\n",
            &HashMap::new(),
        )
        .expect("signatures");
        assert_eq!(
            static_expr_type("identity<number>(42)", &HashMap::new(), &signatures).as_deref(),
            Some("number")
        );
        // A real comparison after an explicit call still types
        // as bool; the type-argument brackets are not operators.
        assert_eq!(
            static_expr_type("identity<number>(42) < 100", &HashMap::new(), &signatures).as_deref(),
            Some("bool")
        );
        let wrong_let = "fn identity<T>(value: T) -> T:\n    return value\nlet result: text = identity<number>(42)\n";
        let error = validate_function_calls(wrong_let, Path::new("main.zp"), &HashMap::new())
            .expect_err("explicit return type must check against the let annotation");
        assert!(
            error.contains("variable 'result' expects text, got number"),
            "{error}"
        );
        // Generic method with explicit type arguments.
        let method = "class Box:\n    fn id<T>(self, value: T) -> T:\n        return value\nlet box = new(\"Box\")\nlet result: text = box.id<text>(\"s\")\n";
        validate_function_calls(method, Path::new("main.zp"), &HashMap::new())
            .expect("explicit generic method call");
        let method_conflict = "class Box:\n    fn id<T>(self, value: T) -> T:\n        return value\nlet box = new(\"Box\")\nlet result = box.id<text>(7)\n";
        let error = validate_function_calls(method_conflict, Path::new("main.zp"), &HashMap::new())
            .expect_err("explicit generic method conflict must be rejected");
        assert!(error.contains("expects text, got number"), "{error}");
    }

    #[test]
    fn function_local_class_is_scoped_to_defining_function() {
        // A class declared inside a function registers in that
        // function's scope: usable there (methods and field
        // defaults capture the defining frame), each call
        // re-registers with its own capture, returned instances
        // keep their fields, and the name is not visible after
        // the function returns. Known residual: method dispatch
        // keys on the class name in the caller's function map,
        // so a returned instance's methods do not resolve
        // outside the defining function yet (needs per-instance
        // class identity; see mega-12 report).
        let output = run_source(
            "fn make(seed):\n    class Local:\n        public let value = seed\n        fn get(self):\n            return self.value\n    let local = new(\"Local\")\n    say local.get()\n    return local\nlet first = make(41)\nlet second = make(99)\nsay first.value\nsay second.value\n",
        )
        .expect("function-local class should run");
        assert_eq!(output, "41\n99\n41\n99\n");
        let error = run_source(
            "fn make():\n    class Local:\n        fn get(self):\n            return 1\n    return new(\"Local\")\nlet made = make()\nsay made.get()\n",
        )
        .expect_err("escaping local-class method is a known residual");
        assert!(error.contains("undefined method: Local.get"), "{error}");
        let error = run_source(
            "fn make():\n    class Local:\n        public let value = 1\n    return new(\"Local\")\nlet made = make()\nlet leaked = new(\"Local\")\n",
        )
        .expect_err("local class must not leak to module scope");
        assert!(error.contains("Local"), "{error}");
        // A local class shadows a same-named top-level class
        // inside the function without replacing it outside.
        let output = run_source(
            "class Box:\n    public let value = 1\nfn make():\n    class Box:\n        public let value = 2\n    return new(\"Box\")\nlet inner = make()\nlet outer = new(\"Box\")\nsay inner.value\nsay outer.value\n",
        )
        .expect("local class shadowing should run");
        assert_eq!(output, "2\n1\n");
    }

    #[test]
    fn signature_diagnostic_column_points_at_header() {
        // Indented (method) headers report their own column, not
        // column 1 (diagnostics span parity leftover).
        let source = "class Box:\n    fn bad(value: banana) -> number:\n        return 1\n";
        let error = validate_function_signatures(source, Path::new("main.zp"))
            .expect_err("unknown annotation must be rejected");
        assert!(error.contains(":2:5:"), "{error}");
        assert!(
            error.contains("unknown type annotation 'banana'"),
            "{error}"
        );
    }

    #[test]
    fn generic_defaults_fill_unbound_and_partial_explicit() {
        // Default applies when inference leaves the parameter
        // unbound (return-only U), inference wins when an argument
        // determines it, and a partial explicit list fills the rest
        // from defaults. The pinned/defaulted return type flows
        // into let checking.
        let valid = "fn wrap<T, U = text>(value: T, fallback: U = \"x\") -> U:\n    return fallback\nlet a: text = wrap(1)\nlet b: bool = wrap(1, true)\nfn pair<T, U = text>(left: T, right: U) -> U:\n    return right\nlet c: text = pair<number>(1, \"x\")\nlet d: bool = pair(1, true)\n";
        validate_function_calls(valid, Path::new("main.zp"), &HashMap::new())
            .expect("generic defaults: unbound fill, partial explicit, inference wins");
        // Defaulted return type is checked, not ignored.
        let wrong = "fn wrap<T, U = text>(value: T, fallback: U = \"x\") -> U:\n    return fallback\nlet a: number = wrap(1)\n";
        let error = validate_function_calls(wrong, Path::new("main.zp"), &HashMap::new())
            .expect_err("defaulted return type must reach let checking");
        assert!(error.contains("text"), "{error}");
        // Partial explicit list whose remainder has no default
        // keeps the established arity diagnostic.
        let partial = "fn pair<T, U>(left: T, right: U) -> T:\n    return left\nlet result = pair<number>(1, \"x\")\n";
        let error = validate_function_calls(partial, Path::new("main.zp"), &HashMap::new())
            .expect_err("partial explicit without default must be rejected");
        assert!(
            error.contains("function 'pair' expects 2 type arguments, got 1"),
            "{error}"
        );
        // Too many explicit arguments still fail closed.
        let too_many = "fn identity<T = number>(value: T) -> T:\n    return value\nlet result = identity<number, text>(42)\n";
        let error = validate_function_calls(too_many, Path::new("main.zp"), &HashMap::new())
            .expect_err("excess explicit type arguments must be rejected");
        assert!(
            error.contains("function 'identity' expects 1 type arguments, got 2"),
            "{error}"
        );
    }

    #[test]
    fn generic_substitution_bridges_result_arities() {
        let type_params = vec!["T".to_string(), "E".to_string()];
        // Two-argument expectation, one-argument actual (the shape
        // `ok()`/`err()` inference produces): the shared argument
        // binds, the unshared one stays unbound.
        let mut bindings = HashMap::new();
        assert!(infer_generic_substitution(
            "result<T, E>",
            "result<number>",
            &type_params,
            &mut bindings,
            0,
        ));
        assert_eq!(bindings.get("T").map(String::as_str), Some("number"));
        assert!(!bindings.contains_key("E"));
        // Legacy one-argument expectation, two-argument actual.
        let mut bindings = HashMap::new();
        assert!(infer_generic_substitution(
            "result<T>",
            "result<number, text>",
            &type_params,
            &mut bindings,
            0,
        ));
        assert_eq!(bindings.get("T").map(String::as_str), Some("number"));
        // Other wrappers keep exact-arity matching.
        let mut bindings = HashMap::new();
        assert!(!infer_generic_substitution(
            "option<T>",
            "option<number, text>",
            &type_params,
            &mut bindings,
            0,
        ));
        // Result arities outside 1..=2 never bridge.
        let mut bindings = HashMap::new();
        assert!(!infer_generic_substitution(
            "result<T, E, bool>",
            "result<number>",
            &type_params,
            &mut bindings,
            0,
        ));
    }

    #[test]
    fn generic_result_two_argument_parameter_accepts_ok_value() {
        // `ok(7)` infers as one-argument `result<number>` statically
        // and at runtime; a generic `result<T, text>` parameter must
        // still bind `T = number` instead of failing substitution.
        let source = "fn keep_result<T>(value: result<T, text>) -> result<T, text>:\n    return value\nlet checked: result<number, text> = keep_result(ok(7))\nassert(is_ok(checked), \"generic result parameter must keep the ok wrapper\")\nassert(unwrap(checked) == 7, \"generic result parameter must keep the ok payload\")\n";
        run_checked(source, Path::new("."))
            .expect("generic result<T, text> parameter accepts ok(7)");
    }

    #[test]
    fn generic_substitution_any_binding_is_tentative() {
        let type_params = vec!["T".to_string()];
        // `option_none()` infers `option<any>`: the `any` must not
        // pin `T`, so a later concrete actual still binds.
        let mut bindings = HashMap::new();
        assert!(infer_generic_substitution(
            "option<T>",
            "option<any>",
            &type_params,
            &mut bindings,
            0,
        ));
        assert!(infer_generic_substitution(
            "T",
            "number",
            &type_params,
            &mut bindings,
            0,
        ));
        assert_eq!(bindings.get("T").map(String::as_str), Some("number"));
        // Concrete first: a later `any` keeps the concrete binding.
        let mut bindings = HashMap::new();
        assert!(infer_generic_substitution(
            "T",
            "number",
            &type_params,
            &mut bindings,
            0,
        ));
        assert!(infer_generic_substitution(
            "list<T>",
            "list<any>",
            &type_params,
            &mut bindings,
            0,
        ));
        assert_eq!(bindings.get("T").map(String::as_str), Some("number"));
        // Two different concrete actuals still conflict.
        let mut bindings = HashMap::new();
        assert!(infer_generic_substitution(
            "T",
            "number",
            &type_params,
            &mut bindings,
            0,
        ));
        assert!(!infer_generic_substitution(
            "T",
            "text",
            &type_params,
            &mut bindings,
            0,
        ));
    }

    #[test]
    fn generic_pick_accepts_option_none_and_empty_list() {
        // The element type comes from the concrete argument, not
        // from `option_none()` / `[]`, in either argument order.
        let source = "fn pick<T>(first: option<T>, second: T) -> T:\n    return second\nassert(pick(option_none(), 7) == 7, \"option_none must not pin T to any\")\nfn first_or<T>(items: list<T>, fallback: T) -> T:\n    return fallback\nassert(first_or([], 7) == 7, \"empty list must not pin T to any\")\nfn fallback_first<T>(fallback: T, items: list<T>) -> T:\n    return fallback\nassert(fallback_first(7, []) == 7, \"concrete binding must survive a later empty list\")\n";
        run_checked(source, Path::new(".")).expect("generic any bindings are tentative");
    }

    #[test]
    fn empty_list_takes_context_type_but_heterogeneous_does_not() {
        // `[]` and `[1, "wrong"]` both infer `list<any>`; only the
        // empty literal may take the element type its context fixes.
        let valid = "let numbers: list<number> = []\nfn first_or<T>(items: list<T>, fallback: T) -> T:\n    return fallback\nlet picked: number = first_or([], 7)\nlet other: number = first_or([1, 2], 7)\nnumbers = []\n";
        validate_function_calls(valid, Path::new("main.zp"), &HashMap::new())
            .expect("empty list takes the context element type");
        let returns = "fn empty() -> list<number>:\n    return []\n";
        validate_function_returns(returns, Path::new("main.zp"))
            .expect("returned empty list takes the declared element type");
        let invalid_let = "let numbers: list<number> = [1, \"wrong\"]\n";
        let error = validate_function_calls(invalid_let, Path::new("main.zp"), &HashMap::new())
            .expect_err("heterogeneous literal must not pass as list<number>");
        assert!(
            error.contains("expects list<number>, got list<any>"),
            "{error}"
        );
        let invalid_arg = "fn first_or<T>(items: list<T>, fallback: T) -> T:\n    return fallback\nlet picked: number = first_or([1, \"wrong\"], 7)\n";
        validate_function_calls(invalid_arg, Path::new("main.zp"), &HashMap::new())
            .expect_err("heterogeneous argument must not pass as list<number>");
        let invalid_return = "fn bad() -> list<number>:\n    return [1, \"wrong\"]\n";
        validate_function_returns(invalid_return, Path::new("main.zp"))
            .expect_err("heterogeneous return must not pass as list<number>");
    }

    #[test]
    fn empty_map_takes_context_type_but_heterogeneous_does_not() {
        // Mirror of the empty-list rule: `{}` may take the value
        // type its context fixes; `{"a": 1, "b": "x"}` infers
        // `map<text,any>` (every entry counts, not just the
        // first) and must not pass as `map<text,number>`.
        let valid = "let scores: map<text,number> = {}\nlet other: map<text,number> = {\"a\": 1, \"b\": 2}\nscores = {}\n";
        validate_function_calls(valid, Path::new("main.zp"), &HashMap::new())
            .expect("empty and homogeneous maps take the context value type");
        let returns = "fn empty() -> map<text,number>:\n    return {}\n";
        validate_function_returns(returns, Path::new("main.zp"))
            .expect("returned empty map takes the declared value type");
        let invalid_let = "let scores: map<text,number> = {\"a\": 1, \"b\": \"wrong\"}\n";
        let error = validate_function_calls(invalid_let, Path::new("main.zp"), &HashMap::new())
            .expect_err("heterogeneous map must not pass as map<text,number>");
        assert!(
            error.contains("expects map<text,number>, got map<text,any>"),
            "{error}"
        );
        let invalid_return =
            "fn bad() -> map<text,number>:\n    return {\"a\": 1, \"b\": \"wrong\"}\n";
        validate_function_returns(invalid_return, Path::new("main.zp"))
            .expect_err("heterogeneous map return must not pass");
    }

    #[test]
    fn nested_map_index_infers_full_value_type() {
        // Indexing `map<text,map<text,number>>` must yield the
        // whole inner `map<text,number>`, not a comma-truncated
        // fragment.
        let source = "fn need_map(value: map<text,number>) -> number:\n    return value[\"a\"]\nfn pick(table: map<text,map<text,number>>) -> number:\n    return need_map(table[\"row\"])\n";
        validate_function_returns(source, Path::new("main.zp"))
            .expect("nested map index keeps the full value type");
        validate_function_calls(source, Path::new("main.zp"), &HashMap::new())
            .expect("nested map index argument type matches");
    }

    #[test]
    fn parameters_are_in_scope_for_call_checking() {
        // A parameter argument must type from its annotation:
        // generic substitution binds from it, and a plain
        // mismatch is caught statically.
        let valid = "fn id<T>(x: T) -> T:\n    return x\nfn outer(n: number) -> number:\n\n    return id(n)\n";
        validate_function_calls(valid, Path::new("main.zp"), &HashMap::new())
            .expect("generic call binds T from the parameter type");
        let invalid = "fn need_text(s: text) -> text:\n    return s\nfn outer(n: number):\n    say need_text(n)\n";
        let error = validate_function_calls(invalid, Path::new("main.zp"), &HashMap::new())
            .expect_err("parameter mismatch must be caught statically");
        assert!(error.contains("expects text, got number"), "{error}");
    }

    #[test]
    fn generic_methods_and_named_arguments_type_check() {
        // Generic method: `public fn` header must be visible to the
        // static checker and the runtime must keep its type params
        // (previously dropped at class registration, so the call
        // failed at runtime despite static acceptance).
        let method = "class Box:\n    public fn id<T>(self, x: T) -> T:\n        return x\nlet box = new(\"Box\")\nlet n = box.id(7)\nsay n\n";
        validate_function_calls(method, Path::new("main.zp"), &HashMap::new())
            .expect("generic method call type-checks");
        run_checked(method, Path::new(".")).expect("generic method runs");
        let bad_method = "class Box:\n    public fn keep<T>(self, a: T, b: T) -> T:\n        return a\nlet box = new(\"Box\")\nlet n = box.keep(1, \"wrong\")\n";
        validate_function_calls(bad_method, Path::new("main.zp"), &HashMap::new())
            .expect_err("inconsistent generic method substitution is rejected");

        // Named arguments bind by name: reordered generic call
        // infers the same substitution, mismatches are caught on
        // the named parameter, and a defaulted parameter may be
        // skipped.
        let named = "fn pair<T>(a: T, b: text) -> T:\n    return a\nlet n = pair(b = \"x\", a = 1)\nfn greet(name: text = \"World\", punct: text = \"!\") -> text:\n    return name + punct\nlet g = greet(punct = \"?\")\n";
        validate_function_calls(named, Path::new("main.zp"), &HashMap::new())
            .expect("reordered named arguments type-check");
        for (source, needle) in [
            (
                "fn pair<T>(a: T, b: text) -> T:\n    return a\nlet n = pair(b = 2, a = 1)\n",
                "argument 'b' for 'pair' expects text, got number",
            ),
            (
                "fn add(a: number, b: number) -> number:\n    return a + b\nlet n = add(zzz = 1, aaa = 2)\n",
                "unknown named argument: aaa",
            ),
            (
                "fn add(a: number, b: number) -> number:\n    return a + b\nlet n = add(a = 1, a = 2)\n",
                "duplicate named argument: a",
            ),
            (
                "fn add(a: number, b: number = 2) -> number:\n    return a + b\nlet n = add(b = 1, 2)\n",
                "positional argument cannot follow a named argument",
            ),
            (
                "fn add(a: number, b: number = 2) -> number:\n    return a + b\nlet n = add(b = 1)\n",
                "missing required argument: a",
            ),
        ] {
            let error = validate_function_calls(source, Path::new("main.zp"), &HashMap::new())
                .expect_err("invalid named call must be rejected statically");
            assert!(error.contains(needle), "{error}");
        }
    }

    #[test]
    fn method_field_and_nominal_types_infer_statically() {
        // Method-call return, field annotation, `self`, inheritance,
        // generic method substitution, and nominal `new(...)` types
        // all resolve in assignment and return position (next-17/18
        // residual: `box.id(7)` used to type unknown statically).
        let valid = "class Point:\n    public let x: number = 1\n    public let label = \"p\"\n    fn get_x(self) -> number:\n        return self.x\n    fn describe(self) -> text:\n        return self.label\nclass Child extends Point:\n    fn twice(self) -> number:\n        return self.get_x() * 2\nclass Box:\n    public fn id<T>(self, value: T) -> T:\n        return value\nlet p = new(\"Point\")\nlet px: number = p.x\nlet gx: number = p.get_x()\nlet d: text = p.describe()\nlet c = new(\"Child\")\nlet cx: number = c.x\nlet t: number = c.twice()\nlet box = new(\"Box\")\nlet n: number = box.id(7)\nlet held: object = p\nfn read(point: object) -> number:\n    return 1\nlet m: number = read(p)\n";
        validate_function_calls(valid, Path::new("main.zp"), &HashMap::new())
            .expect("method/field/nominal types check");
        validate_function_returns(valid, Path::new("main.zp"))
            .expect("self field/method returns check");
        run_checked(valid, Path::new(".")).expect("valid program runs");

        for (source, needle) in [
            // Field type is enforced, not unknown.
            (
                "class Point:\n    let x: number = 1\nlet p = new(\"Point\")\nlet s: text = p.x\n",
                "variable 's' expects text, got number",
            ),
            // Method return type is enforced in assignment position.
            (
                "class Point:\n    fn get_x(self) -> number:\n        return 1\nlet p = new(\"Point\")\nlet s: text = p.get_x()\n",
                "variable 's' expects text, got number",
            ),
            // Generic method return substitutes from the argument.
            (
                "class Box:\n    public fn id<T>(self, value: T) -> T:\n        return value\nlet box = new(\"Box\")\nlet s: text = box.id(7)\n",
                "variable 's' expects text, got number",
            ),
            // Nominal reassignment from another class mismatches.
            (
                "class Point:\n    let x: number = 1\nclass Other:\n    let x: number = 2\nlet p = new(\"Point\")\np = new(\"Other\")\n",
                "variable 'p' expects Point, got Other",
            ),
        ] {
            let error = validate_function_calls(source, Path::new("main.zp"), &HashMap::new())
                .expect_err("mismatched member/nominal type must be rejected");
            assert!(error.contains(needle), "{error}");
        }
    }

    #[test]
    fn same_named_methods_resolve_per_receiver_class() {
        // Signature name-only collision: two classes with different
        // `value` methods must each validate/infer against their own
        // class instead of last-declared-wins.
        let valid = "class Num:\n    fn value(self, scale: number) -> number:\n        return scale\nclass Txt:\n    fn value(self, label: text) -> text:\n        return label\nlet a = new(\"Num\")\nlet b = new(\"Txt\")\nlet n: number = a.value(2)\nlet t: text = b.value(\"x\")\n";
        validate_function_calls(valid, Path::new("main.zp"), &HashMap::new())
            .expect("each receiver resolves its own method");
        run_checked(valid, Path::new(".")).expect("collision program runs");
        let invalid = "class Num:\n    fn value(self, scale: number) -> number:\n        return scale\nclass Txt:\n    fn value(self, label: text) -> text:\n        return label\nlet a = new(\"Num\")\nlet n = a.value(\"wrong\")\n";
        let error = validate_function_calls(invalid, Path::new("main.zp"), &HashMap::new())
            .expect_err("wrong-class argument type must be rejected");
        assert!(
            error.contains("argument 'scale' for 'value' expects number, got text"),
            "{error}"
        );
        // Spaced annotations check like compact ones everywhere.
        let spaced = "fn total(values: list < number >) -> list < number >:\n    return values\nlet xs: list < number > = total([1, 2])\n";
        validate_function_signatures(spaced, Path::new("main.zp"))
            .expect("spaced signature annotations are known types");
        validate_function_calls(spaced, Path::new("main.zp"), &HashMap::new())
            .expect("spaced annotations type-check");
        validate_function_returns(spaced, Path::new("main.zp"))
            .expect("spaced return annotation matches");
    }

    #[test]
    fn unary_and_comparison_returns_infer() {
        let source = "fn neg() -> number:\n    return -1\nfn cmp() -> bool:\n    return 1 < 2\nfn eq() -> bool:\n    return \"a\" == \"b\"\nfn inv(flag: bool) -> bool:\n    return not flag\n";
        validate_function_returns(source, Path::new("main.zp"))
            .expect("unary/comparison expressions infer number/bool");
    }

    #[test]
    fn or_narrowing_requires_every_disjunct_to_guard() {
        // `is_some(m) or flag` can enter the branch with `m`
        // still none, so `m` must not narrow there; the
        // all-guards form still narrows.
        let unsound = "let m: option<number> = option_none()\nlet flag: bool = true\nif is_some(m) or flag:\n    let n: number = m\n";
        validate_function_calls(unsound, Path::new("main.zp"), &HashMap::new())
            .expect_err("non-guard disjunct must not narrow");
        let sound = "let m: option<number> = some(7)\nif is_some(m) or is_some(m):\n    let n: number = m\n";
        validate_function_calls(sound, Path::new("main.zp"), &HashMap::new())
            .expect("all-guard disjunction narrows");
    }

    #[test]
    fn wraps_runtime_string_errors_as_typed_errors() {
        let error =
            run_checked("say missing_name", Path::new(".")).expect_err("unknown names must fail");
        assert_eq!(error.kind(), "NameError");
        assert!(error.message().contains("undefined variable"));
    }
}
