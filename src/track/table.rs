//! The plain version: every step of a [`Trace`] as a table.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::io::{self, Write};
use std::iter::Peekable;
use std::slice::Iter;

use shuntvm::token::{Function, Operator, Token};
use shuntvm::{ShuntError, Step, Trace};

/// The widest a siding, output or stack cell gets. Keeps the text linear in the number of steps.
const MAX_CELL: usize = 32;
/// The longest label. Every `f64` in shortest form fits, so only names are ever cut.
const MAX_LABEL: usize = 24;

const PLAIN: &str = "";
const NUMBER: &str = "33";
const NAME: &str = "36";
// The basic colours have no orange: bold yellow keeps operators apart from numbers.
const OPERATOR: &str = "1;33";
const FAILURE: &str = "31";

/// Writes the parser and VM steps of `trace` as two tables. Does not write the result.
pub fn write(out: &mut dyn Write, trace: &Trace, color: bool) -> io::Result<()> {
    let mut steps = trace.steps.iter().peekable();
    let mut tokens = Vec::new();
    let mut names = Vec::new();
    while let Some(step) =
        steps.next_if(|step| matches!(step, Step::Lex { .. } | Step::SetAside(_)))
    {
        match step {
            Step::Lex { token, .. } => tokens.push(token),
            Step::SetAside(name) => names.push(name),
            _ => {}
        }
    }

    let mut sections = Vec::new();
    if !names.is_empty() {
        let mut line = Cell::new(color);
        line.add("set aside for now: ", PLAIN);
        line.join(names.iter().rev().map(|name| (shorten(name), NAME)), " = ");
        line.add(" =", PLAIN);
        sections.push(line.text + "\n");
    }

    let mut yard = Yard {
        steps,
        siding: Vec::new(),
        output: Vec::new(),
        rows: Vec::new(),
        color,
    };
    // Each name set aside took its `=` with it.
    yard.run(tokens.into_iter().skip(names.len() * 2), &trace.result);
    let columns = [("read", 3), ("siding", 5), ("output", 4), ("why", 0)];
    sections.extend(table("SHUNTING YARD", &columns, &yard.rows));

    let rows = stack_rows(yard.steps, &yard.output, &trace.result, color);
    sections.extend(table("STACK MACHINE", &[("run", 4), ("stack", 0)], &rows));

    out.write_all(sections.join("\n").as_bytes())
}

/// Text with its colour codes, and the width it has on screen.
struct Cell {
    text: String,
    width: usize,
    color: bool,
}

impl Cell {
    const fn new(color: bool) -> Self {
        Self {
            text: String::new(),
            width: 0,
            color,
        }
    }

    fn of(text: &str, code: &str, color: bool) -> Self {
        let mut cell = Self::new(color);
        cell.add(text, code);
        cell
    }

    fn add(&mut self, text: &str, code: &str) {
        self.width += text.chars().count();
        if self.color && !code.is_empty() {
            self.text.extend(["\x1b[", code, "m", text, "\x1b[0m"]);
        } else {
            self.text.push_str(text);
        }
    }

    /// Adds as many items as fit, given last first, with a leading `…` if some are left out.
    fn join<S: AsRef<str>>(&mut self, items: impl Iterator<Item = (S, &'static str)>, gap: &str) {
        let mut room = MAX_CELL - 2;
        let mut shown = Vec::new();
        for (text, code) in items {
            let width = text.as_ref().chars().count() + gap.len();
            if width > room {
                self.add("… ", PLAIN);
                break;
            }
            room -= width;
            shown.push((text, code));
        }
        for (index, (text, code)) in shown.iter().rev().enumerate() {
            if index > 0 {
                self.add(gap, PLAIN);
            }
            self.add(text.as_ref(), code);
        }
    }
}

/// Lays out `rows` under a title and `(name, space after)` columns. `None` without rows.
fn table(title: &str, columns: &[(&str, usize)], rows: &[Vec<Cell>]) -> Option<String> {
    if rows.is_empty() {
        return None;
    }
    let mut widths: Vec<usize> = columns.iter().map(|(name, _)| name.len()).collect();
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = cell.width.max(*width);
        }
    }
    let header = columns
        .iter()
        .map(|(name, _)| Cell::of(name, PLAIN, false))
        .collect();

    let mut text = format!("{title}\n");
    for row in std::iter::once(&header).chain(rows) {
        // Held back until something follows, so that no line ends in spaces.
        let mut pad = 1;
        for ((cell, width), (_, gap)) in row.iter().zip(&widths).zip(columns) {
            if cell.width > 0 {
                text.extend(std::iter::repeat_n(' ', pad));
                text.push_str(&cell.text);
                pad = 0;
            }
            pad += width - cell.width + gap;
        }
        text.push('\n');
    }
    Some(text)
}

/// The parser's state, rebuilt from its steps.
struct Yard<'t> {
    steps: Peekable<Iter<'t, Step>>,
    siding: Vec<&'t Token>,
    output: Vec<(Cow<'t, str>, &'static str)>,
    rows: Vec<Vec<Cell>>,
    color: bool,
}

impl<'t> Yard<'t> {
    /// Adds a row for each token the parser read, then one for the end of the line.
    fn run(&mut self, tokens: impl Iterator<Item = &'t Token>, result: &Result<f64, ShuntError>) {
        for token in tokens {
            let why = match token {
                Token::Number(_) | Token::Identifier(_) => self.through(),
                Token::Func(_) | Token::LeftParen => self.hold(),
                Token::Op(op) => self.operator(*op),
                Token::RightParen => match self.close() {
                    Ok(why) => Some(why),
                    // The parser records no step for the `)` that stops it.
                    Err(left) if *result == Err(ShuntError::MismatchedParenthesis) => {
                        let left = if left.is_empty() {
                            String::new()
                        } else {
                            leave(&left) + ", but "
                        };
                        self.row(token, &format!("✗ {left}there is no ( to close"), FAILURE);
                        return;
                    }
                    Err(_) => None,
                },
                Token::Assign => {
                    // Nor for a `=` in the wrong place. The lexer accepts every `=`.
                    if *result == Err(ShuntError::InvalidToken(String::from("="))) {
                        self.row(token, "✗ = only works after a name at the start", FAILURE);
                    }
                    return;
                }
            };
            let Some(why) = why else { return };
            self.row(token, &why, PLAIN);
        }
        if !self.rows.is_empty() {
            self.end();
        }
    }

    fn row(&mut self, token: &Token, why: &str, code: &str) {
        let read = Cell::of(&label(token), ink(token), self.color);
        self.push_row(read, why, code);
    }

    fn push_row(&mut self, read: Cell, why: &str, code: &str) {
        let mut siding = Cell::new(self.color);
        let waiting = self.siding.iter().rev();
        siding.join(waiting.map(|token| (label(token), ink(token))), " ");
        let mut output = Cell::new(self.color);
        output.join(
            self.output.iter().rev().map(|(text, code)| (text, *code)),
            " ",
        );
        let why = Cell::of(why, code, self.color);
        self.rows.push(vec![read, siding, output, why]);
    }

    fn through(&mut self) -> Option<String> {
        let Some(Step::Through(token)) = self.steps.next_if(|s| matches!(s, Step::Through(_)))
        else {
            return None;
        };
        self.output.push((label(token), ink(token)));
        let kind = if matches!(token, Token::Number(_)) {
            "number"
        } else {
            "name"
        };
        Some(format!("{kind}: straight through"))
    }

    fn hold(&mut self) -> Option<String> {
        let Some(Step::Hold(token)) = self.steps.next_if(|s| matches!(s, Step::Hold(_))) else {
            return None;
        };
        self.siding.push(token);
        let why = if matches!(token, Token::LeftParen) {
            "opens a group"
        } else {
            "function: waits"
        };
        Some(String::from(why))
    }

    fn release_if(&mut self, wanted: impl Fn(&Token) -> bool) -> Option<&'t Token> {
        let step = self
            .steps
            .next_if(|step| matches!(step, Step::Release { token, .. } if wanted(token)))?;
        let Step::Release { token, .. } = step else {
            return None;
        };
        self.siding.pop();
        self.output.push((label(token), ink(token)));
        Some(token)
    }

    fn release_all(&mut self) -> Vec<&'t Token> {
        std::iter::from_fn(|| self.release_if(|_| true)).collect()
    }

    fn operator(&mut self, op: Operator) -> Option<String> {
        let left = self.release_all();
        let top = self.siding.last().copied();
        self.hold()?;

        let name = operator(op);
        if !left.is_empty() {
            let reason = why_leave(&left, op);
            return Some(format!("{reason}: {}, {name} waits", leave(&left)));
        }
        let rank = op.precedence();
        Some(match top {
            None => format!("siding empty: {name} waits"),
            Some(Token::Op(top)) if top.precedence() == rank => {
                format!("equal precedence ({rank}), right to left: the later {name} waits on top")
            }
            Some(Token::Op(top)) => format!(
                "{name} ({rank}) is tighter than {} ({}): waits on top",
                operator(*top),
                top.precedence()
            ),
            Some(_) => String::from("first in the group: waits"),
        })
    }

    /// Closes a group, or returns what left before the parser found no `(`.
    fn close(&mut self) -> Result<String, Vec<&'t Token>> {
        let left = self.release_all();
        if self
            .steps
            .next_if(|step| matches!(step, Step::CloseGroup))
            .is_none()
        {
            return Err(left);
        }
        self.siding.pop();
        // Only a function leaves because its group closed. Any other release belongs to the next `)`.
        let func = self.release_if(|token| matches!(token, Token::Func(_)));
        Ok(match (left.is_empty(), func) {
            (true, None) => String::from("closes the group"),
            (true, Some(func)) => format!("closes the group: {} leaves", label(func)),
            (false, None) => format!("closes the group: {}", leave(&left)),
            (false, Some(func)) => {
                format!("closes the group: {}, then {}", leave(&left), label(func))
            }
        })
    }

    fn end(&mut self) {
        let left = self.release_all();
        let (why, code) = match (self.siding.is_empty(), left.is_empty()) {
            (true, true) => ("line ends: nothing is waiting", PLAIN),
            (true, false) => ("line ends: siding empties from the top", PLAIN),
            // Everything but an unclosed `(` leaves at the end.
            (false, _) => ("✗ line ends, but a ( is still open", FAILURE),
        };
        self.push_row(Cell::of("end", PLAIN, self.color), why, code);
    }
}

/// Why `left`, which is not empty, had to go before `op` could wait.
fn why_leave(left: &[&Token], op: Operator) -> String {
    let rank = op.precedence();
    let name = operator(op);
    let ops: Vec<Operator> = left
        .iter()
        .filter_map(|token| match token {
            Token::Op(op) => Some(*op),
            _ => None,
        })
        .collect();

    let mut reasons = Vec::new();
    if ops.len() < left.len() {
        reasons.push(String::from("functions go first"));
    }
    match ops.as_slice() {
        [] => {}
        [only] => reasons.push(match only.precedence().cmp(&rank) {
            Ordering::Equal => format!("equal precedence ({rank}), left to right"),
            _ => format!(
                "{} ({}) is tighter than {name} ({rank})",
                operator(*only),
                only.precedence()
            ),
        }),
        many if many.iter().all(|op| op.precedence() > rank) => {
            reasons.push(format!("operators tighter than {name} ({rank}) go first"));
        }
        _ => reasons.push(format!(
            "operators at least as tight as {name} ({rank}) go first"
        )),
    }
    reasons.join(", ")
}

/// "`+` leaves", "`*` then `+` leave" or "9 tokens leave".
fn leave(tokens: &[&Token]) -> String {
    match tokens {
        [only] => format!("{} leaves", label(only)),
        [_, _] | [_, _, _] => {
            let names: Vec<_> = tokens.iter().map(|token| label(token)).collect();
            format!("{} leave", names.join(" then "))
        }
        _ => format!("{} tokens leave", tokens.len()),
    }
}

/// A row for each token the VM ran, including one it could not run.
fn stack_rows(
    steps: Peekable<Iter<Step>>,
    rpn: &[(Cow<str>, &'static str)],
    result: &Result<f64, ShuntError>,
    color: bool,
) -> Vec<Vec<Cell>> {
    let mut stack: Vec<String> = Vec::new();
    let mut rows = Vec::new();
    for step in steps {
        let (token, value) = match step {
            Step::Push { token, value } => (token, Ok(*value)),
            Step::Apply {
                token,
                operands,
                value,
            } => {
                stack.truncate(stack.len().saturating_sub(operands.len()));
                (token, value.ok_or_else(|| failed(token, operands)))
            }
            _ => continue,
        };
        let mut cell = Cell::new(color);
        match value {
            Ok(value) => {
                stack.push(number(value));
                cell.join(stack.iter().rev().map(|text| (text, NUMBER)), "  ");
            }
            Err(what) => cell.add(&what, FAILURE),
        }
        rows.push(vec![Cell::of(&label(token), ink(token), color), cell]);
    }

    // The VM records no step for a token that stops it before it has its operands.
    let what = match result {
        Err(ShuntError::UndefinedValue(_)) => "✗ has no value",
        Err(ShuntError::StackUnderflow(_)) => "✗ too few values on the stack",
        _ => return rows,
    };
    if let Some((text, code)) = rpn.get(rows.len()) {
        rows.push(vec![
            Cell::of(text, code, color),
            Cell::of(what, FAILURE, color),
        ]);
    }
    rows
}

/// What went wrong, e.g. `✗ 10 / 0`.
fn failed(token: &Token, operands: &[f64]) -> String {
    let name = label(token);
    match operands {
        // `-8 ^ 0.5` would read as `-(8 ^ 0.5)` to many people.
        [lhs, rhs] if lhs.is_sign_negative() => {
            format!("✗ ({}) {name} {}", number(*lhs), number(*rhs))
        }
        [lhs, rhs] => format!("✗ {} {name} {}", number(*lhs), number(*rhs)),
        _ => {
            let operands: Vec<String> = operands.iter().copied().map(number).collect();
            format!("✗ {name}({})", operands.join(", "))
        }
    }
}

/// A value in at most four decimals. Trailing zeros stay on a rounded one: `0.3000` is not `0.3`.
fn number(value: f64) -> String {
    if value.abs() < 1e15 {
        let exact = value.to_string();
        let rounded = format!("{value:.4}");
        if exact.len() <= rounded.len() {
            return exact;
        }
        if value.abs() >= 1e-3 {
            return rounded;
        }
    }
    let exact = format!("{value:e}");
    let rounded = format!("{value:.4e}");
    if exact.len() <= rounded.len() {
        exact
    } else {
        rounded
    }
}

/// How a token is shown. A number keeps all its digits, because it was typed that way.
fn label(token: &Token) -> Cow<'_, str> {
    match token {
        Token::Number(value) if *value == 0.0 || (1e-4..1e15).contains(value) => {
            Cow::Owned(value.to_string())
        }
        Token::Number(value) => Cow::Owned(format!("{value:e}")),
        Token::Identifier(name) => shorten(name),
        Token::Op(op) => Cow::Borrowed(operator(*op)),
        Token::Func(func) => Cow::Borrowed(match func {
            Function::Sin => "sin",
            Function::Cos => "cos",
            Function::Abs => "abs",
            Function::Sqrt => "sqrt",
            Function::Log => "log",
            Function::Fact => "fact",
        }),
        Token::Assign => Cow::Borrowed("="),
        Token::LeftParen => Cow::Borrowed("("),
        Token::RightParen => Cow::Borrowed(")"),
    }
}

const fn operator(op: Operator) -> &'static str {
    match op {
        Operator::Add => "+",
        Operator::Subtract => "-",
        Operator::Multiply => "*",
        Operator::Divide => "/",
        Operator::Modulo => "%",
        Operator::Power => "^",
        Operator::UnaryMinus => "neg",
        Operator::BitwiseAnd => "&",
        Operator::BitwiseOr => "|",
        Operator::BitwiseXor => "xor",
        Operator::ShiftLeft => "<<",
        Operator::ShiftRight => ">>",
    }
}

const fn ink(token: &Token) -> &'static str {
    match token {
        Token::Number(_) => NUMBER,
        Token::Identifier(_) => NAME,
        Token::Op(_) | Token::Func(_) => OPERATOR,
        Token::Assign | Token::LeftParen | Token::RightParen => PLAIN,
    }
}

fn shorten(name: &str) -> Cow<'_, str> {
    if name.chars().count() <= MAX_LABEL {
        return Cow::Borrowed(name);
    }
    let start: String = name.chars().take(MAX_LABEL - 1).collect();
    Cow::Owned(start + "…")
}
