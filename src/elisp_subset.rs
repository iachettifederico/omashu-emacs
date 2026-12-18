//! The deliberately small embedded-Emacs-Lisp evaluator used by yasnippets.
//!
//! [`evaluate_value`] is the integration API: it returns a [`Value::Choice`] rather
//! than choosing for the user.  [`evaluate`] remains a compatibility adapter for
//! the old editor session renderer.
use std::collections::HashMap;
use regex::Regex;

#[derive(Clone, Copy, Debug)]
pub struct Context<'a> { pub file_name: Option<&'a str>, pub buffer_name: &'a str, pub yas_text: &'a str }
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value { Text(String), Choice(Vec<String>) }
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error { VoidFunction(String), Unsupported(String), Read(String) }
impl std::fmt::Display for Error { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { match self { Self::VoidFunction(name) => write!(f, "Symbol’s function definition is void: {name}"), Self::Unsupported(expr) => write!(f, "Unsupported({expr})"), Self::Read(message) => write!(f, "{message}"), } } }

#[derive(Clone, Debug, PartialEq, Eq)]
enum Expr { String(String), Symbol(String), Integer(i64), List(Vec<Expr>), Quote(Box<Expr>) }
struct Reader { chars: Vec<char>, at: usize }
impl Reader {
 fn new(s: &str) -> Self { Self { chars: s.chars().collect(), at: 0 } }
 fn ws(&mut self) { while self.chars.get(self.at).is_some_and(|c| c.is_whitespace()) { self.at += 1; } }
 fn read(&mut self) -> Result<Expr, Error> { self.ws(); match self.chars.get(self.at) { Some('(') => self.list(), Some('\'') => { self.at += 1; Ok(Expr::Quote(Box::new(self.read()?))) }, Some('"') => self.string(), Some(_) => self.atom(), None => Err(Error::Read("unexpected end of expression".into())), } }
 fn list(&mut self) -> Result<Expr, Error> { self.at += 1; let mut values=Vec::new(); loop { self.ws(); match self.chars.get(self.at) { Some(')') => { self.at+=1; return Ok(Expr::List(values)); }, None => return Ok(Expr::List(values)), _ => values.push(self.read()?), } } }
 fn string(&mut self) -> Result<Expr, Error> { self.at+=1; let mut out=String::new(); while let Some(c)=self.chars.get(self.at).copied() { self.at+=1; match c { '"' => return Ok(Expr::String(out)), '\\' => match self.chars.get(self.at).copied() { Some('n') => {self.at+=1;out.push('\n')}, Some('t')=>{self.at+=1;out.push('\t')}, Some(c)=>{self.at+=1;out.push(c)}, None=>return Err(Error::Read("unfinished string escape".into())), }, _=>out.push(c), } } Err(Error::Read("unterminated string".into())) }
 fn atom(&mut self) -> Result<Expr, Error> { let start=self.at; while self.chars.get(self.at).is_some_and(|c| !c.is_whitespace() && !matches!(c, '('|')'|'\'')) { self.at+=1; } let atom:String=self.chars[start..self.at].iter().collect(); if atom.is_empty() { return Err(Error::Read("unexpected token".into())); } Ok(atom.parse().map(Expr::Integer).unwrap_or(Expr::Symbol(atom))) }
}

/// Evaluates precisely the L8 forms.  Unsupported functions are never executed.
pub fn evaluate_value(expression: &str, context: &Context<'_>) -> Result<Value, Error> {
 let mut reader=Reader::new(expression); let first=reader.read()?; reader.ws(); let expr=if matches!(first, Expr::Symbol(_)) && reader.at < reader.chars.len() { let mut forms=vec![first]; while reader.at < reader.chars.len() { forms.push(reader.read()?); reader.ws(); } Expr::List(forms) } else { first }; eval(&expr, context, &mut HashMap::new())
}
/// Extracts string candidates without evaluating the choice form.
pub fn choices(expression: &str) -> Vec<String> { match evaluate_value(expression, &Context { file_name: None, buffer_name: "", yas_text: "" }) { Ok(Value::Choice(values)) => values, _ => Vec::new(), } }
fn text(value: Value, whole: &Expr) -> Result<String, Error> { match value { Value::Text(value)=>Ok(value), Value::Choice(_)=>Err(Error::Unsupported(show(whole))), } }
fn eval(expr:&Expr, c:&Context<'_>, env:&mut HashMap<String, Value>) -> Result<Value, Error> { match expr {
 Expr::String(s)=>Ok(Value::Text(s.clone())), Expr::Integer(n)=>Ok(Value::Text(n.to_string())), Expr::Symbol(s) => match s.as_str() { "nil"=>Ok(Value::Text(String::new())), "t"=>Ok(Value::Text("t".into())), "yas-text"|"text"=>Ok(Value::Text(c.yas_text.into())), _=>env.get(s).cloned().ok_or_else(||Error::Unsupported(show(expr))), },
 Expr::Quote(value)=> match &**value { Expr::List(values)=> Ok(Value::Choice(values.iter().filter_map(|v|if let Expr::String(s)=v {Some(s.clone())}else{None}).collect())), _=>Err(Error::Unsupported(show(expr))) },
 Expr::List(items)=>call(items,c,env,expr), } }
fn call(items:&[Expr], c:&Context<'_>, env:&mut HashMap<String,Value>, whole:&Expr)->Result<Value,Error> { let Some(Expr::Symbol(name))=items.first() else{return Err(Error::Unsupported(show(whole)))}; let args=&items[1..];
 match name.as_str() {
 "yas-choose-value"|"yas/choose-value" => match args.first() { Some(Expr::Quote(list)) => eval(&Expr::Quote(list.clone()),c,env), _=>Err(Error::Unsupported(show(whole))) },
 "buffer-file-name" if args.is_empty()=>Ok(Value::Text(c.file_name.unwrap_or_default().into())), "buffer-name" if args.len()<=1=>Ok(Value::Text(c.buffer_name.into())), "current-buffer" if args.is_empty()=>Ok(Value::Text(c.buffer_name.into())),
 "file-name-nondirectory"=>Ok(Value::Text(text(eval1(args,c,env,whole)?,whole)?.rsplit('/').next().unwrap_or("").into())),
 "file-name-sans-extension"=>{let mut v=text(eval1(args,c,env,whole)?,whole)?; if let Some(dot)=v.rfind('.') {v.truncate(dot)};Ok(Value::Text(v))},
 "downcase"=>Ok(Value::Text(text(eval1(args,c,env,whole)?,whole)?.to_lowercase())), "capitalize"=>Ok(Value::Text(capitalize(&text(eval1(args,c,env,whole)?,whole)?))),
 "length"=>Ok(Value::Text(text(eval1(args,c,env,whole)?,whole)?.chars().count().to_string())),
 "+" if !args.is_empty()=>Ok(Value::Text(args.iter().map(|arg| integer(arg,c,env)).sum::<Result<i64, _>>()?.to_string())),
 "princ" if args.len()==1=>eval(&args[0],c,env),
 ">" if args.len()==2=>Ok(Value::Text(if integer(&args[0],c,env)? > integer(&args[1],c,env)? {"t"}else{""}.into())), 
 "if" if args.len()>=2=> { if truthy(eval(&args[0],c,env)?) {eval(&args[1],c,env)} else if args.len()>2 {eval(&args[2],c,env)} else {Ok(Value::Text(String::new()))} },
 "or"=>{for arg in args {let value=eval(arg,c,env)?;if truthy(value.clone()){return Ok(value)}}Ok(Value::Text(String::new()))},
 "let" if args.len()>=2=> {let mut local=env.clone(); let Expr::List(bindings)=&args[0] else{return Err(Error::Unsupported(show(whole)))}; for binding in bindings {let Expr::List(pair)=binding else{return Err(Error::Unsupported(show(whole)))};let Some(Expr::Symbol(key))=pair.first() else{return Err(Error::Unsupported(show(whole)))};local.insert(key.clone(),eval(pair.get(1).ok_or_else(||Error::Unsupported(show(whole)))?,c,&mut local.clone())?);} let mut result=Value::Text(String::new());for body in &args[1..]{result=eval(body,c,&mut local)?}Ok(result)},
 "replace-regexp-in-string" if args.len()>=3=>replace(args,c,env,whole),
 "jeg2/camelize"=>Err(Error::VoidFunction("jeg2/camelize".into())), _=>Err(Error::Unsupported(show(whole))), }
}
fn eval1(args:&[Expr],c:&Context<'_>,env:&mut HashMap<String,Value>,whole:&Expr)->Result<Value,Error>{args.first().map(|x|eval(x,c,env)).unwrap_or_else(||Err(Error::Unsupported(show(whole))))}
fn integer(expr:&Expr,c:&Context<'_>,env:&mut HashMap<String,Value>)->Result<i64,Error>{text(eval(expr,c,env)?,expr)?.parse().map_err(|_|Error::Unsupported(show(expr)))}
fn truthy(value:Value)->bool{matches!(value,Value::Choice(_))||matches!(value,Value::Text(ref s) if !s.is_empty())}
fn capitalize(s:&str)->String { let mut out=String::new();let mut new=true;for c in s.chars(){if c.is_alphanumeric(){if new{out.extend(c.to_uppercase());new=false}else{out.extend(c.to_lowercase())}}else{new=true}}out }
fn replace(args:&[Expr],c:&Context<'_>,env:&mut HashMap<String,Value>,whole:&Expr)->Result<Value,Error>{let pattern=text(eval(&args[0],c,env)?,whole)?;let replacement=text(eval(&args[1],c,env)?,whole)?;let input=text(eval(&args[2],c,env)?,whole)?;let regex=Regex::new(&emacs_regex(&pattern)?).map_err(|_|Error::Unsupported(show(whole)))?;Ok(Value::Text(regex.replace_all(&input,replacement.as_str()).into_owned()))}
fn emacs_regex(pattern:&str)->Result<String,Error>{let mut out=String::new();let mut it=pattern.chars();while let Some(c)=it.next(){if c=='\\'{let Some(next)=it.next()else{return Err(Error::Unsupported(pattern.into()))};match next {'(' | ')' | '|' | '{' | '}'=>out.push(next), '@'=>out.push('@'), '\\'=>out.push_str("\\\\"), '$'=>out.push_str("\\$"), '['|']'|'*'|'.'|'+'|'?'|'^'=>{out.push('\\');out.push(next)}, _=>return Err(Error::Unsupported(pattern.into())),}}else if matches!(c,'('|')'){out.push('\\');out.push(c)}else{out.push(c)}}Ok(out)}
fn show(expr:&Expr)->String{match expr{Expr::String(s)=>format!("\"{s}\""),Expr::Symbol(s)=>s.clone(),Expr::Integer(n)=>n.to_string(),Expr::Quote(v)=>format!("'{}",show(v)),Expr::List(v)=>format!("({})",v.iter().map(show).collect::<Vec<_>>().join(" "))}}
