use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};

use serde_json::{json, Value as JsonValue};

use crate::ast::{BinaryOp, CallArg, Expr, Literal, Program, Spanned, Stmt, UnaryOp};
use crate::lexer::{tokenize_with_spans, SpannedToken, Token};
use crate::{read_limited_text, ZepaResult};

pub(crate) const TOKEN_SCHEMA_VERSION: u32 = 1;
pub(crate) const DIAGNOSTIC_SCHEMA_VERSION: u32 = 1;
pub(crate) const AST_SCHEMA_VERSION: u32 = 1;
pub(crate) const TYPED_IR_SCHEMA_VERSION: u32 = 1;

pub(crate) fn status_json() -> String {
    let mut schemas = BTreeMap::new();
    schemas.insert("ast", 1);
    schemas.insert("diagnostic", DIAGNOSTIC_SCHEMA_VERSION);
    schemas.insert("lockfile", 1);
    schemas.insert("manifest", 1);
    schemas.insert("token", TOKEN_SCHEMA_VERSION);
    schemas.insert("typed_ir", TYPED_IR_SCHEMA_VERSION);
    json!({
        "bootstrap_stage": "B0",
        "compiler_version": env!("CARGO_PKG_VERSION"),
        "language_version": env!("CARGO_PKG_VERSION"),
        "reference_owner": "native Rust implementation",
        "schemas": schemas,
        "self_hosted": false,
        "stdlib_version": env!("CARGO_PKG_VERSION")
    })
    .to_string()
}

pub(crate) fn driver_status_json() -> String {
    let seed = crate::env_compat::env_var_os("ZEPA_BOOTSTRAP_BIN")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_file())
        .map(|path| path.to_string_lossy().replace('\\', "/"));
    json!({
        "contract_id": "ZEPA-COMPILER-DRIVER",
        "contract_schema_version": 1,
        "contract_status": "candidate",
        "delegation_ready": false,
        "driver_source": "bootstrap/b4/compiler_driver.zp",
        "full_language_owner": "native Rust implementation",
        "seed": seed,
        "seed_required": true,
        "self_hosted": false,
        "status": "candidate_driver_boundary",
        "supported_commands": ["check", "build", "run", "test"]
    })
    .to_string()
}

pub(crate) fn tokens_json(path: &Path) -> ZepaResult<String> {
    let source = read_limited_text(path, "bootstrap source read")
        .map_err(crate::diagnostics::ZepaError::from_message)?;
    let tokens =
        tokenize_with_spans(&source).map_err(crate::diagnostics::ZepaError::from_message)?;
    let mut artifact = BTreeMap::new();
    artifact.insert("kind", json!("zepa.token_stream"));
    artifact.insert("schema_version", json!(TOKEN_SCHEMA_VERSION));
    artifact.insert("source_name", json!(path.to_string_lossy()));
    artifact.insert(
        "tokens",
        JsonValue::Array(tokens.iter().map(token_json).collect()),
    );
    serde_json::to_string(&artifact).map_err(|error| {
        crate::diagnostics::ZepaError::from_message(format!(
            "bootstrap token encoding failed: {error}"
        ))
    })
}

pub(crate) fn ast_json(path: &Path) -> ZepaResult<String> {
    let source = read_limited_text(path, "bootstrap source read")
        .map_err(crate::diagnostics::ZepaError::from_message)?;
    let program =
        crate::ast::parse_program(&source).map_err(crate::diagnostics::ZepaError::from_message)?;
    let mut artifact = BTreeMap::new();
    artifact.insert("ast", program_json(&program));
    artifact.insert("kind", json!("zepa.ast"));
    artifact.insert("schema_version", json!(AST_SCHEMA_VERSION));
    artifact.insert("source_name", json!(path.to_string_lossy()));
    serde_json::to_string(&artifact).map_err(|error| {
        crate::diagnostics::ZepaError::from_message(format!(
            "bootstrap AST encoding failed: {error}"
        ))
    })
}

pub(crate) fn typed_ir_json(path: &Path) -> ZepaResult<String> {
    let source = read_limited_text(path, "bootstrap source read")
        .map_err(crate::diagnostics::ZepaError::from_message)?;
    let program =
        crate::ast::parse_program(&source).map_err(crate::diagnostics::ZepaError::from_message)?;
    let mut artifact = BTreeMap::new();
    artifact.insert("ir", typed_ir_program(&program));
    artifact.insert("kind", json!("zepa.typed_ir"));
    artifact.insert("reference_only", json!(true));
    artifact.insert("schema_version", json!(TYPED_IR_SCHEMA_VERSION));
    artifact.insert("source_name", json!(path.to_string_lossy()));
    serde_json::to_string(&artifact).map_err(|error| {
        crate::diagnostics::ZepaError::from_message(format!(
            "bootstrap typed IR encoding failed: {error}"
        ))
    })
}

#[derive(Clone, Default)]
struct FnSig {
    type_params: Vec<String>,
    params: Vec<(String, Option<String>)>,
    return_type: Option<String>,
    is_async: bool,
}

#[derive(Clone, Default)]
struct ClassInfo {
    base: Option<String>,
    fields: HashMap<String, String>,
    methods: HashMap<String, FnSig>,
}

/// Sequential variable environment plus the declaration-order
/// independent function/class registries used by typed-IR inference.
/// Nested blocks clone the environment so inner declarations and
/// assignments never leak into the enclosing scope.
#[derive(Clone, Default)]
struct TypedIrEnv {
    variables: HashMap<String, String>,
    functions: HashMap<String, FnSig>,
    classes: HashMap<String, ClassInfo>,
}

fn fn_sig(
    type_params: &[String],
    params: &[(String, Option<String>, Option<String>)],
    return_type: &Option<String>,
    is_async: bool,
) -> FnSig {
    FnSig {
        type_params: type_params.to_vec(),
        params: params
            .iter()
            .map(|(name, annotation, _)| (name.clone(), annotation.clone()))
            .collect(),
        return_type: return_type.clone(),
        is_async,
    }
}

/// Register every function/class signature before inference so calls
/// resolve regardless of declaration order (matching the previous
/// top-level function-return collection, now including nested
/// functions, class fields, and methods). Unannotated field types
/// are inferred in declaration order with `self` bound, so a later
/// field default may read an earlier field through `self`.
fn collect_typed_ir_declarations(program: &Program, env: &mut TypedIrEnv) {
    for statement in &program.statements {
        match &statement.node {
            Stmt::Function {
                name,
                type_params,
                params,
                return_type,
                body,
                is_async,
                ..
            } => {
                env.functions.insert(
                    name.clone(),
                    fn_sig(type_params, params, return_type, *is_async),
                );
                collect_typed_ir_declarations(body, env);
            }
            Stmt::Class { name, base, body } => {
                let mut info = ClassInfo {
                    base: base.clone(),
                    ..ClassInfo::default()
                };
                for member in &body.statements {
                    match &member.node {
                        Stmt::Function {
                            name: method,
                            type_params,
                            params,
                            return_type,
                            is_async,
                            ..
                        } => {
                            info.methods.insert(
                                method.clone(),
                                fn_sig(type_params, params, return_type, *is_async),
                            );
                        }
                        Stmt::Declaration {
                            name: field,
                            annotation: Some(annotation),
                            ..
                        }
                        | Stmt::Field {
                            name: field,
                            annotation: Some(annotation),
                            ..
                        } => {
                            info.fields.insert(field.clone(), annotation.clone());
                        }
                        _ => {}
                    }
                }
                env.classes.insert(name.clone(), info);
                for member in &body.statements {
                    let (field, annotation, value) = match &member.node {
                        Stmt::Declaration {
                            name,
                            annotation,
                            value,
                            ..
                        }
                        | Stmt::Field {
                            name,
                            annotation,
                            value,
                            ..
                        } => (name, annotation, value),
                        _ => continue,
                    };
                    if annotation.is_none() {
                        let mut field_env = env.clone();
                        field_env.variables.insert("self".into(), name.clone());
                        let ty = inferred_expr_type(value, &field_env);
                        if let Some(info) = env.classes.get_mut(name) {
                            info.fields.insert(field.clone(), ty);
                        }
                    }
                }
                collect_typed_ir_declarations(body, env);
            }
            Stmt::If {
                then_branch,
                else_branch,
                ..
            } => {
                collect_typed_ir_declarations(then_branch, env);
                if let Some(else_branch) = else_branch {
                    collect_typed_ir_declarations(else_branch, env);
                }
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => {
                collect_typed_ir_declarations(body, env);
            }
            Stmt::TryCatch {
                body, catch_body, ..
            } => {
                collect_typed_ir_declarations(body, env);
                collect_typed_ir_declarations(catch_body, env);
            }
            _ => {}
        }
    }
}

fn typed_ir_program(program: &Program) -> JsonValue {
    let mut env = TypedIrEnv::default();
    collect_typed_ir_declarations(program, &mut env);
    let nodes = typed_ir_block(program, &mut env, true, None);
    obj(vec![("nodes", JsonValue::Array(nodes))])
}

/// Serialize one block as typed-IR nodes. `top_level` nodes keep the
/// historical `ir_schema_version` marker; nested nodes gain only
/// `inferred_type` on declarations/assignments/fields, so existing
/// exact-match fixtures for annotated/generic programs stay stable.
fn typed_ir_block(
    program: &Program,
    env: &mut TypedIrEnv,
    top_level: bool,
    self_class: Option<&str>,
) -> Vec<JsonValue> {
    let mut nodes = Vec::new();
    for statement in &program.statements {
        nodes.push(typed_ir_statement(statement, env, top_level, self_class));
        match &statement.node {
            Stmt::Declaration {
                name,
                annotation,
                value,
                ..
            }
            | Stmt::Field {
                name,
                annotation,
                value,
                ..
            } => {
                let ty = annotation
                    .clone()
                    .unwrap_or_else(|| inferred_expr_type(value, env));
                env.variables.insert(name.clone(), ty);
            }
            Stmt::Assignment { name, value } => {
                let ty = inferred_expr_type(value, env);
                if ty != "unknown" {
                    env.variables.insert(name.clone(), ty);
                }
            }
            _ => {}
        }
    }
    nodes
}

fn typed_ir_nested(program: &Program, env: &TypedIrEnv) -> JsonValue {
    let mut scoped = env.clone();
    obj(vec![(
        "statements",
        JsonValue::Array(typed_ir_block(program, &mut scoped, false, None)),
    )])
}

fn typed_ir_statement(
    statement: &Spanned<Stmt>,
    env: &TypedIrEnv,
    top_level: bool,
    self_class: Option<&str>,
) -> JsonValue {
    let mut fields = match stmt_json(statement) {
        JsonValue::Object(fields) => fields,
        _ => unreachable!("statement serializer must return an object"),
    };
    match &statement.node {
        Stmt::Declaration {
            annotation, value, ..
        }
        | Stmt::Field {
            annotation, value, ..
        } => {
            fields.insert(
                "inferred_type".into(),
                json!(annotation
                    .clone()
                    .unwrap_or_else(|| inferred_expr_type(value, env))),
            );
        }
        Stmt::Assignment { value, .. } => {
            fields.insert(
                "inferred_type".into(),
                json!(inferred_expr_type(value, env)),
            );
        }
        Stmt::Function { params, body, .. } => {
            let mut scoped = env.clone();
            if let Some(class) = self_class {
                scoped.variables.insert("self".into(), class.to_string());
            }
            for (name, annotation, _) in params {
                // Unannotated parameters shadow any outer binding of
                // the same name with `unknown` — except a method's
                // `self`, which keeps the enclosing class type.
                if name == "self" && self_class.is_some() && annotation.is_none() {
                    continue;
                }
                scoped.variables.insert(
                    name.clone(),
                    annotation.clone().unwrap_or_else(|| "unknown".into()),
                );
            }
            fields.insert(
                "body".into(),
                obj(vec![(
                    "statements",
                    JsonValue::Array(typed_ir_block(body, &mut scoped, false, None)),
                )]),
            );
        }
        Stmt::Class { name, body, .. } => {
            let mut scoped = env.clone();
            scoped.variables.insert("self".into(), name.clone());
            fields.insert(
                "body".into(),
                obj(vec![(
                    "statements",
                    JsonValue::Array(typed_ir_block(body, &mut scoped, false, Some(name))),
                )]),
            );
        }
        Stmt::If {
            then_branch,
            else_branch,
            ..
        } => {
            fields.insert("then_branch".into(), typed_ir_nested(then_branch, env));
            if let Some(else_branch) = else_branch {
                fields.insert("else_branch".into(), typed_ir_nested(else_branch, env));
            }
        }
        Stmt::While { body, .. } => {
            fields.insert("body".into(), typed_ir_nested(body, env));
        }
        Stmt::For {
            binding,
            iterable,
            body,
        } => {
            let mut scoped = env.clone();
            let iterable_ty = inferred_expr_type(iterable, env);
            let binding_ty = if let Some(element) = generic_payload(&iterable_ty, "list<") {
                element.to_string()
            } else if iterable_ty.starts_with("map<text,") || iterable_ty == "text" {
                "text".into()
            } else {
                "unknown".into()
            };
            scoped.variables.insert(binding.clone(), binding_ty);
            fields.insert(
                "body".into(),
                obj(vec![(
                    "statements",
                    JsonValue::Array(typed_ir_block(body, &mut scoped, false, None)),
                )]),
            );
        }
        Stmt::TryCatch {
            body,
            binding,
            catch_body,
        } => {
            fields.insert("body".into(), typed_ir_nested(body, env));
            // The catch binding carries the raised/error message text.
            let mut scoped = env.clone();
            scoped.variables.insert(binding.clone(), "text".into());
            fields.insert(
                "catch_body".into(),
                obj(vec![(
                    "statements",
                    JsonValue::Array(typed_ir_block(catch_body, &mut scoped, false, None)),
                )]),
            );
        }
        _ => {}
    }
    if top_level {
        fields.insert("ir_schema_version".into(), json!(TYPED_IR_SCHEMA_VERSION));
    }
    JsonValue::Object(fields)
}

fn homogeneous(types: &[String]) -> Option<String> {
    let first = types.first()?;
    if first == "unknown" || types.iter().any(|ty| ty != first) {
        return None;
    }
    Some(first.clone())
}

/// Split `list<T>` / `map<text,T>` payloads without truncating nested
/// generics at inner commas.
fn generic_payload<'a>(ty: &'a str, head: &str) -> Option<&'a str> {
    ty.strip_prefix(head)?.strip_suffix('>')
}

/// Split a generic argument list at top-level commas only.
fn split_type_arguments(inner: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    for (index, ch) in inner.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(inner[start..index].trim());
                start = index + 1;
            }
            _ => {}
        }
    }
    parts.push(inner[start..].trim());
    parts
}

/// Bind generic type parameters from argument types, mirroring the
/// static checker's structural substitution: `T`, `list<T>`,
/// `option<T>`, `result<T, E>`, and `map<K, V>` patterns recurse;
/// `any`/`unknown` arguments never pin a parameter, and a conflicting
/// second binding makes the whole substitution fail (`None`) rather
/// than guessing.
fn bind_type_params(
    pattern: &str,
    actual: &str,
    type_params: &[String],
    bindings: &mut HashMap<String, String>,
) -> bool {
    let pattern = pattern.trim();
    let actual = actual.trim();
    if type_params.iter().any(|param| param == pattern) {
        if actual == "unknown" || actual == "any" {
            return true;
        }
        return match bindings.get(pattern) {
            Some(existing) => existing == actual,
            None => {
                bindings.insert(pattern.to_string(), actual.to_string());
                true
            }
        };
    }
    let (Some(pattern_head), Some(actual_head)) = (pattern.find('<'), actual.find('<')) else {
        return true;
    };
    if pattern[..pattern_head] != actual[..actual_head]
        || !pattern.ends_with('>')
        || !actual.ends_with('>')
    {
        return true;
    }
    let pattern_args = split_type_arguments(&pattern[pattern_head + 1..pattern.len() - 1]);
    let actual_args = split_type_arguments(&actual[actual_head + 1..actual.len() - 1]);
    if pattern_args.len() != actual_args.len() {
        // `result<T>` and `result<T, E>` describe the same wrapper;
        // bind from the shared prefix only.
        if pattern[..pattern_head] != *"result" {
            return true;
        }
    }
    pattern_args
        .iter()
        .zip(actual_args.iter())
        .all(|(pattern_arg, actual_arg)| {
            bind_type_params(pattern_arg, actual_arg, type_params, bindings)
        })
}

fn substitute_type_params(ty: &str, bindings: &HashMap<String, String>) -> Option<String> {
    let ty = ty.trim();
    if let Some(bound) = bindings.get(ty) {
        return Some(bound.clone());
    }
    // A bare unbound type parameter (single uppercase-led identifier
    // that is not a known concrete type) must not leak into the IR.
    if !ty.contains('<')
        && ty.chars().next().is_some_and(|ch| ch.is_ascii_uppercase())
        && ty.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    {
        return None;
    }
    let Some(open) = ty.find('<') else {
        return Some(ty.to_string());
    };
    if !ty.ends_with('>') {
        return Some(ty.to_string());
    }
    let args = split_type_arguments(&ty[open + 1..ty.len() - 1]);
    let mut substituted = Vec::new();
    for arg in args {
        substituted.push(substitute_type_params(arg, bindings)?);
    }
    Some(format!("{}<{}>", &ty[..open], substituted.join(",")))
}

/// Infer a call's result type from a signature: bind generic
/// parameters from positional/named argument types (named arguments
/// bind by parameter name, `self` is skipped for methods), then
/// substitute into the return annotation. Async signatures yield
/// `future<T>` so `await` can unwrap them.
fn inferred_call_type(sig: &FnSig, args: &[CallArg], env: &TypedIrEnv, skip_self: bool) -> String {
    let Some(return_type) = &sig.return_type else {
        return "unknown".into();
    };
    let params: Vec<&(String, Option<String>)> = sig
        .params
        .iter()
        .skip(usize::from(
            skip_self && sig.params.first().is_some_and(|(n, _)| n == "self"),
        ))
        .collect();
    let mut bindings: HashMap<String, String> = HashMap::new();
    let mut positional = 0usize;
    for arg in args {
        let (param, value) = match arg {
            CallArg::Positional(value) => {
                let param = params.get(positional);
                positional += 1;
                (param, value)
            }
            CallArg::Named { name, value } => (
                params.iter().find(|(param_name, _)| param_name == name),
                value,
            ),
        };
        if let Some((_, Some(annotation))) = param {
            let actual = inferred_expr_type(value, env);
            if !bind_type_params(annotation, &actual, &sig.type_params, &mut bindings) {
                return "unknown".into();
            }
        }
    }
    match substitute_type_params(return_type, &bindings) {
        Some(ty) if sig.is_async => format!("future<{ty}>"),
        Some(ty) => ty,
        None => "unknown".into(),
    }
}

/// Look up a field or method through the class hierarchy.
fn class_member<'a>(env: &'a TypedIrEnv, class: &str, member: &str) -> Option<MemberKind<'a>> {
    let mut current = Some(class.to_string());
    let mut hops = 0;
    while let Some(name) = current {
        hops += 1;
        if hops > 64 {
            return None;
        }
        let info = env.classes.get(&name)?;
        if let Some(ty) = info.fields.get(member) {
            return Some(MemberKind::Field(ty.clone()));
        }
        if let Some(sig) = info.methods.get(member) {
            return Some(MemberKind::Method(sig));
        }
        current = info.base.clone();
    }
    None
}

enum MemberKind<'a> {
    Field(String),
    Method(&'a FnSig),
}

fn inferred_expr_type(expression: &Spanned<Expr>, env: &TypedIrEnv) -> String {
    let infer = |expr: &Spanned<Expr>| inferred_expr_type(expr, env);
    match &expression.node {
        Expr::Literal(Literal::Number(_)) => "number".into(),
        Expr::Literal(Literal::Text(_)) => "text".into(),
        Expr::Literal(Literal::Bool(_)) => "bool".into(),
        Expr::Literal(Literal::None) => "none".into(),
        Expr::List(values) => {
            let types: Vec<String> = values.iter().map(&infer).collect();
            match homogeneous(&types) {
                Some(element) => format!("list<{element}>"),
                None => "list<any>".into(),
            }
        }
        Expr::Map(entries) => {
            if entries.is_empty() {
                return "map<text,any>".into();
            }
            let keys_text = entries.iter().all(|(key, _)| infer(key) == "text");
            let types: Vec<String> = entries.iter().map(|(_, value)| infer(value)).collect();
            match (keys_text, homogeneous(&types)) {
                (true, Some(value)) => format!("map<text,{value}>"),
                (true, None) => "map<text,any>".into(),
                _ => "unknown".into(),
            }
        }
        Expr::Name(name) => env
            .variables
            .get(name)
            .cloned()
            .unwrap_or_else(|| "unknown".into()),
        Expr::Unary { op, value } => match op {
            UnaryOp::Not => "bool".into(),
            UnaryOp::Negate if infer(value) == "number" => "number".into(),
            UnaryOp::Negate => "unknown".into(),
        },
        Expr::Binary { left, op, right } => {
            let (left_ty, right_ty) = (infer(left), infer(right));
            match op {
                BinaryOp::Equal
                | BinaryOp::NotEqual
                | BinaryOp::Less
                | BinaryOp::Greater
                | BinaryOp::LessEqual
                | BinaryOp::GreaterEqual => "bool".into(),
                BinaryOp::And | BinaryOp::Or => {
                    if left_ty == "bool" && right_ty == "bool" {
                        "bool".into()
                    } else {
                        "unknown".into()
                    }
                }
                BinaryOp::Add if left_ty == right_ty && left_ty != "unknown" => left_ty,
                BinaryOp::Subtract
                | BinaryOp::Multiply
                | BinaryOp::Divide
                | BinaryOp::Remainder
                    if left_ty == "number" && right_ty == "number" =>
                {
                    "number".into()
                }
                _ => "unknown".into(),
            }
        }
        Expr::Conditional {
            then_branch,
            else_branch,
            ..
        } => {
            let (then_ty, else_ty) = (infer(then_branch), infer(else_branch));
            if then_ty == else_ty && then_ty != "unknown" {
                then_ty
            } else if then_ty == "none" && else_ty != "unknown" {
                format!("option<{else_ty}>")
            } else if else_ty == "none" && then_ty != "unknown" {
                format!("option<{then_ty}>")
            } else {
                "unknown".into()
            }
        }
        Expr::Call { callee, args } => match &callee.node {
            Expr::Name(name) => {
                if let Some(sig) = env.functions.get(name) {
                    inferred_call_type(sig, args, env, false)
                } else if name == "new" {
                    // Class construction is `new("Point")`, yielding
                    // the named class type when it is declared here.
                    match args.first() {
                        Some(CallArg::Positional(value)) => match &value.node {
                            Expr::Literal(Literal::Text(class))
                                if env.classes.contains_key(class) =>
                            {
                                class.clone()
                            }
                            _ => "unknown".into(),
                        },
                        _ => "unknown".into(),
                    }
                } else {
                    // Wrapper constructors mirror the static checker:
                    // `some(x)` -> `option<T>`, `ok(x)`/`err(x)` ->
                    // `result<T>`, `option_none()` -> `option<any>`.
                    let payload = args
                        .first()
                        .map(|arg| match arg {
                            CallArg::Positional(value) | CallArg::Named { value, .. } => {
                                infer(value)
                            }
                        })
                        .filter(|ty| ty != "unknown")
                        .unwrap_or_else(|| "any".into());
                    match name.as_str() {
                        "some" => format!("option<{payload}>"),
                        "ok" | "err" => format!("result<{payload}>"),
                        "option_none" => "option<any>".into(),
                        "spawn" | "task_join" => match generic_payload(&payload, "future<") {
                            Some(inner) if name == "task_join" => inner.to_string(),
                            _ => payload,
                        },
                        _ => "unknown".into(),
                    }
                }
            }
            Expr::Member { target, member } => {
                let target_ty = infer(target);
                match class_member(env, &target_ty, member) {
                    Some(MemberKind::Method(sig)) => inferred_call_type(sig, args, env, true),
                    _ => "unknown".into(),
                }
            }
            _ => "unknown".into(),
        },
        Expr::Member { target, member } => {
            let target_ty = infer(target);
            if let Some(value) = generic_payload(&target_ty, "map<text,") {
                // Map member access reads the value type, matching
                // the evaluator's object-or-map property access.
                return value.to_string();
            }
            match class_member(env, &target_ty, member) {
                Some(MemberKind::Field(ty)) => ty,
                _ => "unknown".into(),
            }
        }
        Expr::Index { target, .. } => {
            let target_ty = infer(target);
            if let Some(element) = generic_payload(&target_ty, "list<") {
                element.to_string()
            } else if let Some(value) = generic_payload(&target_ty, "map<text,") {
                value.to_string()
            } else {
                "unknown".into()
            }
        }
        Expr::Propagate(value) => {
            let inner = infer(value);
            generic_payload(&inner, "result<")
                .and_then(|payload| {
                    let args = split_type_arguments(payload);
                    args.first().map(|ok| ok.trim().to_string())
                })
                .or_else(|| generic_payload(&inner, "option<").map(str::to_string))
                .unwrap_or_else(|| "unknown".into())
        }
        Expr::Await(value) => {
            let inner = infer(value);
            generic_payload(&inner, "future<")
                .map(str::to_string)
                .unwrap_or_else(|| "unknown".into())
        }
    }
}

pub(crate) fn diagnostics_json(path: &Path) -> String {
    let result = read_limited_text(path, "bootstrap source read").and_then(|source| {
        tokenize_with_spans(&source)?;
        crate::ast::parse_program(&source)
    });
    let diagnostics = match result {
        Ok(_) => Vec::new(),
        Err(message) => vec![diagnostic_json(path, &message)],
    };
    let mut artifact = BTreeMap::new();
    artifact.insert("diagnostics", JsonValue::Array(diagnostics));
    artifact.insert("kind", json!("zepa.diagnostics"));
    artifact.insert("schema_version", json!(DIAGNOSTIC_SCHEMA_VERSION));
    artifact.insert("source_name", json!(path.to_string_lossy()));
    serde_json::to_string(&artifact).unwrap_or_else(|error| {
        format!(
            "{{\"diagnostics\":[{{\"code\":\"ZEPA-DIAG-ENCODE-001\",\"message\":{}}}],\"kind\":\"zepa.diagnostics\",\"schema_version\":{DIAGNOSTIC_SCHEMA_VERSION}}}",
            serde_json::to_string(&error.to_string()).unwrap_or_else(|_| "\"encoding failed\"".into())
        )
    })
}

fn token_json(spanned: &SpannedToken) -> JsonValue {
    let (kind, value) = match &spanned.token {
        Token::Name(value) => ("name", json!(value)),
        Token::Number(value) => ("number", json!(value)),
        Token::Text(value) => ("text", json!(value)),
        Token::Plus => ("plus", JsonValue::Null),
        Token::Minus => ("minus", JsonValue::Null),
        Token::Star => ("star", JsonValue::Null),
        Token::Slash => ("slash", JsonValue::Null),
        Token::Percent => ("percent", JsonValue::Null),
        Token::Equal => ("equal", JsonValue::Null),
        Token::EqEq => ("equal_equal", JsonValue::Null),
        Token::NotEq => ("not_equal", JsonValue::Null),
        Token::Less => ("less", JsonValue::Null),
        Token::Greater => ("greater", JsonValue::Null),
        Token::LessEq => ("less_equal", JsonValue::Null),
        Token::GreaterEq => ("greater_equal", JsonValue::Null),
        Token::And => ("and", JsonValue::Null),
        Token::Or => ("or", JsonValue::Null),
        Token::LParen => ("left_paren", JsonValue::Null),
        Token::RParen => ("right_paren", JsonValue::Null),
        Token::LBracket => ("left_bracket", JsonValue::Null),
        Token::RBracket => ("right_bracket", JsonValue::Null),
        Token::LBrace => ("left_brace", JsonValue::Null),
        Token::RBrace => ("right_brace", JsonValue::Null),
        Token::Colon => ("colon", JsonValue::Null),
        Token::Comma => ("comma", JsonValue::Null),
        Token::Dot => ("dot", JsonValue::Null),
        Token::Question => ("question", JsonValue::Null),
        Token::End => ("end", JsonValue::Null),
    };
    let mut span = BTreeMap::new();
    span.insert("column", json!(spanned.span.column));
    span.insert("length", json!(spanned.span.length));
    span.insert("line", json!(spanned.span.line));
    let mut token = BTreeMap::new();
    token.insert("kind", json!(kind));
    token.insert("span", json!(span));
    token.insert("value", value);
    json!(token)
}

fn program_json(program: &Program) -> JsonValue {
    obj(vec![(
        "statements",
        JsonValue::Array(program.statements.iter().map(stmt_json).collect()),
    )])
}

fn stmt_json(statement: &Spanned<Stmt>) -> JsonValue {
    let mut fields = BTreeMap::new();
    fields.insert("span", span_json(&statement.span));
    match &statement.node {
        Stmt::Expression(value) => {
            fields.insert("kind", json!("expression"));
            fields.insert("value", expr_json(value));
        }
        Stmt::Assignment { name, value } => {
            fields.insert("kind", json!("assignment"));
            fields.insert("name", json!(name));
            fields.insert("value", expr_json(value));
        }
        Stmt::IndexAssignment { target, value } => {
            fields.insert("kind", json!("index_assignment"));
            fields.insert("target", expr_json(target));
            fields.insert("value", expr_json(value));
        }
        Stmt::Declaration {
            name,
            annotation,
            value,
            exported,
        } => {
            fields.insert("annotation", option_json(annotation));
            fields.insert("exported", json!(exported));
            fields.insert("kind", json!("declaration"));
            fields.insert("name", json!(name));
            fields.insert("value", expr_json(value));
        }
        Stmt::Field {
            name,
            annotation,
            value,
            visibility,
        } => {
            fields.insert("annotation", option_json(annotation));
            fields.insert("kind", json!("field"));
            fields.insert("name", json!(name));
            fields.insert("value", expr_json(value));
            fields.insert("visibility", json!(visibility));
        }
        Stmt::Say(value) => {
            fields.insert("kind", json!("say"));
            fields.insert("value", expr_json(value));
        }
        Stmt::Raise(value) => {
            fields.insert("kind", json!("raise"));
            fields.insert("value", expr_json(value));
        }
        Stmt::TryCatch {
            body,
            binding,
            catch_body,
        } => {
            fields.insert("body", program_json(body));
            fields.insert("binding", json!(binding));
            fields.insert("catch_body", program_json(catch_body));
            fields.insert("kind", json!("try_catch"));
        }
        Stmt::Module { name } => {
            fields.insert("kind", json!("module"));
            fields.insert("name", json!(name));
        }
        Stmt::Import {
            path,
            explicit,
            alias,
        } => {
            fields.insert("alias", option_json(alias));
            fields.insert("explicit", json!(explicit));
            fields.insert("kind", json!("import"));
            fields.insert("path", json!(path));
        }
        Stmt::Return(value) => {
            fields.insert("kind", json!("return"));
            fields.insert(
                "value",
                value.as_ref().map(expr_json).unwrap_or(JsonValue::Null),
            );
        }
        Stmt::If {
            condition,
            then_branch,
            else_branch,
        } => {
            fields.insert("condition", expr_json(condition));
            fields.insert(
                "else_branch",
                else_branch
                    .as_ref()
                    .map(program_json)
                    .unwrap_or(JsonValue::Null),
            );
            fields.insert("kind", json!("if"));
            fields.insert("then_branch", program_json(then_branch));
        }
        Stmt::While { condition, body } => {
            fields.insert("body", program_json(body));
            fields.insert("condition", expr_json(condition));
            fields.insert("kind", json!("while"));
        }
        Stmt::For {
            binding,
            iterable,
            body,
        } => {
            fields.insert("binding", json!(binding));
            fields.insert("body", program_json(body));
            fields.insert("iterable", expr_json(iterable));
            fields.insert("kind", json!("for"));
        }
        Stmt::Function {
            name,
            type_params,
            params,
            return_type,
            body,
            visibility,
            is_async,
            exported,
        } => {
            fields.insert("body", program_json(body));
            fields.insert("exported", json!(exported));
            fields.insert("is_async", json!(is_async));
            fields.insert("kind", json!("function"));
            fields.insert("name", json!(name));
            if !type_params.is_empty() {
                fields.insert("type_params", json!(type_params));
            }
            fields.insert(
                "params",
                JsonValue::Array(
                    params
                        .iter()
                        .map(|(name, annotation, default)| {
                            obj(vec![
                                ("annotation", option_json(annotation)),
                                ("default", option_json(default)),
                                ("name", json!(name)),
                            ])
                        })
                        .collect(),
                ),
            );
            fields.insert("return_type", option_json(return_type));
            fields.insert("visibility", json!(visibility));
        }
        Stmt::Class { name, base, body } => {
            fields.insert("base", option_json(base));
            fields.insert("body", program_json(body));
            fields.insert("kind", json!("class"));
            fields.insert("name", json!(name));
        }
        Stmt::Break => {
            fields.insert("kind", json!("break"));
        }
        Stmt::Continue => {
            fields.insert("kind", json!("continue"));
        }
    }
    json!(fields)
}

fn expr_json(expression: &Spanned<Expr>) -> JsonValue {
    let mut fields = BTreeMap::new();
    fields.insert("span", span_json(&expression.span));
    match &expression.node {
        Expr::Literal(value) => {
            fields.insert("kind", json!("literal"));
            match value {
                Literal::Number(value) => {
                    fields.insert("literal_kind", json!("number"));
                    fields.insert("value", json!(value));
                }
                Literal::Text(value) => {
                    fields.insert("literal_kind", json!("text"));
                    fields.insert("value", json!(value));
                }
                Literal::Bool(value) => {
                    fields.insert("literal_kind", json!("bool"));
                    fields.insert("value", json!(value));
                }
                Literal::None => {
                    fields.insert("literal_kind", json!("none"));
                    fields.insert("value", JsonValue::Null);
                }
            }
        }
        Expr::Name(name) => {
            fields.insert("kind", json!("name"));
            fields.insert("name", json!(name));
        }
        Expr::List(values) => {
            fields.insert(
                "elements",
                JsonValue::Array(values.iter().map(expr_json).collect()),
            );
            fields.insert("kind", json!("list"));
        }
        Expr::Map(entries) => {
            fields.insert(
                "entries",
                JsonValue::Array(
                    entries
                        .iter()
                        .map(|(key, value)| {
                            obj(vec![("key", expr_json(key)), ("value", expr_json(value))])
                        })
                        .collect(),
                ),
            );
            fields.insert("kind", json!("map"));
        }
        Expr::Unary { op, value } => {
            fields.insert("kind", json!("unary"));
            fields.insert("op", json!(unary_name(*op)));
            fields.insert("value", expr_json(value));
        }
        Expr::Binary { left, op, right } => {
            fields.insert("kind", json!("binary"));
            fields.insert("left", expr_json(left));
            fields.insert("op", json!(binary_name(*op)));
            fields.insert("right", expr_json(right));
        }
        Expr::Conditional {
            condition,
            then_branch,
            else_branch,
        } => {
            fields.insert("condition", expr_json(condition));
            fields.insert("else_branch", expr_json(else_branch));
            fields.insert("kind", json!("conditional"));
            fields.insert("then_branch", expr_json(then_branch));
        }
        Expr::Call { callee, args } => {
            fields.insert(
                "args",
                JsonValue::Array(args.iter().map(call_arg_json).collect()),
            );
            fields.insert("callee", expr_json(callee));
            fields.insert("kind", json!("call"));
        }
        Expr::Await(value) => {
            fields.insert("kind", json!("await"));
            fields.insert("value", expr_json(value));
        }
        Expr::Propagate(value) => {
            fields.insert("kind", json!("propagate"));
            fields.insert("value", expr_json(value));
        }
        Expr::Member { target, member } => {
            fields.insert("kind", json!("member"));
            fields.insert("member", json!(member));
            fields.insert("target", expr_json(target));
        }
        Expr::Index { target, index } => {
            fields.insert("index", expr_json(index));
            fields.insert("kind", json!("index"));
            fields.insert("target", expr_json(target));
        }
    }
    json!(fields)
}

fn call_arg_json(argument: &CallArg) -> JsonValue {
    match argument {
        CallArg::Positional(value) => obj(vec![
            ("kind", json!("positional")),
            ("value", expr_json(value)),
        ]),
        CallArg::Named { name, value } => obj(vec![
            ("kind", json!("named")),
            ("name", json!(name)),
            ("value", expr_json(value)),
        ]),
    }
}

fn span_json(span: &crate::lexer::SourceSpan) -> JsonValue {
    obj(vec![
        ("column", json!(span.column)),
        ("length", json!(span.length)),
        ("line", json!(span.line)),
    ])
}

fn option_json(value: &Option<String>) -> JsonValue {
    value.as_ref().map_or(JsonValue::Null, |value| json!(value))
}

fn obj(entries: Vec<(&str, JsonValue)>) -> JsonValue {
    let mut object = BTreeMap::new();
    for (key, value) in entries {
        object.insert(key, value);
    }
    json!(object)
}

fn unary_name(op: UnaryOp) -> &'static str {
    match op {
        UnaryOp::Negate => "negate",
        UnaryOp::Not => "not",
    }
}

fn binary_name(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Add => "add",
        BinaryOp::Subtract => "subtract",
        BinaryOp::Multiply => "multiply",
        BinaryOp::Divide => "divide",
        BinaryOp::Remainder => "remainder",
        BinaryOp::Equal => "equal",
        BinaryOp::NotEqual => "not_equal",
        BinaryOp::Less => "less",
        BinaryOp::Greater => "greater",
        BinaryOp::LessEqual => "less_equal",
        BinaryOp::GreaterEqual => "greater_equal",
        BinaryOp::And => "and",
        BinaryOp::Or => "or",
    }
}

fn diagnostic_json(path: &Path, message: &str) -> JsonValue {
    let (code, line, column) = classify_error(message);
    let help = if code.starts_with("ZEPA-SYNTAX") {
        "check the surrounding syntax and delimiters"
    } else {
        "check the source token and its spelling"
    };
    json!({
        "code": code,
        "column": column,
        "help": help,
        "line": line,
        "message": message,
        "severity": "error",
        "source_name": path.to_string_lossy()
    })
}

fn classify_error(message: &str) -> (&'static str, Option<usize>, Option<usize>) {
    let code = if message.starts_with("invalid integer literal") {
        "ZEPA-LEX-INT-001"
    } else if message.starts_with("unterminated string") {
        "ZEPA-LEX-STR-001"
    } else if message.starts_with("unexpected character") {
        "ZEPA-LEX-CHAR-001"
    } else if message.starts_with("expected ")
        || message.starts_with("unexpected token")
        || message.starts_with("invalid ")
        || message.contains("expects an expression")
        || message.contains("expects '")
    {
        "ZEPA-SYNTAX-001"
    } else {
        "ZEPA-LEX-001"
    };
    let (line, column) = message
        .split_once(" at ")
        .and_then(|(_, location)| location.split_once(':'))
        .map(|(line, column)| {
            (
                line.parse::<usize>().ok(),
                column
                    .split(':')
                    .next()
                    .and_then(|value| value.parse::<usize>().ok()),
            )
        })
        .unwrap_or((None, None));
    (code, line, column)
}

#[cfg(test)]
mod tests {
    use super::{
        classify_error, driver_status_json, status_json, token_json, tokens_json, typed_ir_program,
    };
    use crate::lexer::{tokenize_with_spans, Token};
    use std::path::Path;

    #[test]
    fn status_is_explicitly_b0_and_not_self_hosted() {
        let status = status_json();
        assert!(status.contains("\"bootstrap_stage\":\"B0\""));
        assert!(status.contains("\"self_hosted\":false"));
    }

    #[test]
    fn driver_status_is_explicit_candidate_and_fail_closed() {
        let status: serde_json::Value =
            serde_json::from_str(&driver_status_json()).expect("driver status JSON");
        assert_eq!(status["contract_id"], "ZEPA-COMPILER-DRIVER");
        assert_eq!(status["contract_status"], "candidate");
        assert_eq!(status["delegation_ready"], false);
        assert_eq!(status["full_language_owner"], "native Rust implementation");
        assert_eq!(status["seed_required"], true);
        assert_eq!(status["self_hosted"], false);
        assert_eq!(
            status["supported_commands"],
            serde_json::json!(["check", "build", "run", "test"])
        );
    }

    #[test]
    fn token_artifact_is_deterministic_and_has_end_token() {
        let tokens = tokenize_with_spans("say 1").expect("tokenize");
        let first = token_json(&tokens[0]).to_string();
        let second = token_json(&tokens[0]).to_string();
        assert_eq!(first, second);
        assert!(matches!(
            tokens.last().map(|item| &item.token),
            Some(Token::End)
        ));
        let _ = tokens_json(Path::new("bootstrap/fixtures/lexer/basic.zp"));
    }

    #[test]
    fn typed_ir_snapshot_has_stable_schema_and_inferred_type() {
        let program = crate::ast::parse_program("let answer = 1 + 2\n").expect("parse");
        let artifact = typed_ir_program(&program);
        assert_eq!(artifact["nodes"][0]["ir_schema_version"], 1);
        assert_eq!(artifact["nodes"][0]["inferred_type"], "number");
        assert_eq!(artifact["nodes"][0]["kind"], "declaration");
    }

    #[test]
    fn typed_ir_infers_collections_names_calls_and_conditionals() {
        let source = "fn score(x: number) -> number:\n    return x\nlet nums = [1, 2]\nlet mixed = [1, \"x\"]\nlet table = {\"a\": 1, \"b\": 2}\nlet hetero = {\"a\": 1, \"b\": \"x\"}\nlet total = nums[0] + score(7)\nlet label = \"a\" + \"b\"\nlet picked = if total > 0 then total else 0\nlet maybe = if total > 0 then none else total\nlet flag = true and false\nlet bad_logic = 1 and 2\nnums = [3, 4]\n";
        let program = crate::ast::parse_program(source).expect("parse");
        let artifact = typed_ir_program(&program);
        let types: Vec<&str> = artifact["nodes"]
            .as_array()
            .expect("nodes")
            .iter()
            .filter_map(|node| node["inferred_type"].as_str())
            .collect();
        assert_eq!(
            types,
            vec![
                "list<number>",
                "list<any>",
                "map<text,number>",
                "map<text,any>",
                "number",
                "text",
                "number",
                "option<number>",
                "bool",
                "unknown",
                "list<number>",
            ]
        );
    }

    #[test]
    fn typed_ir_infers_nested_blocks_members_await_and_generics() {
        // Every declaration below previously serialized without an
        // `inferred_type` (nested blocks) or as `unknown`/`T`
        // (member, method, await, unannotated generic call).
        let source = "class Point:\n    let x: number = 1\n    public let label = \"p\"\n    fn get_x(self) -> number:\n        let doubled = self.x + 1\n        return doubled\n    public fn id<T>(self, value: T) -> T:\n        return value\nasync fn answer() -> number:\n    return 7\nfn identity<T>(value: T) -> T:\n    return value\nfn pair<T>(a: T, b: T) -> T:\n    return a\nlet p = new(\"Point\")\nlet px = p.x\nlet table = {\"a\": 1, \"b\": 2}\nlet ta = table.a\nlet pending = answer()\nlet got = await pending\nlet direct = await answer()\nlet ident = identity(7)\nlet conflict = pair(1, \"x\")\nlet method = p.get_x()\nlet generic_method = p.id(\"s\")\nlet wrapped = some(3)\nif true:\n    let inside = px + 1\n    say inside\nfor n in [1, 2]:\n    let squared = n * n\n    say squared\nfn outer(a: number) -> number:\n    let local = a + 1\n    if local > 0:\n        let deep = local * 2\n        return deep\n    return local\nlet after = inside\n";
        let program = crate::ast::parse_program(source).expect("parse");
        let artifact = typed_ir_program(&program);
        fn collect(node: &serde_json::Value, out: &mut Vec<(String, String)>) {
            match node {
                serde_json::Value::Object(fields) => {
                    if let (Some(name), Some(ty)) = (
                        fields.get("name").and_then(|v| v.as_str()),
                        fields.get("inferred_type").and_then(|v| v.as_str()),
                    ) {
                        out.push((name.to_string(), ty.to_string()));
                    }
                    for value in fields.values() {
                        collect(value, out);
                    }
                }
                serde_json::Value::Array(items) => {
                    for item in items {
                        collect(item, out);
                    }
                }
                _ => {}
            }
        }
        let mut found = Vec::new();
        collect(&artifact, &mut found);
        let lookup = |name: &str| {
            found
                .iter()
                .find(|(found_name, _)| found_name == name)
                .map(|(_, ty)| ty.as_str())
        };
        for (name, expected) in [
            ("x", "number"),
            ("label", "text"),
            ("doubled", "number"),
            ("p", "Point"),
            ("px", "number"),
            ("ta", "number"),
            ("pending", "future<number>"),
            ("got", "number"),
            ("direct", "number"),
            ("ident", "number"),
            ("conflict", "unknown"),
            ("method", "number"),
            ("generic_method", "text"),
            ("wrapped", "option<number>"),
            ("inside", "number"),
            ("squared", "number"),
            ("local", "number"),
            ("deep", "number"),
            // Block-local declarations must not leak outward.
            ("after", "unknown"),
        ] {
            assert_eq!(lookup(name), Some(expected), "inferred type for {name}");
        }
    }

    #[test]
    fn lexer_errors_get_stable_codes_and_locations() {
        assert_eq!(
            classify_error("unexpected character at 3:7: @"),
            ("ZEPA-LEX-CHAR-001", Some(3), Some(7))
        );
        assert_eq!(
            classify_error("unterminated string at 2:4"),
            ("ZEPA-LEX-STR-001", Some(2), Some(4))
        );
    }
}
