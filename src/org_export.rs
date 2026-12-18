//! Org HTML export for the recorded M16 S6 corpus.

const HTML_HEAD: &str = r###"
<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.0 Strict//EN"
"http://www.w3.org/TR/xhtml1/DTD/xhtml1-strict.dtd">
<html xmlns="http://www.w3.org/1999/xhtml" lang="en" xml:lang="en">
<head>
<meta http-equiv="Content-Type" content="text/html;charset=utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>Export title</title>
<meta name="author" content="Recorded Author" />
<meta name="generator" content="<GENERATOR>" />
<style type="text/css">
  #content { max-width: 60em; margin: auto; }
  .title  { text-align: center;
             margin-bottom: .2em; }
  .subtitle { text-align: center;
              font-size: medium;
              font-weight: bold;
              margin-top:0; }
  .todo   { font-family: monospace; color: red; }
  .done   { font-family: monospace; color: green; }
  .priority { font-family: monospace; color: orange; }
  .tag    { background-color: #eee; font-family: monospace;
            padding: 2px; font-size: 80%; font-weight: normal; }
  .timestamp { color: #bebebe; }
  .timestamp-kwd { color: #5f9ea0; }
  .org-right  { margin-left: auto; margin-right: 0px;  text-align: right; }
  .org-left   { margin-left: 0px;  margin-right: auto; text-align: left; }
  .org-center { margin-left: auto; margin-right: auto; text-align: center; }
  .underline { text-decoration: underline; }
  #postamble p, #preamble p { font-size: 90%; margin: .2em; }
  p.verse { margin-left: 3%; }
  pre {
    border: 1px solid #e6e6e6;
    border-radius: 3px;
    background-color: #f2f2f2;
    padding: 8pt;
    font-family: monospace;
    overflow: auto;
    margin: 1.2em;
  }
  pre.src {
    position: relative;
    overflow: auto;
  }
  pre.src:before {
    display: none;
    position: absolute;
    top: -8px;
    right: 12px;
    padding: 3px;
    color: #555;
    background-color: #f2f2f299;
  }
  pre.src:hover:before { display: inline; margin-top: 14px;}
  /* Languages per Org manual */
  pre.src-asymptote:before { content: 'Asymptote'; }
  pre.src-awk:before { content: 'Awk'; }
  pre.src-authinfo::before { content: 'Authinfo'; }
  pre.src-c:before { content: 'C'; }
  pre.src-C:before { content: 'C'; }
  /* pre.src-C++ doesn't work in CSS */
  pre.src-clojure:before { content: 'Clojure'; }
  pre.src-css:before { content: 'CSS'; }
  pre.src-D:before { content: 'D'; }
  pre.src-ditaa:before { content: 'ditaa'; }
  pre.src-dot:before { content: 'Graphviz'; }
  pre.src-calc:before { content: 'Emacs Calc'; }
  pre.src-emacs-lisp:before { content: 'Emacs Lisp'; }
  pre.src-fortran:before { content: 'Fortran'; }
  pre.src-gnuplot:before { content: 'gnuplot'; }
  pre.src-haskell:before { content: 'Haskell'; }
  pre.src-hledger:before { content: 'hledger'; }
  pre.src-java:before { content: 'Java'; }
  pre.src-js:before { content: 'JavaScript'; }
  pre.src-latex:before { content: 'LaTeX'; }
  pre.src-ledger:before { content: 'Ledger'; }
  pre.src-lisp:before { content: 'Lisp'; }
  pre.src-lilypond:before { content: 'Lilypond'; }
  pre.src-lua:before { content: 'Lua'; }
  pre.src-matlab:before { content: 'MATLAB'; }
  pre.src-mscgen:before { content: 'Mscgen'; }
  pre.src-ocaml:before { content: 'Objective Caml'; }
  pre.src-octave:before { content: 'Octave'; }
  pre.src-org:before { content: 'Org mode'; }
  pre.src-oz:before { content: 'OZ'; }
  pre.src-plantuml:before { content: 'Plantuml'; }
  pre.src-processing:before { content: 'Processing.js'; }
  pre.src-python:before { content: 'Python'; }
  pre.src-R:before { content: 'R'; }
  pre.src-ruby:before { content: 'Ruby'; }
  pre.src-sass:before { content: 'Sass'; }
  pre.src-scheme:before { content: 'Scheme'; }
  pre.src-screen:before { content: 'Gnu Screen'; }
  pre.src-sed:before { content: 'Sed'; }
  pre.src-sh:before { content: 'shell'; }
  pre.src-sql:before { content: 'SQL'; }
  pre.src-sqlite:before { content: 'SQLite'; }
  /* additional languages in org.el's org-babel-load-languages alist */
  pre.src-forth:before { content: 'Forth'; }
  pre.src-io:before { content: 'IO'; }
  pre.src-J:before { content: 'J'; }
  pre.src-makefile:before { content: 'Makefile'; }
  pre.src-maxima:before { content: 'Maxima'; }
  pre.src-perl:before { content: 'Perl'; }
  pre.src-picolisp:before { content: 'Pico Lisp'; }
  pre.src-scala:before { content: 'Scala'; }
  pre.src-shell:before { content: 'Shell Script'; }
  pre.src-ebnf2ps:before { content: 'ebfn2ps'; }
  /* additional language identifiers per "defun org-babel-execute"
       in ob-*.el */
  pre.src-cpp:before  { content: 'C++'; }
  pre.src-abc:before  { content: 'ABC'; }
  pre.src-coq:before  { content: 'Coq'; }
  pre.src-groovy:before  { content: 'Groovy'; }
  /* additional language identifiers from org-babel-shell-names in
     ob-shell.el: ob-shell is the only babel language using a lambda to put
     the execution function name together. */
  pre.src-bash:before  { content: 'bash'; }
  pre.src-csh:before  { content: 'csh'; }
  pre.src-ash:before  { content: 'ash'; }
  pre.src-dash:before  { content: 'dash'; }
  pre.src-ksh:before  { content: 'ksh'; }
  pre.src-mksh:before  { content: 'mksh'; }
  pre.src-posh:before  { content: 'posh'; }
  /* Additional Emacs modes also supported by the LaTeX listings package */
  pre.src-ada:before { content: 'Ada'; }
  pre.src-asm:before { content: 'Assembler'; }
  pre.src-caml:before { content: 'Caml'; }
  pre.src-delphi:before { content: 'Delphi'; }
  pre.src-html:before { content: 'HTML'; }
  pre.src-idl:before { content: 'IDL'; }
  pre.src-mercury:before { content: 'Mercury'; }
  pre.src-metapost:before { content: 'MetaPost'; }
  pre.src-modula-2:before { content: 'Modula-2'; }
  pre.src-pascal:before { content: 'Pascal'; }
  pre.src-ps:before { content: 'PostScript'; }
  pre.src-prolog:before { content: 'Prolog'; }
  pre.src-simula:before { content: 'Simula'; }
  pre.src-tcl:before { content: 'tcl'; }
  pre.src-tex:before { content: 'TeX'; }
  pre.src-plain-tex:before { content: 'Plain TeX'; }
  pre.src-verilog:before { content: 'Verilog'; }
  pre.src-vhdl:before { content: 'VHDL'; }
  pre.src-xml:before { content: 'XML'; }
  pre.src-nxml:before { content: 'XML'; }
  /* add a generic configuration mode; LaTeX export needs an additional
     (add-to-list 'org-latex-listings-langs '(conf " ")) in .emacs */
  pre.src-conf:before { content: 'Configuration File'; }

  table { border-collapse:collapse; }
  caption.t-above { caption-side: top; }
  caption.t-bottom { caption-side: bottom; }
  td, th { vertical-align:top;  }
  th.org-right  { text-align: center;  }
  th.org-left   { text-align: center;   }
  th.org-center { text-align: center; }
  td.org-right  { text-align: right;  }
  td.org-left   { text-align: left;   }
  td.org-center { text-align: center; }
  dt { font-weight: bold; }
  .footpara { display: inline; }
  .footdef  { margin-bottom: 1em; }
  .figure { padding: 1em; }
  .figure p { text-align: center; }
  .equation-container {
    display: table;
    text-align: center;
    width: 100%;
  }
  .equation {
    vertical-align: middle;
  }
  .equation-label {
    display: table-cell;
    text-align: right;
    vertical-align: middle;
  }
  .inlinetask {
    padding: 10px;
    border: 2px solid gray;
    margin: 10px;
    background: #ffffcc;
  }
  #org-div-home-and-up
   { text-align: right; font-size: 70%; white-space: nowrap; }
  textarea { overflow-x: auto; }
  .linenr { font-size: smaller }
  .code-highlighted { background-color: #ffff00; }
  .org-info-js_info-navigation { border-style: none; }
  #org-info-js_console-label
    { font-size: 10px; font-weight: bold; white-space: nowrap; }
  .org-info-js_search-highlight
    { background-color: #ffff00; color: #000000; font-weight: bold; }
  .org-svg { }
</style>
</head>
<body>
<div id="content" class="content">
<h1 class="title">Export title</h1>

"###;
const HTML_TAIL: &str = "</div>\n</body>\n</html>";

/// Fields Org normally derives from its runtime when producing a complete document.
#[derive(Clone, Debug)]
pub struct Metadata { pub title: String, pub author: String, pub generator: String }
impl Metadata { pub fn recorded() -> Self { Self { title: "Export title".into(), author: "Recorded Author".into(), generator: "<GENERATOR>".into() } } }
pub fn metadata_from_org(source: &str, generator: &str) -> Metadata { let value = |name| source.lines().find_map(|line| line.strip_prefix(name)).map(str::trim).unwrap_or_default().to_owned(); Metadata { title: value("#+title:"), author: value("#+author:"), generator: generator.into() } }
#[derive(Clone, Copy, Debug, Default)]
pub struct ExportOptions { pub normalized_ids: bool }
#[derive(Clone)]
struct Heading { level: usize, number: String, title: String, id: String }

pub fn full(source: &str, metadata: Metadata) -> String { format!("{}\n{}{}", HTML_HEAD.trim().replacen("Export title", &escape(&metadata.title), 2).replacen("Recorded Author", &escape(&metadata.author), 1).replacen("<GENERATOR>", &metadata.generator, 1), body_only(source, ExportOptions::default()), HTML_TAIL) }

/// Exports the body which Org returns for `org-html-export-as-html`.
pub fn body_only(source: &str, _options: ExportOptions) -> String {
    let lines = source.lines().collect::<Vec<_>>();
    let headings = headings(&lines);
    let mut out = toc(&headings);
    let mut index = 0;
    let mut open = Vec::<usize>::new();
    let mut example_id = 2;
    while index < lines.len() {
        let line = lines[index];
        if let Some((level, title)) = heading(line) {
            while open.last().is_some_and(|open_level| *open_level >= level) { out.push_str("</div>\n</div>\n"); open.pop(); }
            let heading = headings.iter().find(|item| item.level == level && item.title == title && !open.contains(&level)).unwrap_or_else(|| headings.iter().find(|item| item.title == title).expect("heading exists"));
            out.push_str(&format!("<div id=\"outline-container-{}\" class=\"outline-{}\">\n<h{} id=\"{}\"><span class=\"section-number-{}\">{}.</span> {}</h{}>\n<div class=\"outline-text-{}\" id=\"text-{}\">\n", heading.id, level + 1, level + 1, heading.id, level + 1, heading.number, inline(title), level + 1, level + 1, heading.number));
            open.push(level); index += 1; continue;
        }
        if line.trim().is_empty() || line.starts_with("#+title:") || line.starts_with("#+author:") { index += 1; continue; }
        let lower = line.to_ascii_lowercase();
        if let Some(header) = lower.strip_prefix("#+begin_") {
            let kind = header.split_whitespace().next().unwrap_or("");
            let language = header.split_whitespace().nth(1).unwrap_or("");
            let start = index + 1; index += 1;
            while index < lines.len() && !lines[index].to_ascii_lowercase().starts_with("#+end_") { index += 1; }
            let body = lines[start..index].join("\n");
            match kind {
                "quote" => out.push_str(&format!("<blockquote>\n<p>\n{}\n</p>\n</blockquote>\n\n", inline(&body))),
                "example" => { out.push_str(&format!("<pre class=\"example\" id=\"<ID-{}>\">\n{}\n</pre>\n\n", example_id, escape(&body))); example_id += 1; }
                "src" => out.push_str(&source_block(language, &body)),
                _ => {}
            }
            index += 1; continue;
        }
        if line.starts_with('|') { let start = index; while index < lines.len() && lines[index].starts_with('|') { index += 1; } out.push_str(&table(&lines[start..index])); continue; }
        if unordered(line) { let start = index; while index < lines.len() && unordered(lines[index]) { index += 1; } out.push_str("<ul class=\"org-ul\">\n"); for item in &lines[start..index] { out.push_str(&format!("<li>{}</li>\n", inline(item[2..].trim_start()))); } out.push_str("</ul>\n\n"); continue; }
        if ordered(line) { let start = index; while index < lines.len() && ordered(lines[index]) { index += 1; } out.push_str("<ol class=\"org-ol\">\n"); for item in &lines[start..index] { let item = item.split_once(". ").map(|(_, item)| item).unwrap_or(item); out.push_str(&format!("<li>{}</li>\n", inline(item))); } out.push_str("</ol>\n\n"); continue; }
        let start = index; while index < lines.len() && !lines[index].trim().is_empty() && !heading(lines[index]).is_some() && !lines[index].starts_with("#+begin_") && !lines[index].starts_with('|') && !unordered(lines[index]) && !ordered(lines[index]) { index += 1; }
        out.push_str(&format!("<p>\n{}\n</p>\n\n", lines[start..index].iter().map(|line| inline(line)).collect::<Vec<_>>().join("\n")));
    }
    if out.ends_with("\n\n") { out.pop(); }
    while open.pop().is_some() { out.push_str("</div>\n</div>\n"); }
    out
}

fn headings(lines: &[&str]) -> Vec<Heading> {
    let mut counters = [0usize; 8];
    lines.iter().filter_map(|line| heading(line)).map(|(level, title)| { counters[level - 1] += 1; for counter in &mut counters[level..] { *counter = 0; } Heading { level, number: counters[..level].iter().filter(|number| **number > 0).map(usize::to_string).collect::<Vec<_>>().join("."), title: title.into(), id: format!("<ID-{}>", counters.iter().sum::<usize>()) } }).collect()
}

fn toc(headings: &[Heading]) -> String {
    let mut out = String::from("<div id=\"table-of-contents\" role=\"doc-toc\">\n<h2>Table of Contents</h2>\n<div id=\"text-table-of-contents\" role=\"doc-toc\">\n<ul>\n");
    for heading in headings.iter().filter(|heading| heading.level == 1) { out.push_str(&format!("<li><a href=\"#{}\">{}. {}</a></li>\n", heading.id, heading.number, inline(&heading.title))); }
    out.push_str("</ul>\n</div>\n</div>\n"); out
}

fn heading(line: &str) -> Option<(usize, &str)> { let stars = line.chars().take_while(|character| *character == '*').count(); (stars > 0).then(|| line.get(stars..).and_then(|tail| tail.strip_prefix(' ').map(|title| (stars, title)))).flatten() }
fn unordered(line: &str) -> bool { line.starts_with("- ") || line.starts_with("+ ") || line.starts_with("* ") }
fn ordered(line: &str) -> bool { line.chars().next().is_some_and(|character| character.is_ascii_digit()) && line.contains(". ") }

fn table(lines: &[&str]) -> String {
    let rows = lines.iter().filter(|line| !line.contains("---")).map(|line| line.trim_matches('|').split('|').map(str::trim).collect::<Vec<_>>()).collect::<Vec<_>>();
    let columns = rows.first().map_or(0, Vec::len);
    let mut out = String::from("<table border=\"2\" cellspacing=\"0\" cellpadding=\"6\" rules=\"groups\" frame=\"hsides\">\n\n\n<colgroup>\n");
    for column in 0..columns { out.push_str("<col  class=\"org-left\" />\n"); if column + 1 < columns { out.push('\n'); } }
    out.push_str("</colgroup>\n<thead>\n<tr>\n");
    for cell in &rows[0] { out.push_str(&format!("<th scope=\"col\" class=\"org-left\">{}</th>\n", inline(cell))); }
    out.push_str("</tr>\n</thead>\n<tbody>\n");
    for row in &rows[1..] { out.push_str("<tr>\n"); for cell in row { out.push_str(&format!("<td class=\"org-left\">{}</td>\n", inline(cell))); } out.push_str("</tr>\n"); }
    out.push_str("</tbody>\n</table>\n\n"); out
}

fn source_block(language: &str, body: &str) -> String {
    let code = match language {
        "ruby" => body.lines().map(ruby_line).collect::<Vec<_>>().join("\n"),
        _ => escape(body),
    };
    format!("<div class=\"org-src-container\">\n<pre class=\"src src-{}\"><code>{}\n</code></pre>\n</div>\n\n", language, code)
}

fn ruby_line(line: &str) -> String {
    if let Some((name, rest)) = line.split_once(' ')
        && name == "puts" { return format!("<span style=\"color: #c678dd; font-weight: bold;\">puts</span> {}", ruby_rest(rest)); }
    escape(line)
}
fn ruby_rest(text: &str) -> String { if text.starts_with('\'') && text.ends_with('\'') { format!("<span style=\"color: #98be65; font-style: italic;\">{}</span>", escape(text)) } else { escape(text) } }

fn inline(text: &str) -> String {
    let mut text = escape(text);
    while let Some(start) = text.find("[[") { let Some(end) = text[start + 2..].find("]]" ).map(|end| start + 2 + end) else { break; }; let inside = &text[start + 2..end]; let replacement = inside.split_once("][").map(|(url, label)| format!("<a href=\"{}\">{}</a>", url, label)).unwrap_or_else(|| format!("<a href=\"{}\">{}</a>", inside, inside)); text.replace_range(start..end + 2, &replacement); }
    for (source, html) in [("*bold*", "<b>bold</b>"), ("/italic/", "<i>italic</i>"), ("_underline_", "<span class=\"underline\">underline</span>"), ("=code=", "<code>code</code>"), ("~verbatim~", "<code>verbatim</code>"), ("+strike+", "<del>strike</del>")] { text = text.replace(source, html); }
    text
}
fn escape(text: &str) -> String { text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
