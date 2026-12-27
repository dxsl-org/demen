//! Reactive DAG spreadsheet formula evaluator, inline `{{expr}}` resolver, and cross-reference indexer.
use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::ast::{Block, DemenDocument, Inline, ParamValue, RefKind, SheetBlock, Span};
use crate::format::{FormatSpec, format_value};
use crate::parser::normalize_id;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CalcError {
    DivZero,
    Ref(String),
    Name(String),
    Value(String),
    Cycle,
    Syntax(String),
}

impl CalcError {
    pub fn code(&self) -> String {
        match self {
            Self::DivZero => "#DIV/0!".to_owned(),
            Self::Ref(_) => "#REF!".to_owned(),
            Self::Name(_) => "#NAME?".to_owned(),
            Self::Value(_) => "#VALUE!".to_owned(),
            Self::Cycle => "#CYCLE!".to_owned(),
            Self::Syntax(_) => "#SYNTAX!".to_owned(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CellVal {
    Empty,
    Number(f64),
    Text(String),
    Bool(bool),
    Error(CalcError),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvaluatedCell {
    pub row: usize,
    pub col: usize,
    pub raw: String,
    pub value: CellVal,
    pub format: FormatSpec,
    pub formatted: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvaluatedSheet {
    pub id: String,
    pub title: Option<String>,
    pub headers: Vec<EvaluatedCell>,
    pub rows: Vec<Vec<EvaluatedCell>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvaluatedExpr {
    pub raw: String,
    pub expr: String,
    pub value: CellVal,
    pub format: FormatSpec,
    pub formatted: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefTarget {
    pub kind: RefKind,
    pub id: String,
    pub number: usize,
    pub label: String,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiagnosticKind {
    FormulaError,
    BrokenReference,
    DuplicateId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub kind: DiagnosticKind,
    pub message: String,
    pub span: Option<Span>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CitationEntry {
    pub key: String,
    pub number: usize,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct EvaluatedDocument {
    pub sheets: BTreeMap<String, EvaluatedSheet>,
    pub exprs: Vec<EvaluatedExpr>,
    pub refs: BTreeMap<(RefKind, String), RefTarget>,
    pub citations: Vec<CitationEntry>,
    pub diagnostics: Vec<Diagnostic>,
}

impl EvaluatedDocument {
    /// Looks up an evaluated sheet by exact or prefix-stripped identifier.
    pub fn sheet(&self, id: &str) -> Option<&EvaluatedSheet> {
        self.sheets.get(id).or_else(|| {
            let norm = normalize_id(id);
            self.sheets.values().find(|s| normalize_id(&s.id) == norm)
        })
    }

    /// Looks up a cross-reference target by kind and identifier.
    pub fn resolve_ref(&self, kind: RefKind, id: &str) -> Option<&RefTarget> {
        self.refs
            .get(&(kind, id.to_owned()))
            .or_else(|| self.refs.get(&(kind, normalize_id(id).to_owned())))
    }

    /// Looks up a bibliography entry by citation key (with optional leading `@`).
    pub fn resolve_citation(&self, key: &str) -> Option<&CitationEntry> {
        let clean = key.trim().trim_start_matches('@');
        self.citations.iter().find(|c| c.key == clean)
    }

    /// Formats an inline citation `[@key]` (or multi-key `[@a; @b]`) as `[1]` / `[1, 2]` when
    /// bibliography entries are defined, or preserves `[@key]` when no bibliography is declared.
    pub fn format_citation(&self, raw_key: &str) -> String {
        if self.citations.is_empty() {
            return format!("[@{raw_key}]");
        }
        let mut parts = Vec::new();
        for sub in split_citation_keys(raw_key) {
            if let Some(entry) = self.resolve_citation(sub) {
                parts.push(entry.number.to_string());
            } else {
                parts.push(format!("?{sub}"));
            }
        }
        if parts.is_empty() {
            format!("[@{raw_key}]")
        } else {
            format!("[{}]", parts.join(", "))
        }
    }
}

fn split_citation_keys(raw: &str) -> Vec<&str> {
    raw.split([';', ','])
        .map(|s| s.trim().trim_start_matches('@').trim())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Evaluates all sheets, formulas, inline expressions, cross-references, and citations in a [`DemenDocument`].
pub fn evaluate(doc: &DemenDocument) -> EvaluatedDocument {
    let mut engine = Engine::new(doc);
    engine.collect_and_index(&doc.blocks);
    engine.evaluate_all_sheets();
    engine.evaluate_inlines(&doc.blocks);
    let citations = engine.finalize_citations();

    EvaluatedDocument {
        sheets: engine.evaluated_sheets,
        exprs: engine.evaluated_exprs,
        refs: engine.refs,
        citations,
        diagnostics: engine.diagnostics,
    }
}

type CellKey = (String, usize, usize);

struct Engine<'a> {
    doc: &'a DemenDocument,
    sheet_order: Vec<String>,
    raw_sheets: HashMap<String, &'a SheetBlock>,
    alias_to_key: HashMap<String, String>,
    memo: HashMap<CellKey, CellVal>,
    visiting: HashSet<CellKey>,
    evaluated_sheets: BTreeMap<String, EvaluatedSheet>,
    evaluated_exprs: Vec<EvaluatedExpr>,
    refs: BTreeMap<(RefKind, String), RefTarget>,
    defined_citations: Vec<(String, String)>,
    defined_citation_keys: HashSet<String>,
    cited_order: Vec<String>,
    cited_seen: HashSet<String>,
    diagnostics: Vec<Diagnostic>,
    tbl_counter: usize,
    fig_counter: usize,
    eq_counter: usize,
    sec_counter: usize,
}

impl<'a> Engine<'a> {
    fn new(doc: &'a DemenDocument) -> Self {
        let mut defined_citations = Vec::new();
        let mut defined_citation_keys = HashSet::new();
        for (k, v) in &doc.frontmatter.references {
            if defined_citation_keys.insert(k.clone()) {
                defined_citations.push((k.clone(), v.clone()));
            }
        }
        Self {
            doc,
            sheet_order: Vec::new(),
            raw_sheets: HashMap::new(),
            alias_to_key: HashMap::new(),
            memo: HashMap::new(),
            visiting: HashSet::new(),
            evaluated_sheets: BTreeMap::new(),
            evaluated_exprs: Vec::new(),
            refs: BTreeMap::new(),
            defined_citations,
            defined_citation_keys,
            cited_order: Vec::new(),
            cited_seen: HashSet::new(),
            diagnostics: Vec::new(),
            tbl_counter: 0,
            fig_counter: 0,
            eq_counter: 0,
            sec_counter: 0,
        }
    }

    fn finalize_citations(&self) -> Vec<CitationEntry> {
        if self.defined_citations.is_empty() {
            return Vec::new();
        }
        let lookup: HashMap<&str, &str> = self
            .defined_citations
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let mut entries = Vec::with_capacity(self.defined_citations.len());
        let mut emitted: HashSet<&str> = HashSet::new();

        for key in &self.cited_order {
            if let Some(&text) = lookup.get(key.as_str())
                && emitted.insert(key.as_str())
            {
                let number = entries.len() + 1;
                entries.push(CitationEntry {
                    key: key.clone(),
                    number,
                    text: text.to_owned(),
                });
            }
        }
        for (key, text) in &self.defined_citations {
            if emitted.insert(key.as_str()) {
                let number = entries.len() + 1;
                entries.push(CitationEntry {
                    key: key.clone(),
                    number,
                    text: text.clone(),
                });
            }
        }
        entries
    }

    fn register_ref(
        &mut self,
        kind: RefKind,
        raw_id: &str,
        number: usize,
        label: String,
        title: Option<String>,
        span: Span,
    ) {
        let norm = normalize_id(raw_id).to_owned();
        if self.refs.contains_key(&(kind, norm.clone())) {
            self.diagnostics.push(Diagnostic {
                kind: DiagnosticKind::DuplicateId,
                message: format!("duplicate identifier `{raw_id}`"),
                span: Some(span),
            });
            return;
        }
        let target = RefTarget {
            kind,
            id: raw_id.to_owned(),
            number,
            label,
            title,
        };
        self.refs.insert((kind, raw_id.to_owned()), target.clone());
        self.refs.insert((kind, norm), target);
    }

    fn collect_and_index(&mut self, blocks: &'a [Block]) {
        for block in blocks {
            match block {
                Block::Sheet(sheet) => {
                    self.tbl_counter += 1;
                    let label = format!("Bảng {}", self.tbl_counter);
                    self.register_ref(
                        RefKind::Table,
                        &sheet.id,
                        self.tbl_counter,
                        label,
                        sheet.title.clone(),
                        sheet.span,
                    );

                    let key = sheet.id.clone();
                    if self.raw_sheets.contains_key(&key) {
                        self.diagnostics.push(Diagnostic {
                            kind: DiagnosticKind::DuplicateId,
                            message: format!("duplicate sheet id `{}`", sheet.id),
                            span: Some(sheet.span),
                        });
                    } else {
                        self.sheet_order.push(key.clone());
                        self.raw_sheets.insert(key.clone(), sheet);
                        self.alias_to_key.insert(key.clone(), key.clone());
                        self.alias_to_key
                            .entry(normalize_id(&sheet.id).to_owned())
                            .or_insert(key);
                    }
                }
                Block::Chart(chart) => {
                    self.fig_counter += 1;
                    let label = format!("Hình {}", self.fig_counter);
                    self.register_ref(
                        RefKind::Figure,
                        &chart.id,
                        self.fig_counter,
                        label,
                        chart.title.clone(),
                        chart.span,
                    );
                }
                Block::Plot(plot) => {
                    self.fig_counter += 1;
                    let label = format!("Hình {}", self.fig_counter);
                    self.register_ref(
                        RefKind::Figure,
                        &plot.id,
                        self.fig_counter,
                        label,
                        plot.title.clone(),
                        plot.span,
                    );
                }
                Block::Diagram(diagram) => {
                    self.fig_counter += 1;
                    let label = format!("Hình {}", self.fig_counter);
                    self.register_ref(
                        RefKind::Figure,
                        &diagram.id,
                        self.fig_counter,
                        label,
                        diagram.title.clone(),
                        diagram.span,
                    );
                }
                Block::MathDisplay {
                    id: Some(id), span, ..
                } => {
                    self.eq_counter += 1;
                    let label = format!("Phương trình ({})", self.eq_counter);
                    self.register_ref(RefKind::Equation, id, self.eq_counter, label, None, *span);
                }
                Block::Heading {
                    id: Some(id),
                    text,
                    span,
                    ..
                } => {
                    self.sec_counter += 1;
                    self.register_ref(
                        RefKind::Section,
                        id,
                        self.sec_counter,
                        text.clone(),
                        Some(text.clone()),
                        *span,
                    );
                }
                Block::Slide(slide) => {
                    self.collect_and_index(&slide.blocks);
                }
                Block::References(ref_block) => {
                    self.sec_counter += 1;
                    let label = ref_block
                        .title
                        .clone()
                        .unwrap_or_else(|| "Tài liệu tham khảo".to_owned());
                    self.register_ref(
                        RefKind::Section,
                        &ref_block.id,
                        self.sec_counter,
                        label.clone(),
                        Some(label),
                        ref_block.span,
                    );
                    for (k, v) in &ref_block.entries {
                        if self.defined_citation_keys.insert(k.clone()) {
                            self.defined_citations.push((k.clone(), v.clone()));
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn resolve_sheet_key(&self, raw_ref: &str) -> Option<String> {
        self.alias_to_key
            .get(raw_ref)
            .or_else(|| self.alias_to_key.get(normalize_id(raw_ref)))
            .cloned()
    }

    fn evaluate_all_sheets(&mut self) {
        let order = self.sheet_order.clone();
        for key in order {
            let sheet = *self.raw_sheets.get(&key).expect("sheet present");
            let mut eval_headers = Vec::with_capacity(sheet.headers.len());
            for cell in &sheet.headers {
                let value = self.eval_cell(&key, cell.row, cell.col);
                let fmt = FormatSpec::Auto;
                let formatted = format_value(&value, fmt);
                eval_headers.push(EvaluatedCell {
                    row: cell.row,
                    col: cell.col,
                    raw: cell.raw.clone(),
                    value,
                    format: fmt,
                    formatted,
                    span: cell.span,
                });
            }

            let mut eval_rows = Vec::with_capacity(sheet.rows.len());
            for row_cells in &sheet.rows {
                let mut eval_row = Vec::with_capacity(row_cells.len());
                for cell in row_cells {
                    let value = self.eval_cell(&key, cell.row, cell.col);
                    let fmt = resolve_column_format(sheet, cell.col);
                    let formatted = format_value(&value, fmt);
                    if let CellVal::Error(err) = &value {
                        self.diagnostics.push(Diagnostic {
                            kind: DiagnosticKind::FormulaError,
                            message: format!(
                                "sheet `{}` cell {}{}: {}",
                                sheet.id,
                                col_to_letters(cell.col),
                                cell.row,
                                err.code()
                            ),
                            span: Some(cell.span),
                        });
                    }
                    eval_row.push(EvaluatedCell {
                        row: cell.row,
                        col: cell.col,
                        raw: cell.raw.clone(),
                        value,
                        format: fmt,
                        formatted,
                        span: cell.span,
                    });
                }
                eval_rows.push(eval_row);
            }

            self.evaluated_sheets.insert(
                sheet.id.clone(),
                EvaluatedSheet {
                    id: sheet.id.clone(),
                    title: sheet.title.clone(),
                    headers: eval_headers,
                    rows: eval_rows,
                },
            );
        }
    }

    fn evaluate_inlines(&mut self, blocks: &[Block]) {
        for block in blocks {
            match block {
                Block::Heading { inlines, .. } | Block::Paragraph { inlines, .. } => {
                    self.eval_inline_list(inlines);
                }
                Block::Slide(slide) => {
                    self.evaluate_inlines(&slide.blocks);
                }
                _ => {}
            }
        }
    }

    fn eval_inline_list(&mut self, inlines: &[Inline]) {
        for inline in inlines {
            match inline {
                Inline::Expr {
                    raw,
                    expr,
                    format,
                    span,
                } => {
                    let body = expr.trim();
                    let formula_text = body.strip_prefix('=').unwrap_or(body).trim();
                    let value = self.eval_standalone_expr(formula_text, None);
                    let fmt = format.unwrap_or_else(|| self.infer_expr_format(formula_text));
                    let formatted = format_value(&value, fmt);
                    if let CellVal::Error(err) = &value {
                        self.diagnostics.push(Diagnostic {
                            kind: DiagnosticKind::FormulaError,
                            message: format!("inline expression `{raw}`: {}", err.code()),
                            span: Some(*span),
                        });
                    }
                    self.evaluated_exprs.push(EvaluatedExpr {
                        raw: raw.clone(),
                        expr: expr.clone(),
                        value,
                        format: fmt,
                        formatted,
                        span: *span,
                    });
                }
                Inline::CrossRef { kind, id, span } => {
                    let found = self.refs.contains_key(&(*kind, id.clone()))
                        || self
                            .refs
                            .contains_key(&(*kind, normalize_id(id).to_owned()));
                    if !found {
                        self.diagnostics.push(Diagnostic {
                            kind: DiagnosticKind::BrokenReference,
                            message: format!("unresolved reference `{id}`"),
                            span: Some(*span),
                        });
                    }
                }
                Inline::Citation { key, span } if !self.defined_citations.is_empty() => {
                    for sub in split_citation_keys(key) {
                        if self.defined_citation_keys.contains(sub) {
                            if self.cited_seen.insert(sub.to_owned()) {
                                self.cited_order.push(sub.to_owned());
                            }
                        } else {
                            self.diagnostics.push(Diagnostic {
                                kind: DiagnosticKind::BrokenReference,
                                message: format!("unresolved citation `[@{sub}]`"),
                                span: Some(*span),
                            });
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn infer_expr_format(&self, formula_text: &str) -> FormatSpec {
        if let Some((sheet_raw, cell_part)) = formula_text.split_once('!')
            && let Some(sheet_key) = self.resolve_sheet_key(sheet_raw.trim())
            && let Some(sheet) = self.raw_sheets.get(&sheet_key)
            && let Some((_, col)) = parse_cell_coord(cell_part.trim())
        {
            return resolve_column_format(sheet, col);
        }
        FormatSpec::Auto
    }

    fn eval_cell(&mut self, sheet_key: &str, row_1based: usize, col_0based: usize) -> CellVal {
        let Some(sheet) = self.raw_sheets.get(sheet_key).copied() else {
            return CellVal::Error(CalcError::Ref(sheet_key.to_owned()));
        };
        let Some(cell) = sheet.cell(row_1based, col_0based) else {
            return CellVal::Error(CalcError::Ref(format!(
                "{sheet_key}!{}{}",
                col_to_letters(col_0based),
                row_1based
            )));
        };

        let key = (sheet_key.to_owned(), row_1based, col_0based);
        if let Some(cached) = self.memo.get(&key) {
            return cached.clone();
        }
        if self.visiting.contains(&key) {
            return CellVal::Error(CalcError::Cycle);
        }

        self.visiting.insert(key.clone());
        let trimmed = cell.raw.trim();
        let val = if let Some(formula) = trimmed.strip_prefix('=') {
            self.eval_standalone_expr(formula.trim(), Some(sheet_key))
        } else {
            parse_literal_cell(trimmed)
        };
        self.visiting.remove(&key);
        self.memo.insert(key, val.clone());
        val
    }

    fn eval_standalone_expr(&mut self, formula: &str, default_sheet: Option<&str>) -> CellVal {
        let tokens = match tokenize_formula(formula) {
            Ok(t) => t,
            Err(err) => return CellVal::Error(err),
        };
        let mut parser = ExprParser {
            tokens: &tokens,
            pos: 0,
        };
        let expr = match parser.parse_expr() {
            Ok(e) => e,
            Err(err) => return CellVal::Error(err),
        };
        if parser.pos < tokens.len() {
            return CellVal::Error(CalcError::Syntax(format!(
                "unexpected trailing token `{:?}`",
                tokens[parser.pos]
            )));
        }
        self.eval_ast_scalar(&expr, default_sheet)
    }

    fn eval_ast_scalar(&mut self, node: &ExprNode, default_sheet: Option<&str>) -> CellVal {
        match self.eval_ast_val(node, default_sheet) {
            EvalVal::Scalar(v) => v,
            EvalVal::Range(_) => CellVal::Error(CalcError::Value(
                "unexpected range in scalar context".into(),
            )),
        }
    }

    fn eval_ast_val(&mut self, node: &ExprNode, default_sheet: Option<&str>) -> EvalVal {
        match node {
            ExprNode::Number(n) => EvalVal::Scalar(CellVal::Number(*n)),
            ExprNode::Text(s) => EvalVal::Scalar(CellVal::Text(s.clone())),
            ExprNode::Bool(b) => EvalVal::Scalar(CellVal::Bool(*b)),
            ExprNode::Param(name) => match self.doc.frontmatter.params.get(name) {
                Some(ParamValue::Number(n)) => EvalVal::Scalar(CellVal::Number(*n)),
                Some(ParamValue::Bool(b)) => EvalVal::Scalar(CellVal::Bool(*b)),
                Some(ParamValue::Text(s)) => EvalVal::Scalar(CellVal::Text(s.clone())),
                None => EvalVal::Scalar(CellVal::Error(CalcError::Name(format!("params.{name}")))),
            },
            ExprNode::CellRef { sheet, row, col } => {
                let target_sheet = match sheet {
                    Some(s) => match self.resolve_sheet_key(s) {
                        Some(k) => k,
                        None => return EvalVal::Scalar(CellVal::Error(CalcError::Ref(s.clone()))),
                    },
                    None => match default_sheet {
                        Some(k) => k.to_owned(),
                        None => {
                            return EvalVal::Scalar(CellVal::Error(CalcError::Ref(
                                "missing sheet qualifier".into(),
                            )));
                        }
                    },
                };
                EvalVal::Scalar(self.eval_cell(&target_sheet, *row, *col))
            }
            ExprNode::RangeRef {
                sheet,
                r1,
                c1,
                r2,
                c2,
            } => {
                let target_sheet = match sheet {
                    Some(s) => match self.resolve_sheet_key(s) {
                        Some(k) => k,
                        None => return EvalVal::Scalar(CellVal::Error(CalcError::Ref(s.clone()))),
                    },
                    None => match default_sheet {
                        Some(k) => k.to_owned(),
                        None => {
                            return EvalVal::Scalar(CellVal::Error(CalcError::Ref(
                                "missing sheet qualifier".into(),
                            )));
                        }
                    },
                };
                EvalVal::Range(RangeAddr {
                    sheet_key: target_sheet,
                    r1: (*r1).min(*r2),
                    c1: (*c1).min(*c2),
                    r2: (*r1).max(*r2),
                    c2: (*c1).max(*c2),
                })
            }
            ExprNode::Unary { op, inner } => {
                let val = self.eval_ast_scalar(inner, default_sheet);
                EvalVal::Scalar(apply_unary(*op, val))
            }
            ExprNode::Binary { op, left, right } => {
                let l = self.eval_ast_scalar(left, default_sheet);
                let r = self.eval_ast_scalar(right, default_sheet);
                EvalVal::Scalar(apply_binary(*op, l, r))
            }
            ExprNode::Call { name, args } => {
                EvalVal::Scalar(self.eval_function(name, args, default_sheet))
            }
        }
    }

    fn collect_range_cells(&mut self, addr: &RangeAddr) -> Result<Vec<CellVal>, CalcError> {
        let Some(sheet) = self.raw_sheets.get(&addr.sheet_key).copied() else {
            return Err(CalcError::Ref(addr.sheet_key.clone()));
        };
        if addr.r1 == 0 || addr.r2 > sheet.row_count() || addr.c2 >= sheet.col_count() {
            return Err(CalcError::Ref(format!(
                "{}!{}{}:{}{}",
                addr.sheet_key,
                col_to_letters(addr.c1),
                addr.r1,
                col_to_letters(addr.c2),
                addr.r2
            )));
        }
        let mut values = Vec::new();
        for r in addr.r1..=addr.r2 {
            for c in addr.c1..=addr.c2 {
                values.push(self.eval_cell(&addr.sheet_key, r, c));
            }
        }
        Ok(values)
    }

    fn flatten_numeric_args(
        &mut self,
        args: &[ExprNode],
        default_sheet: Option<&str>,
    ) -> Result<Vec<f64>, CalcError> {
        let mut nums = Vec::new();
        for arg in args {
            match self.eval_ast_val(arg, default_sheet) {
                EvalVal::Range(addr) => {
                    for val in self.collect_range_cells(&addr)? {
                        match val {
                            CellVal::Error(e) => return Err(e),
                            CellVal::Number(n) => nums.push(n),
                            CellVal::Empty | CellVal::Text(_) | CellVal::Bool(_) => {}
                        }
                    }
                }
                EvalVal::Scalar(val) => match val {
                    CellVal::Error(e) => return Err(e),
                    CellVal::Empty => {}
                    other => nums.push(to_number(&other)?),
                },
            }
        }
        Ok(nums)
    }

    fn eval_function(
        &mut self,
        raw_name: &str,
        args: &[ExprNode],
        default_sheet: Option<&str>,
    ) -> CellVal {
        let upper = raw_name.to_ascii_uppercase();
        match upper.as_str() {
            "IF" => {
                if !(2..=3).contains(&args.len()) {
                    return CellVal::Error(CalcError::Value("IF expects 2 or 3 args".into()));
                }
                let cond = self.eval_ast_scalar(&args[0], default_sheet);
                match to_bool(&cond) {
                    Ok(true) => self.eval_ast_scalar(&args[1], default_sheet),
                    Ok(false) => {
                        if args.len() == 3 {
                            self.eval_ast_scalar(&args[2], default_sheet)
                        } else {
                            CellVal::Bool(false)
                        }
                    }
                    Err(e) => CellVal::Error(e),
                }
            }
            "SUM" => match self.flatten_numeric_args(args, default_sheet) {
                Ok(nums) => CellVal::Number(nums.into_iter().sum()),
                Err(e) => CellVal::Error(e),
            },
            "AVERAGE" | "AVG" => match self.flatten_numeric_args(args, default_sheet) {
                Ok(nums) if nums.is_empty() => CellVal::Error(CalcError::DivZero),
                Ok(nums) => CellVal::Number(nums.iter().sum::<f64>() / nums.len() as f64),
                Err(e) => CellVal::Error(e),
            },
            "MIN" => match self.flatten_numeric_args(args, default_sheet) {
                Ok(nums) if nums.is_empty() => CellVal::Number(0.0),
                Ok(nums) => CellVal::Number(nums.into_iter().fold(f64::INFINITY, f64::min)),
                Err(e) => CellVal::Error(e),
            },
            "MAX" => match self.flatten_numeric_args(args, default_sheet) {
                Ok(nums) if nums.is_empty() => CellVal::Number(0.0),
                Ok(nums) => CellVal::Number(nums.into_iter().fold(f64::NEG_INFINITY, f64::max)),
                Err(e) => CellVal::Error(e),
            },
            "COUNT" => match self.flatten_numeric_args(args, default_sheet) {
                Ok(nums) => CellVal::Number(nums.len() as f64),
                Err(e) => CellVal::Error(e),
            },
            "COUNTA" => {
                let mut count = 0usize;
                for arg in args {
                    match self.eval_ast_val(arg, default_sheet) {
                        EvalVal::Range(addr) => match self.collect_range_cells(&addr) {
                            Ok(vals) => {
                                count += vals
                                    .into_iter()
                                    .filter(|v| !matches!(v, CellVal::Empty))
                                    .count();
                            }
                            Err(e) => return CellVal::Error(e),
                        },
                        EvalVal::Scalar(v) => {
                            if let CellVal::Error(e) = v {
                                return CellVal::Error(e);
                            }
                            if !matches!(v, CellVal::Empty) {
                                count += 1;
                            }
                        }
                    }
                }
                CellVal::Number(count as f64)
            }
            "AND" => self.eval_logic_fold(args, default_sheet, true),
            "OR" => self.eval_logic_fold(args, default_sheet, false),
            "NOT" => {
                if args.len() != 1 {
                    return CellVal::Error(CalcError::Value("NOT expects 1 arg".into()));
                }
                match to_bool(&self.eval_ast_scalar(&args[0], default_sheet)) {
                    Ok(b) => CellVal::Bool(!b),
                    Err(e) => CellVal::Error(e),
                }
            }
            "ROUND" => {
                if args.len() != 2 {
                    return CellVal::Error(CalcError::Value("ROUND expects 2 args".into()));
                }
                let val = self.eval_ast_scalar(&args[0], default_sheet);
                let digits = self.eval_ast_scalar(&args[1], default_sheet);
                match (to_number(&val), to_number(&digits)) {
                    (Ok(n), Ok(d)) => {
                        let factor = 10f64.powi(d.trunc() as i32);
                        CellVal::Number((n * factor).round() / factor)
                    }
                    (Err(e), _) | (_, Err(e)) => CellVal::Error(e),
                }
            }
            "ABS" | "SQRT" | "LN" | "LOG10" | "EXP" | "FLOOR" | "CEIL" => {
                if args.len() != 1 {
                    return CellVal::Error(CalcError::Value(format!("{upper} expects 1 arg")));
                }
                let v = self.eval_ast_scalar(&args[0], default_sheet);
                let n = match to_number(&v) {
                    Ok(n) => n,
                    Err(e) => return CellVal::Error(e),
                };
                let res = match upper.as_str() {
                    "ABS" => n.abs(),
                    "SQRT" => {
                        if n < 0.0 {
                            return CellVal::Error(CalcError::Value("sqrt of negative".into()));
                        }
                        n.sqrt()
                    }
                    "LN" => {
                        if n <= 0.0 {
                            return CellVal::Error(CalcError::Value("ln <= 0".into()));
                        }
                        n.ln()
                    }
                    "LOG10" => {
                        if n <= 0.0 {
                            return CellVal::Error(CalcError::Value("log10 <= 0".into()));
                        }
                        n.log10()
                    }
                    "EXP" => n.exp(),
                    "FLOOR" => n.floor(),
                    "CEIL" => n.ceil(),
                    _ => unreachable!(),
                };
                CellVal::Number(res)
            }
            "POW" => {
                if args.len() != 2 {
                    return CellVal::Error(CalcError::Value("POW expects 2 args".into()));
                }
                let a = self.eval_ast_scalar(&args[0], default_sheet);
                let b = self.eval_ast_scalar(&args[1], default_sheet);
                match (to_number(&a), to_number(&b)) {
                    (Ok(x), Ok(y)) => CellVal::Number(x.powf(y)),
                    (Err(e), _) | (_, Err(e)) => CellVal::Error(e),
                }
            }
            "SUMIF" | "COUNTIF" => self.eval_conditional_agg(&upper, args, default_sheet),
            "NPV" => {
                if args.len() < 2 {
                    return CellVal::Error(CalcError::Value(
                        "NPV expects rate and cashflows".into(),
                    ));
                }
                let rate = match to_number(&self.eval_ast_scalar(&args[0], default_sheet)) {
                    Ok(r) => r,
                    Err(e) => return CellVal::Error(e),
                };
                if (1.0 + rate).abs() < 1e-12 {
                    return CellVal::Error(CalcError::DivZero);
                }
                let flows = match self.flatten_numeric_args(&args[1..], default_sheet) {
                    Ok(f) => f,
                    Err(e) => return CellVal::Error(e),
                };
                let npv = flows
                    .iter()
                    .enumerate()
                    .map(|(i, cf)| cf / (1.0 + rate).powi((i + 1) as i32))
                    .sum();
                CellVal::Number(npv)
            }
            "PMT" => {
                if !(3..=5).contains(&args.len()) {
                    return CellVal::Error(CalcError::Value("PMT expects 3 to 5 args".into()));
                }
                let rate = match to_number(&self.eval_ast_scalar(&args[0], default_sheet)) {
                    Ok(v) => v,
                    Err(e) => return CellVal::Error(e),
                };
                let nper = match to_number(&self.eval_ast_scalar(&args[1], default_sheet)) {
                    Ok(v) => v,
                    Err(e) => return CellVal::Error(e),
                };
                let pv = match to_number(&self.eval_ast_scalar(&args[2], default_sheet)) {
                    Ok(v) => v,
                    Err(e) => return CellVal::Error(e),
                };
                let fv = if args.len() >= 4 {
                    match to_number(&self.eval_ast_scalar(&args[3], default_sheet)) {
                        Ok(v) => v,
                        Err(e) => return CellVal::Error(e),
                    }
                } else {
                    0.0
                };
                let pmt_type = if args.len() == 5 {
                    match to_number(&self.eval_ast_scalar(&args[4], default_sheet)) {
                        Ok(v) => v,
                        Err(e) => return CellVal::Error(e),
                    }
                } else {
                    0.0
                };
                if nper.abs() < 1e-12 {
                    return CellVal::Error(CalcError::DivZero);
                }
                if rate.abs() < 1e-12 {
                    CellVal::Number(-(pv + fv) / nper)
                } else {
                    let pvif = (1.0 + rate).powf(nper);
                    let denom = (1.0 + rate * pmt_type) * (pvif - 1.0);
                    if denom.abs() < 1e-12 {
                        CellVal::Error(CalcError::DivZero)
                    } else {
                        CellVal::Number(-((pv * pvif + fv) * rate) / denom)
                    }
                }
            }
            "IRR" => {
                if !(1..=2).contains(&args.len()) {
                    return CellVal::Error(CalcError::Value("IRR expects 1 or 2 args".into()));
                }
                let flows = match self.flatten_numeric_args(&args[..1], default_sheet) {
                    Ok(f) => f,
                    Err(e) => return CellVal::Error(e),
                };
                let guess = if args.len() == 2 {
                    match to_number(&self.eval_ast_scalar(&args[1], default_sheet)) {
                        Ok(g) => g,
                        Err(e) => return CellVal::Error(e),
                    }
                } else {
                    0.1
                };
                compute_irr(&flows, guess)
            }
            "CONCAT" => {
                let mut out = String::new();
                for arg in args {
                    match self.eval_ast_val(arg, default_sheet) {
                        EvalVal::Scalar(CellVal::Error(e)) => return CellVal::Error(e),
                        EvalVal::Scalar(v) => out.push_str(&format_value(&v, FormatSpec::Auto)),
                        EvalVal::Range(addr) => match self.collect_range_cells(&addr) {
                            Ok(vals) => {
                                for v in vals {
                                    if let CellVal::Error(e) = v {
                                        return CellVal::Error(e);
                                    }
                                    out.push_str(&format_value(&v, FormatSpec::Auto));
                                }
                            }
                            Err(e) => return CellVal::Error(e),
                        },
                    }
                }
                CellVal::Text(out)
            }
            "LEN" => {
                if args.len() != 1 {
                    return CellVal::Error(CalcError::Value("LEN expects 1 arg".into()));
                }
                let v = self.eval_ast_scalar(&args[0], default_sheet);
                if let CellVal::Error(e) = v {
                    return CellVal::Error(e);
                }
                let s = format_value(&v, FormatSpec::Auto);
                CellVal::Number(s.chars().count() as f64)
            }
            _ => CellVal::Error(CalcError::Name(raw_name.to_owned())),
        }
    }

    fn eval_logic_fold(
        &mut self,
        args: &[ExprNode],
        default_sheet: Option<&str>,
        is_and: bool,
    ) -> CellVal {
        let mut saw_any = false;
        let mut acc = is_and;
        for arg in args {
            match self.eval_ast_val(arg, default_sheet) {
                EvalVal::Range(addr) => match self.collect_range_cells(&addr) {
                    Ok(vals) => {
                        for v in vals {
                            match v {
                                CellVal::Error(e) => return CellVal::Error(e),
                                CellVal::Empty => {}
                                other => {
                                    let b = match to_bool(&other) {
                                        Ok(b) => b,
                                        Err(e) => return CellVal::Error(e),
                                    };
                                    saw_any = true;
                                    acc = if is_and { acc && b } else { acc || b };
                                }
                            }
                        }
                    }
                    Err(e) => return CellVal::Error(e),
                },
                EvalVal::Scalar(v) => match to_bool(&v) {
                    Ok(b) => {
                        saw_any = true;
                        acc = if is_and { acc && b } else { acc || b };
                    }
                    Err(e) => return CellVal::Error(e),
                },
            }
        }
        if !saw_any {
            CellVal::Error(CalcError::Value("no boolean values".into()))
        } else {
            CellVal::Bool(acc)
        }
    }

    fn eval_conditional_agg(
        &mut self,
        name: &str,
        args: &[ExprNode],
        default_sheet: Option<&str>,
    ) -> CellVal {
        let expected_range = match name {
            "COUNTIF" => 2..=2,
            "SUMIF" => 2..=3,
            _ => unreachable!(),
        };
        if !expected_range.contains(&args.len()) {
            return CellVal::Error(CalcError::Value(format!("{name} wrong arg count")));
        }
        let EvalVal::Range(crit_addr) = self.eval_ast_val(&args[0], default_sheet) else {
            return CellVal::Error(CalcError::Value(format!("{name} expects range first")));
        };
        let crit_vals = match self.collect_range_cells(&crit_addr) {
            Ok(v) => v,
            Err(e) => return CellVal::Error(e),
        };
        let crit_scalar = self.eval_ast_scalar(&args[1], default_sheet);
        if let CellVal::Error(e) = crit_scalar {
            return CellVal::Error(e);
        }
        let criteria = parse_criteria(&crit_scalar);

        let sum_vals = if name == "SUMIF" && args.len() == 3 {
            let EvalVal::Range(sum_addr) = self.eval_ast_val(&args[2], default_sheet) else {
                return CellVal::Error(CalcError::Value("SUMIF expects range as 3rd arg".into()));
            };
            match self.collect_range_cells(&sum_addr) {
                Ok(v) => v,
                Err(e) => return CellVal::Error(e),
            }
        } else {
            crit_vals.clone()
        };

        let mut count = 0usize;
        let mut total = 0.0f64;
        for (idx, cval) in crit_vals.iter().enumerate() {
            if let CellVal::Error(e) = cval {
                return CellVal::Error(e.clone());
            }
            if matches_criteria(cval, &criteria) {
                count += 1;
                if name == "SUMIF"
                    && let Some(sval) = sum_vals.get(idx)
                {
                    match sval {
                        CellVal::Error(e) => return CellVal::Error(e.clone()),
                        CellVal::Number(n) => total += n,
                        _ => {}
                    }
                }
            }
        }

        if name == "COUNTIF" {
            CellVal::Number(count as f64)
        } else {
            CellVal::Number(total)
        }
    }
}

fn compute_irr(flows: &[f64], guess: f64) -> CellVal {
    if flows.len() < 2 {
        return CellVal::Error(CalcError::Value("IRR needs >= 2 cash flows".into()));
    }
    let has_pos = flows.iter().any(|&v| v > 0.0);
    let has_neg = flows.iter().any(|&v| v < 0.0);
    if !has_pos || !has_neg {
        return CellVal::Error(CalcError::Value("IRR needs sign change".into()));
    }

    let eval_f = |r: f64| -> (f64, f64) {
        let mut f = 0.0;
        let mut df = 0.0;
        for (t, &cf) in flows.iter().enumerate() {
            let ti = t as i32;
            let denom = (1.0 + r).powi(ti);
            f += cf / denom;
            if t > 0 {
                df -= (t as f64) * cf / (1.0 + r).powi(ti + 1);
            }
        }
        (f, df)
    };

    let mut r = guess;
    for _ in 0..100 {
        if r <= -0.9999 {
            break;
        }
        let (f, df) = eval_f(r);
        if f.abs() < 1e-9 {
            return CellVal::Number(r);
        }
        if df.abs() < 1e-12 {
            break;
        }
        let next = r - f / df;
        if (next - r).abs() < 1e-10 {
            return CellVal::Number(next);
        }
        r = next;
    }

    // Fallback bisection across [-0.95, 10.0]
    let mut lo = -0.95f64;
    let mut hi = 10.0f64;
    let mut flo = eval_f(lo).0;
    let fhi = eval_f(hi).0;
    if flo * fhi > 0.0 {
        return CellVal::Error(CalcError::Value("IRR did not converge".into()));
    }
    for _ in 0..120 {
        let mid = 0.5 * (lo + hi);
        let fmid = eval_f(mid).0;
        if fmid.abs() < 1e-9 || (hi - lo) < 1e-10 {
            return CellVal::Number(mid);
        }
        if flo * fmid <= 0.0 {
            hi = mid;
        } else {
            lo = mid;
            flo = fmid;
        }
    }
    CellVal::Number(0.5 * (lo + hi))
}

enum Criteria {
    Cmp(CmpOp, CellVal),
}

fn parse_criteria(val: &CellVal) -> Criteria {
    match val {
        CellVal::Text(s) => {
            let t = s.trim();
            for (prefix, op) in [
                (">=", CmpOp::Ge),
                ("<=", CmpOp::Le),
                ("<>", CmpOp::Ne),
                ("!=", CmpOp::Ne),
                (">", CmpOp::Gt),
                ("<", CmpOp::Lt),
                ("=", CmpOp::Eq),
            ] {
                if let Some(rest) = t.strip_prefix(prefix) {
                    return Criteria::Cmp(op, parse_literal_cell(rest.trim()));
                }
            }
            Criteria::Cmp(CmpOp::Eq, CellVal::Text(t.to_owned()))
        }
        other => Criteria::Cmp(CmpOp::Eq, other.clone()),
    }
}

fn matches_criteria(cell: &CellVal, criteria: &Criteria) -> bool {
    let Criteria::Cmp(op, rhs) = criteria;
    match compare_values(*op, cell.clone(), rhs.clone()) {
        CellVal::Bool(b) => b,
        _ => false,
    }
}

#[derive(Debug, Clone)]
struct RangeAddr {
    sheet_key: String,
    r1: usize,
    c1: usize,
    r2: usize,
    c2: usize,
}

enum EvalVal {
    Scalar(CellVal),
    Range(RangeAddr),
}

#[derive(Debug, Clone, Copy)]
enum UnaryOp {
    Plus,
    Minus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, Copy)]
enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Concat,
    Cmp(CmpOp),
}

#[derive(Debug, Clone)]
enum ExprNode {
    Number(f64),
    Text(String),
    Bool(bool),
    Param(String),
    CellRef {
        sheet: Option<String>,
        row: usize,
        col: usize,
    },
    RangeRef {
        sheet: Option<String>,
        r1: usize,
        c1: usize,
        r2: usize,
        c2: usize,
    },
    Unary {
        op: UnaryOp,
        inner: Box<ExprNode>,
    },
    Binary {
        op: BinOp,
        left: Box<ExprNode>,
        right: Box<ExprNode>,
    },
    Call {
        name: String,
        args: Vec<ExprNode>,
    },
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Str(String),
    Bool(bool),
    Ident(String),
    SheetPrefix(String),
    LParen,
    RParen,
    Comma,
    Colon,
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Amp,
    Cmp(CmpOp),
}

fn tokenize_formula(input: &str) -> Result<Vec<Token>, CalcError> {
    let bytes = input.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0usize;

    while i < bytes.len() {
        let ch = input[i..].chars().next().unwrap_or(' ');
        if ch.is_whitespace() {
            i += ch.len_utf8();
            continue;
        }

        match bytes[i] {
            b'(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            b')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            b',' => {
                tokens.push(Token::Comma);
                i += 1;
            }
            b':' => {
                tokens.push(Token::Colon);
                i += 1;
            }
            b'+' => {
                tokens.push(Token::Plus);
                i += 1;
            }
            b'-' => {
                tokens.push(Token::Minus);
                i += 1;
            }
            b'*' => {
                tokens.push(Token::Star);
                i += 1;
            }
            b'/' => {
                tokens.push(Token::Slash);
                i += 1;
            }
            b'^' => {
                tokens.push(Token::Caret);
                i += 1;
            }
            b'&' => {
                tokens.push(Token::Amp);
                i += 1;
            }
            b'=' => {
                tokens.push(Token::Cmp(CmpOp::Eq));
                i += 1;
            }
            b'<' => {
                if bytes.get(i + 1) == Some(&b'>') {
                    tokens.push(Token::Cmp(CmpOp::Ne));
                    i += 2;
                } else if bytes.get(i + 1) == Some(&b'=') {
                    tokens.push(Token::Cmp(CmpOp::Le));
                    i += 2;
                } else {
                    tokens.push(Token::Cmp(CmpOp::Lt));
                    i += 1;
                }
            }
            b'>' => {
                if bytes.get(i + 1) == Some(&b'=') {
                    tokens.push(Token::Cmp(CmpOp::Ge));
                    i += 2;
                } else {
                    tokens.push(Token::Cmp(CmpOp::Gt));
                    i += 1;
                }
            }
            b'!' if bytes.get(i + 1) == Some(&b'=') => {
                tokens.push(Token::Cmp(CmpOp::Ne));
                i += 2;
            }
            b'\'' | b'"' => {
                let quote = bytes[i];
                if quote == b'\''
                    && let Some((sheet_name, next_pos)) = scan_quoted_sheet_prefix(input, i)
                {
                    tokens.push(Token::SheetPrefix(sheet_name));
                    i = next_pos;
                    continue;
                }
                let (lit, next_pos) = parse_quoted_literal(input, quote, i)?;
                tokens.push(Token::Str(lit));
                i = next_pos;
            }
            b'0'..=b'9' => {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                    i += 1;
                }
                if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
                    let save = i;
                    i += 1;
                    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                        i += 1;
                    }
                    if i < bytes.len() && bytes[i].is_ascii_digit() {
                        while i < bytes.len() && bytes[i].is_ascii_digit() {
                            i += 1;
                        }
                    } else {
                        i = save;
                    }
                }
                let raw = &input[start..i];
                let mut num = raw
                    .parse::<f64>()
                    .map_err(|_| CalcError::Syntax(format!("invalid number `{raw}`")))?;
                if i < bytes.len() && bytes[i] == b'%' {
                    num /= 100.0;
                    i += 1;
                }
                tokens.push(Token::Number(num));
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'$' => {
                // Scan ahead for a sheet prefix `<sheet_id>!` (which may contain `-` or `:`).
                if let Some((sheet_name, bang_pos)) = scan_sheet_prefix(input, i) {
                    tokens.push(Token::SheetPrefix(sheet_name.to_owned()));
                    i = bang_pos + 1;
                    continue;
                }
                let start = i;
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric()
                        || bytes[i] == b'_'
                        || bytes[i] == b'$'
                        || bytes[i] == b'.')
                {
                    i += 1;
                }
                let ident = &input[start..i];
                if ident.eq_ignore_ascii_case("true") {
                    tokens.push(Token::Bool(true));
                } else if ident.eq_ignore_ascii_case("false") {
                    tokens.push(Token::Bool(false));
                } else {
                    tokens.push(Token::Ident(ident.to_owned()));
                }
            }
            other => {
                return Err(CalcError::Syntax(format!(
                    "unexpected character `{}`",
                    other as char
                )));
            }
        }
    }

    Ok(tokens)
}

fn scan_quoted_sheet_prefix(input: &str, start: usize) -> Option<(String, usize)> {
    let bytes = input.as_bytes();
    let mut j = start + 1;
    while j < bytes.len() && bytes[j] != b'\'' {
        if bytes[j] == b'\\' && j + 1 < bytes.len() {
            j += 2;
        } else {
            j += 1;
        }
    }
    if j < bytes.len() && bytes.get(j + 1) == Some(&b'!') && j > start + 1 {
        Some((input[start + 1..j].to_owned(), j + 2))
    } else {
        None
    }
}

fn parse_quoted_literal(
    input: &str,
    quote: u8,
    start: usize,
) -> Result<(String, usize), CalcError> {
    let bytes = input.as_bytes();
    let mut i = start + 1;
    let mut s = String::new();
    while i < bytes.len() {
        if bytes[i] == quote {
            if bytes.get(i + 1) == Some(&quote) {
                s.push(quote as char);
                i += 2;
                continue;
            }
            return Ok((s, i + 1));
        }
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            s.push(bytes[i + 1] as char);
            i += 2;
            continue;
        }
        let c = input[i..].chars().next().unwrap_or(' ');
        s.push(c);
        i += c.len_utf8();
    }
    Err(CalcError::Syntax("unterminated string literal".into()))
}

fn scan_sheet_prefix(input: &str, start: usize) -> Option<(&str, usize)> {
    let bytes = input.as_bytes();
    let mut i = start;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'!' && i > start {
            return Some((&input[start..i], i));
        }
        if b == b'-' {
            if parse_cell_coord(&input[start..i]).is_some() {
                return None;
            }
            i += 1;
        } else if b.is_ascii_alphanumeric() || b == b'_' || b == b':' {
            i += 1;
        } else {
            return None;
        }
    }
    None
}

struct ExprParser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl ExprParser<'_> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn bump(&mut self) -> Option<Token> {
        let t = self.tokens.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn parse_expr(&mut self) -> Result<ExprNode, CalcError> {
        self.parse_cmp()
    }

    fn parse_cmp(&mut self) -> Result<ExprNode, CalcError> {
        let mut lhs = self.parse_concat()?;
        while let Some(Token::Cmp(op)) = self.peek().cloned() {
            self.pos += 1;
            let rhs = self.parse_concat()?;
            lhs = ExprNode::Binary {
                op: BinOp::Cmp(op),
                left: Box::new(lhs),
                right: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_concat(&mut self) -> Result<ExprNode, CalcError> {
        let mut lhs = self.parse_add()?;
        while matches!(self.peek(), Some(Token::Amp)) {
            self.pos += 1;
            let rhs = self.parse_add()?;
            lhs = ExprNode::Binary {
                op: BinOp::Concat,
                left: Box::new(lhs),
                right: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_add(&mut self) -> Result<ExprNode, CalcError> {
        let mut lhs = self.parse_mul()?;
        loop {
            let op = match self.peek() {
                Some(Token::Plus) => BinOp::Add,
                Some(Token::Minus) => BinOp::Sub,
                _ => break,
            };
            self.pos += 1;
            let rhs = self.parse_mul()?;
            lhs = ExprNode::Binary {
                op,
                left: Box::new(lhs),
                right: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self) -> Result<ExprNode, CalcError> {
        let mut lhs = self.parse_pow()?;
        loop {
            let op = match self.peek() {
                Some(Token::Star) => BinOp::Mul,
                Some(Token::Slash) => BinOp::Div,
                _ => break,
            };
            self.pos += 1;
            let rhs = self.parse_pow()?;
            lhs = ExprNode::Binary {
                op,
                left: Box::new(lhs),
                right: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_pow(&mut self) -> Result<ExprNode, CalcError> {
        let lhs = self.parse_unary()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.pos += 1;
            let rhs = self.parse_pow()?;
            return Ok(ExprNode::Binary {
                op: BinOp::Pow,
                left: Box::new(lhs),
                right: Box::new(rhs),
            });
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<ExprNode, CalcError> {
        match self.peek() {
            Some(Token::Plus) => {
                self.pos += 1;
                Ok(ExprNode::Unary {
                    op: UnaryOp::Plus,
                    inner: Box::new(self.parse_unary()?),
                })
            }
            Some(Token::Minus) => {
                self.pos += 1;
                Ok(ExprNode::Unary {
                    op: UnaryOp::Minus,
                    inner: Box::new(self.parse_unary()?),
                })
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<ExprNode, CalcError> {
        match self.bump() {
            Some(Token::Number(n)) => Ok(ExprNode::Number(n)),
            Some(Token::Str(s)) => Ok(ExprNode::Text(s)),
            Some(Token::Bool(b)) => Ok(ExprNode::Bool(b)),
            Some(Token::LParen) => {
                let inner = self.parse_expr()?;
                if !matches!(self.bump(), Some(Token::RParen)) {
                    return Err(CalcError::Syntax("expected `)`".into()));
                }
                Ok(inner)
            }
            Some(Token::SheetPrefix(sheet)) => {
                let Some(Token::Ident(cell1)) = self.bump() else {
                    return Err(CalcError::Syntax(format!(
                        "expected cell reference after `{sheet}!`"
                    )));
                };
                self.finish_cell_or_range(Some(sheet), &cell1)
            }
            Some(Token::Ident(ident)) => {
                if matches!(self.peek(), Some(Token::LParen)) {
                    self.pos += 1;
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some(Token::RParen)) {
                        loop {
                            args.push(self.parse_expr()?);
                            match self.peek() {
                                Some(Token::Comma) => {
                                    self.pos += 1;
                                }
                                Some(Token::RParen) => break,
                                _ => {
                                    return Err(CalcError::Syntax(
                                        "expected `,` or `)` in call".into(),
                                    ));
                                }
                            }
                        }
                    }
                    self.pos += 1;
                    return Ok(ExprNode::Call { name: ident, args });
                }
                if let Some(param_name) = ident.strip_prefix("params.") {
                    return Ok(ExprNode::Param(param_name.to_owned()));
                }
                if let Ok(node) = self.finish_cell_or_range(None, &ident) {
                    return Ok(node);
                }
                Err(CalcError::Name(ident))
            }
            other => Err(CalcError::Syntax(format!("unexpected token `{other:?}`"))),
        }
    }

    fn finish_cell_or_range(
        &mut self,
        sheet: Option<String>,
        first: &str,
    ) -> Result<ExprNode, CalcError> {
        let Some((r1, c1)) = parse_cell_coord(first) else {
            return Err(CalcError::Ref(first.to_owned()));
        };
        if matches!(self.peek(), Some(Token::Colon)) {
            self.pos += 1;
            let Some(Token::Ident(second)) = self.bump() else {
                return Err(CalcError::Syntax("expected end cell after `:`".into()));
            };
            let Some((r2, c2)) = parse_cell_coord(&second) else {
                return Err(CalcError::Ref(second));
            };
            return Ok(ExprNode::RangeRef {
                sheet,
                r1,
                c1,
                r2,
                c2,
            });
        }
        Ok(ExprNode::CellRef {
            sheet,
            row: r1,
            col: c1,
        })
    }
}

fn resolve_column_format(sheet: &SheetBlock, col_0based: usize) -> FormatSpec {
    let letters = col_to_letters(col_0based);
    if let Some(fmt) = sheet.column_formats.get(&letters) {
        return *fmt;
    }
    if let Some(fmt) = sheet.column_formats.get(&(col_0based + 1).to_string()) {
        return *fmt;
    }
    if let Some(header) = sheet.headers.get(col_0based)
        && let Some(fmt) = sheet
            .column_formats
            .get(&header.raw.trim().to_ascii_uppercase())
    {
        return *fmt;
    }
    FormatSpec::Auto
}

/// Converts a 0-based column index into Excel column letters (`0 -> "A"`, `26 -> "AA"`).
pub fn col_to_letters(mut col: usize) -> String {
    let mut chars = Vec::new();
    loop {
        let rem = col % 26;
        chars.push((b'A' + rem as u8) as char);
        if col < 26 {
            break;
        }
        col = col / 26 - 1;
    }
    chars.into_iter().rev().collect()
}

/// Parses an Excel cell coordinate like `"C4"` or `"$B$12"` into `(row_1based, col_0based)`.
pub fn parse_cell_coord(raw: &str) -> Option<(usize, usize)> {
    let cleaned = raw.trim().replace('$', "");
    let bytes = cleaned.as_bytes();
    let split = bytes.iter().position(|b| b.is_ascii_digit())?;
    if split == 0 || split == bytes.len() {
        return None;
    }
    let letters = &cleaned[..split];
    let digits = &cleaned[split..];
    if !letters.bytes().all(|b| b.is_ascii_alphabetic())
        || !digits.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let mut col = 0usize;
    for b in letters.bytes() {
        let d = (b.to_ascii_uppercase() - b'A') as usize + 1;
        col = col * 26 + d;
    }
    let row = digits.parse::<usize>().ok()?;
    if row == 0 {
        return None;
    }
    Some((row, col - 1))
}

fn parse_literal_cell(trimmed: &str) -> CellVal {
    if trimmed.is_empty() {
        return CellVal::Empty;
    }
    if trimmed.eq_ignore_ascii_case("true") {
        return CellVal::Bool(true);
    }
    if trimmed.eq_ignore_ascii_case("false") {
        return CellVal::Bool(false);
    }
    if let Some(pct_body) = trimmed.strip_suffix('%')
        && let Ok(num) = pct_body.trim().parse::<f64>()
        && num.is_finite()
    {
        return CellVal::Number(num / 100.0);
    }
    if let Ok(num) = trimmed.parse::<f64>()
        && num.is_finite()
    {
        return CellVal::Number(num);
    }
    CellVal::Text(trimmed.to_owned())
}

fn to_number(val: &CellVal) -> Result<f64, CalcError> {
    match val {
        CellVal::Empty => Ok(0.0),
        CellVal::Number(n) => Ok(*n),
        CellVal::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
        CellVal::Text(s) => match parse_literal_cell(s.trim()) {
            CellVal::Number(n) => Ok(n),
            CellVal::Empty => Ok(0.0),
            _ => Err(CalcError::Value(format!("cannot coerce `{s}` to number"))),
        },
        CellVal::Error(e) => Err(e.clone()),
    }
}

fn to_bool(val: &CellVal) -> Result<bool, CalcError> {
    match val {
        CellVal::Empty => Ok(false),
        CellVal::Bool(b) => Ok(*b),
        CellVal::Number(n) => Ok(n.abs() > 1e-12),
        CellVal::Text(s) => {
            if s.eq_ignore_ascii_case("true") {
                Ok(true)
            } else if s.eq_ignore_ascii_case("false") {
                Ok(false)
            } else {
                Err(CalcError::Value(format!("cannot coerce `{s}` to bool")))
            }
        }
        CellVal::Error(e) => Err(e.clone()),
    }
}

fn apply_unary(op: UnaryOp, val: CellVal) -> CellVal {
    match to_number(&val) {
        Ok(n) => CellVal::Number(match op {
            UnaryOp::Plus => n,
            UnaryOp::Minus => -n,
        }),
        Err(e) => CellVal::Error(e),
    }
}

fn apply_binary(op: BinOp, left: CellVal, right: CellVal) -> CellVal {
    if let CellVal::Error(e) = left {
        return CellVal::Error(e);
    }
    if let CellVal::Error(e) = right {
        return CellVal::Error(e);
    }
    match op {
        BinOp::Concat => CellVal::Text(format!(
            "{}{}",
            format_value(&left, FormatSpec::Auto),
            format_value(&right, FormatSpec::Auto)
        )),
        BinOp::Cmp(cmp) => compare_values(cmp, left, right),
        BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Pow => {
            let a = match to_number(&left) {
                Ok(n) => n,
                Err(e) => return CellVal::Error(e),
            };
            let b = match to_number(&right) {
                Ok(n) => n,
                Err(e) => return CellVal::Error(e),
            };
            match op {
                BinOp::Add => CellVal::Number(a + b),
                BinOp::Sub => CellVal::Number(a - b),
                BinOp::Mul => CellVal::Number(a * b),
                BinOp::Div => {
                    if b.abs() < 1e-15 {
                        CellVal::Error(CalcError::DivZero)
                    } else {
                        CellVal::Number(a / b)
                    }
                }
                BinOp::Pow => CellVal::Number(a.powf(b)),
                _ => unreachable!(),
            }
        }
    }
}

fn compare_values(op: CmpOp, left: CellVal, right: CellVal) -> CellVal {
    if let CellVal::Error(e) = left {
        return CellVal::Error(e);
    }
    if let CellVal::Error(e) = right {
        return CellVal::Error(e);
    }

    let ord = match (&left, &right) {
        (CellVal::Empty, CellVal::Empty) => Some(std::cmp::Ordering::Equal),
        (CellVal::Number(a), CellVal::Number(b)) => compare_floats(*a, *b),
        (CellVal::Number(a), CellVal::Empty) => compare_floats(*a, 0.0),
        (CellVal::Empty, CellVal::Number(b)) => compare_floats(0.0, *b),
        (CellVal::Bool(a), CellVal::Bool(b)) => Some(a.cmp(b)),
        _ => {
            let la = format_value(&left, FormatSpec::Auto).to_lowercase();
            let rb = format_value(&right, FormatSpec::Auto).to_lowercase();
            Some(la.cmp(&rb))
        }
    };

    let Some(ordering) = ord else {
        return CellVal::Error(CalcError::Value("incomparable values".into()));
    };
    let result = match op {
        CmpOp::Eq => ordering == std::cmp::Ordering::Equal,
        CmpOp::Ne => ordering != std::cmp::Ordering::Equal,
        CmpOp::Lt => ordering == std::cmp::Ordering::Less,
        CmpOp::Le => ordering != std::cmp::Ordering::Greater,
        CmpOp::Gt => ordering == std::cmp::Ordering::Greater,
        CmpOp::Ge => ordering != std::cmp::Ordering::Less,
    };
    CellVal::Bool(result)
}

fn compare_floats(a: f64, b: f64) -> Option<std::cmp::Ordering> {
    if (a - b).abs() < 1e-12 {
        Some(std::cmp::Ordering::Equal)
    } else {
        a.partial_cmp(&b)
    }
}
