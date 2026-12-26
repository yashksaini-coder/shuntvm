//! The animation: turns a [`Trace`] into frames.
//!
//! Tokens are "cars". They are cut out of the text, sorted in a rail yard (the lane on top, the
//! operator stack as a siding below it), then run by the stack machine. Every move comes from a
//! recorded [`Step`]; nothing is worked out again here.

use std::collections::VecDeque;
use std::io;
use std::ops::Range;
use std::time::Duration;

use shuntvm::token::{Operator, Token};
use shuntvm::{ShuntError, Step, Trace};

use super::canvas::{Canvas, Color, Style};
use super::table::number;

const FPS: u32 = 30;

// Rows.
const RAW: isize = 1;
const LANE: isize = 4;
const RAIL: isize = 7;
const SIDING: isize = 10;
const SIDING_END: isize = 13;
const WORKBENCH: isize = 11;

// Columns.
const TEXT_X: isize = 4;
const OUTPUT_X: isize = 2;
const STACK_X: isize = 4;
/// Where the stack machine works and writes its messages, clear of the stack.
const BENCH_X: isize = 22;

/// Width of a value on the stack. [`short`] never needs more than this minus the padding.
const BLOCK: usize = 12;
const CAR_PADDING: usize = 2;
/// The longest message that doesn't contain a token or an error.
const LONGEST_MESSAGE: usize = 64;
/// More than any message adds around the token or name it mentions.
const MESSAGE_AROUND_TOKEN: usize = 45;
const PUSH_MESSAGE: &str = ": put it on the stack";
const STOPS_HERE: &str = "It stops here, at ";
const STAGES: [&str; 3] = ["text → tokens", "shunting yard", "stack machine"];
const STAGE_BAR: usize = 47;
const SET_ASIDE: &str = "set aside";

type Point = (isize, isize);

/// The canvas size the animation of `trace` needs, as `(width, height)`.
/// `None` if it can't be animated (nothing to show, or text that isn't one column per character).
pub fn size(source: &str, trace: &Trace) -> Option<(usize, usize)> {
    Layout::new(source, trace).map(|layout| (layout.width, layout.height))
}

/// Plays the animation, passing each distinct frame and how long it stays up to `emit`.
/// Every canvas has the size returned by [`size`]. Stops at the first error from `emit`.
pub fn play(
    source: &str,
    trace: &Trace,
    emit: &mut dyn FnMut(&Canvas, Duration) -> io::Result<()>,
) -> io::Result<()> {
    let Some(layout) = Layout::new(source, trace) else {
        return Ok(());
    };
    let canvas = (layout.width, layout.height);
    Scene::new(source, trace, layout, canvas, emit).play()
}

/// Where things go, measured from the trace without building any frame.
struct Layout {
    width: usize,
    height: usize,
    /// First column of the tokens while the text is being cut up.
    tokens_x: isize,
    /// Column of the first stage's messages.
    lexer_message_x: isize,
    /// Column where the siding leaves the main line.
    junction: isize,
    siding_width: usize,
    set_aside_x: isize,
}

impl Layout {
    fn new(source: &str, trace: &Trace) -> Option<Self> {
        let one_column_each = |b: u8| b.is_ascii_graphic() || b.is_ascii_whitespace();
        if trace.steps.is_empty() || !source.bytes().all(one_column_each) {
            return None;
        }
        let load = Load::new(trace);
        let error = match &trace.result {
            Ok(_) => 0,
            Err(err) => err.to_string().len(),
        };
        let names = if load.names == 0 {
            0
        } else {
            sum(&[load.names, SET_ASIDE.len(), 2])
        };
        let junction = sum(&[load.output, 4]).max(14);
        let siding_width = sum(&[load.siding, 1]).max(20);
        let yard = [
            sum(&[junction, load.incoming, 9]),
            sum(&[junction, 8, names]),
            sum(&[junction, siding_width, 11]),
        ];
        let yard = yard.into_iter().max().unwrap_or(0);
        let message = error
            .max(LONGEST_MESSAGE)
            .max(sum(&[load.widest, MESSAGE_AROUND_TOKEN]));
        let width = [
            yard,
            STAGE_BAR,
            sum(&[source.len(), 6, names]),
            sum(&[load.tokens, 4]),
            sum(&[message, 5]),
            sum(&[error, 23]),
            sum(&[load.widest, PUSH_MESSAGE.len(), 23]),
            sum(&[load.sum, 23]),
            sum(&[load.names, BLOCK, 23]),
        ];
        let width = width.into_iter().max().unwrap_or(0);
        let tokens_x = int(width.saturating_sub(load.tokens) / 2);
        Some(Self {
            width,
            height: sum(&[load.depth.max(3).saturating_mul(3), 9]),
            tokens_x,
            lexer_message_x: tokens_x.min(int(width.saturating_sub(message + 1))),
            junction: int(sum(&[junction, width.saturating_sub(yard) / 2])),
            siding_width,
            set_aside_x: int(width.saturating_sub(names)),
        })
    }

    /// Where the next incoming token waits.
    const fn front(&self) -> isize {
        self.junction + 4
    }

    /// Row of the stack's floor.
    fn floor(&self) -> isize {
        int(self.height) - 1
    }

    /// Top-left corner of the block with `below` blocks under it.
    fn stack_slot(&self, below: usize) -> Point {
        (STACK_X, self.floor() - 3 * (int(below) + 1))
    }
}

/// How much room the cars need: widths include the gap after each car.
#[derive(Default)]
struct Load {
    tokens: usize,
    widest: usize,
    names: usize,
    incoming: usize,
    output: usize,
    siding: usize,
    /// Longest message that spells out an operation.
    sum: usize,
    /// Most values on the stack at once.
    depth: usize,
}

impl Load {
    fn new(trace: &Trace) -> Self {
        let mut load = Self::default();
        let mut widths = trace.steps.iter().filter_map(|step| match step {
            Step::Lex { token, span } => Some((token, car_width(token, span))),
            _ => None,
        });
        for step in &trace.steps {
            if let Step::Lex { token, span } = step {
                let width = car_width(token, span);
                load.tokens = sum(&[load.tokens, width, 1]);
                load.widest = load.widest.max(width);
            }
            if let Step::SetAside(_) = step {
                for (_, width) in widths.by_ref().take(2) {
                    load.names = sum(&[load.names, width, 1]);
                }
            }
        }
        for (token, width) in widths {
            load.incoming = sum(&[load.incoming, width, 1]);
            if !matches!(token, Token::LeftParen | Token::RightParen) {
                load.output = sum(&[load.output, width, 1]);
            }
        }
        load.measure_stacks(trace);
        load
    }

    fn measure_stacks(&mut self, trace: &Trace) {
        let (mut waiting, mut depth) = (0_usize, 0_usize);
        for step in &trace.steps {
            match step {
                Step::Hold(token) => waiting = sum(&[waiting, held_width(token)]),
                Step::Release { token, .. } => {
                    waiting = waiting.saturating_sub(held_width(token));
                }
                Step::CloseGroup => {
                    waiting = waiting.saturating_sub(held_width(&Token::LeftParen));
                }
                Step::Push { .. } => depth = sum(&[depth, 1]),
                Step::Apply {
                    operands, value, ..
                } => {
                    let values = operands.iter().chain(value).map(|v| number(*v).len());
                    let around = STOPS_HERE.len() + " sqrt() = ".len();
                    self.sum = self.sum.max(sum(&[values.sum(), around]));
                    depth = sum(&[depth.saturating_sub(operands.len()), 1]);
                }
                _ => {}
            }
            self.siding = self.siding.max(waiting);
            self.depth = self.depth.max(depth);
        }
    }
}

fn car_width(token: &Token, span: &Range<usize>) -> usize {
    let text = if is_negation(token) {
        "neg".len()
    } else {
        span.len()
    };
    sum(&[text, CAR_PADDING])
}

/// Room a waiting token takes on the siding, at most: operators are measured by their longest
/// spelling, as the step doesn't say whether a power was written `^` or `**`.
const fn held_width(token: &Token) -> usize {
    let text = match token {
        Token::Func(_) => 4,
        Token::Op(Operator::UnaryMinus | Operator::BitwiseXor) => 3,
        Token::Op(Operator::Power | Operator::ShiftLeft | Operator::ShiftRight) => 2,
        _ => 1,
    };
    text + CAR_PADDING + 1
}

const fn is_negation(token: &Token) -> bool {
    matches!(token, Token::Op(Operator::UnaryMinus))
}

fn sum(parts: &[usize]) -> usize {
    parts.iter().fold(0, |sum, part| sum.saturating_add(*part))
}

fn int(n: usize) -> isize {
    isize::try_from(n).unwrap_or(isize::MAX)
}

/// A value as the table shows it, or rounded further to fit in a block.
fn short(value: f64) -> String {
    const ROOM: usize = BLOCK - CAR_PADDING;
    let text = number(value);
    if text.len() <= ROOM {
        return text;
    }
    (1..=3)
        .rev()
        .map(|decimals| format!("{value:.decimals$}"))
        .find(|text| text.len() <= ROOM && value.abs() >= 1.0)
        .unwrap_or_else(|| format!("{value:.2e}"))
}

/// One token or value as a coloured block, three rows high.
struct Car {
    token: Token,
    text: String,
    width: usize,
    color: Color,
    at: Point,
    /// The points of the current move, starting where the car stood. Empty when parked.
    path: Vec<Point>,
}

impl Car {
    fn new(token: &Token, text: &str, at: Point) -> Self {
        Self {
            token: token.clone(),
            text: text.to_owned(),
            width: text.len() + CAR_PADDING,
            color: match token {
                Token::Number(_) => Color::Yellow,
                Token::Identifier(_) => Color::Teal,
                Token::Op(_) | Token::Func(_) => Color::Orange,
                Token::Assign | Token::LeftParen | Token::RightParen => Color::Muted,
            },
            at,
            path: Vec::new(),
        }
    }

    fn rename(&mut self, text: &str) {
        text.clone_into(&mut self.text);
        self.width = text.len() + CAR_PADDING;
    }

    /// Turns a token into the value it stands for.
    fn become_value(&mut self, value: f64) {
        self.text = short(value);
        self.width = BLOCK;
        self.color = Color::Yellow;
    }

    /// Plans a move, played by the next [`Scene::travel`].
    fn go(&mut self, stops: &[Point]) {
        self.path = vec![self.at];
        self.path.extend_from_slice(stops);
    }

    fn draw(&self, canvas: &mut Canvas) {
        let (x, y) = self.at;
        let edge = Style::new(self.color);
        let label = Style::new(Color::Ink).bold().on(self.color);
        canvas.put(x, y, &"▄".repeat(self.width), edge);
        let text = format!("{:^1$}", self.text, self.width);
        canvas.put(x, y + 1, &text, label);
        canvas.put(x, y + 2, &"▀".repeat(self.width), edge);
    }
}

/// Plans moves that park `cars` side by side from column `x`.
fn line_up<'c>(cars: impl Iterator<Item = &'c mut Car>, mut x: isize, y: isize) {
    for car in cars {
        if car.at != (x, y) {
            car.go(&[(x, y)]);
        }
        x += int(car.width) + 1;
    }
}

/// The point `done / whole` of the way along `path`.
fn along(path: &[Point], done: isize, whole: isize) -> Option<Point> {
    // A row is about 2.2 times as tall as a column is wide.
    let length = |a: Point, b: Point| 10 * (a.0 - b.0).abs() + 22 * (a.1 - b.1).abs();
    let legs = || path.iter().copied().zip(path.iter().copied().skip(1));
    let total: isize = legs().map(|(a, b)| length(a, b)).sum();
    let mut left = total * done / whole.max(1);
    for (a, b) in legs() {
        let leg = length(a, b);
        if leg > 0 && left <= leg {
            let part = |from: isize, to: isize| {
                let far = (to - from) * left;
                from + (2 * far + leg * far.signum()) / (2 * leg)
            };
            return Some((part(a.0, b.0), part(a.1, b.1)));
        }
        left -= leg;
    }
    path.last().copied()
}

/// Which part of the pipeline is on screen.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Lexer,
    Yard,
    Machine,
}

struct Message {
    text: String,
    color: Color,
    detail: String,
}

/// The state of the animation, and the frame waiting to be emitted.
struct Scene<'a> {
    source: &'a str,
    trace: &'a Trace,
    layout: Layout,
    canvas: (usize, usize),
    emit: &'a mut dyn FnMut(&Canvas, Duration) -> io::Result<()>,
    /// The latest frame and how many ticks it has been up.
    pending: Option<(Canvas, u32)>,

    stage: Stage,
    /// How much of the source text has been cut into tokens.
    cut: usize,
    /// The part of the source text being cut.
    cutting: Option<(Range<usize>, Color)>,
    message: Message,
    /// Rules already explained once at reading speed.
    explained: Vec<&'static str>,

    /// Tokens to be sorted, next one first.
    incoming: VecDeque<Car>,
    names: Vec<Car>,
    /// Sorted tokens, first one first.
    output: VecDeque<Car>,
    /// The operator stack, top last.
    siding: Vec<Car>,
    /// The value stack, top last.
    stack: Vec<Car>,
    /// Cars being worked on.
    bench: Vec<Car>,
}

impl<'a> Scene<'a> {
    fn new(
        source: &'a str,
        trace: &'a Trace,
        layout: Layout,
        canvas: (usize, usize),
        emit: &'a mut dyn FnMut(&Canvas, Duration) -> io::Result<()>,
    ) -> Self {
        Self {
            source,
            trace,
            layout,
            canvas,
            emit,
            pending: None,
            stage: Stage::Lexer,
            cut: 0,
            cutting: None,
            message: Message {
                text: String::new(),
                color: Color::Paper,
                detail: String::new(),
            },
            explained: Vec::new(),
            incoming: VecDeque::new(),
            names: Vec::new(),
            output: VecDeque::new(),
            siding: Vec::new(),
            stack: Vec::new(),
            bench: Vec::new(),
        }
    }

    fn play(&mut self) -> io::Result<()> {
        self.run_stages()?;
        self.hold(2500)?;
        self.flush()
    }

    /// Runs the stages up to the one that failed.
    fn run_stages(&mut self) -> io::Result<()> {
        let error = self.trace.result.as_ref().err();
        self.cut_tokens()?;
        let unread = self.source.get(self.cut..).unwrap_or_default();
        if let (Some(error), false) = (error, unread.trim().is_empty()) {
            let start = self.source.len() - unread.trim_start().len();
            self.cutting = Some((start..start + 1, Color::Red));
            return self.fail(error, "The lexer can't read past this point");
        }
        self.cutting = None;
        self.cut = self.source.len();
        self.hold(500)?;
        self.set_names_aside()?;
        match error {
            Some(error @ ShuntError::ConstantAssignment(_)) => {
                return self.fail_assignment(error, "Its value is built in");
            }
            // `()` is empty too, but only the machine finds out.
            Some(error @ ShuntError::EmptyExpression) if matches!(self.incoming.back(), Some(car) if car.token == Token::Assign) =>
            {
                return self.fail_assignment(error, "There is nothing after the =");
            }
            _ => {}
        }
        self.sort()?;
        if let Some(error @ (ShuntError::MismatchedParenthesis | ShuntError::InvalidToken(_))) =
            error
        {
            return self.fail_sorting(error);
        }
        self.run()
    }

    // Drawing and time.

    fn cars_mut(&mut self) -> impl Iterator<Item = &mut Car> {
        self.names
            .iter_mut()
            .chain(&mut self.incoming)
            .chain(&mut self.output)
            .chain(&mut self.siding)
            .chain(&mut self.stack)
            .chain(&mut self.bench)
    }

    fn draw(&self) -> Canvas {
        let mut canvas = Canvas::new(self.canvas.0, self.canvas.1);
        self.draw_stage_bar(&mut canvas);
        self.draw_source(&mut canvas);
        match self.stage {
            Stage::Lexer => {}
            Stage::Yard => self.draw_yard(&mut canvas),
            Stage::Machine => self.draw_machine(&mut canvas),
        }
        self.draw_message(&mut canvas);

        let cars = || {
            (self.names.iter())
                .chain(&self.incoming)
                .chain(&self.output)
                .chain(&self.siding)
                .chain(&self.stack)
                .chain(&self.bench)
        };
        // Moving cars pass in front of parked ones.
        for moving in [false, true] {
            for car in cars().filter(|car| car.path.is_empty() != moving) {
                car.draw(&mut canvas);
            }
        }
        canvas
    }

    fn draw_stage_bar(&self, canvas: &mut Canvas) {
        let mut x = int(self.layout.width) - int(STAGE_BAR);
        for (stage, name) in [Stage::Lexer, Stage::Yard, Stage::Machine]
            .into_iter()
            .zip(STAGES)
        {
            let style = if stage == self.stage {
                Style::new(Color::Ink).bold().on(Color::Paper)
            } else {
                Style::new(Color::Dim)
            };
            canvas.put(x, 0, &format!(" {name} "), style);
            x += int(name.chars().count()) + 3;
        }
    }

    fn draw_source(&self, canvas: &mut Canvas) {
        let mut write = |range: Range<usize>, style| {
            let x = TEXT_X + int(range.start);
            let text = self.source.get(range).unwrap_or_default();
            // Tabs and the like would move the cursor.
            canvas.put(
                x,
                RAW,
                &text.replace(|c: char| c != ' ' && c.is_whitespace(), " "),
                style,
            );
        };
        write(0..self.cut, Style::new(Color::Dim));
        write(self.cut..self.source.len(), Style::new(Color::Muted));
        if let Some((range, color)) = &self.cutting {
            write(range.clone(), Style::new(Color::Ink).bold().on(*color));
        }
        let set_aside = |car: &Car| car.at.1 == RAW && car.path.is_empty();
        if self.names.first().is_some_and(set_aside) {
            let x = int(self.layout.width) - int(SET_ASIDE.len()) - 1;
            canvas.put(x, RAW + 1, SET_ASIDE, Style::new(Color::Muted));
        }
    }

    fn draw_yard(&self, canvas: &mut Canvas) {
        let (rail, label) = (Style::new(Color::Rail), Style::new(Color::Muted));
        let x = self.layout.junction;
        canvas.put(0, RAIL, &"─".repeat(self.layout.width), rail);
        canvas.put(x, RAIL, "┬", rail);
        canvas.put(x - 6, RAIL, "◄", rail);
        for y in RAIL + 1..SIDING_END {
            canvas.put(x, y, "│", rail);
        }
        let floor = format!("└{}┘", "─".repeat(self.layout.siding_width));
        canvas.put(x, SIDING_END, &floor, rail);
        let end = x + int(self.layout.siding_width);
        canvas.put(end + 4, SIDING_END, "siding", label);
        canvas.put(OUTPUT_X, RAIL + 1, "output", label);
        canvas.put(self.layout.front(), RAIL + 1, "incoming", label);
        let front = Style::new(Color::Paper);
        canvas.put(self.layout.front() + 1, LANE - 1, "▼", front);
    }

    fn draw_machine(&self, canvas: &mut Canvas) {
        let rail = Style::new(Color::Rail);
        let (left, right) = (STACK_X - 2, STACK_X + int(BLOCK) + 1);
        let floor = self.layout.floor();
        canvas.put(0, RAIL, &"─".repeat(self.layout.width), rail);
        for y in RAIL + 1..floor {
            canvas.put(left, y, "│", rail);
            canvas.put(right, y, "│", rail);
        }
        canvas.put(left, floor, &format!("└{}┘", "─".repeat(BLOCK + 2)), rail);
        canvas.put(right + 3, floor, "stack", Style::new(Color::Muted));
        canvas.put(STACK_X + 1, LANE - 1, "▼", Style::new(Color::Paper));
    }

    fn draw_message(&self, canvas: &mut Canvas) {
        let (x, y) = match self.stage {
            Stage::Lexer => (self.layout.lexer_message_x, RAIL + 2),
            Stage::Yard => (TEXT_X, SIDING_END + 2),
            Stage::Machine => (BENCH_X, WORKBENCH + 4),
        };
        let Message {
            text,
            color,
            detail,
        } = &self.message;
        canvas.put(x, y, text, Style::new(*color).bold());
        canvas.put(x, y + 1, detail, Style::new(Color::Muted));
    }

    /// Keeps the current picture up for `ms`.
    fn hold(&mut self, ms: u32) -> io::Result<()> {
        self.show(ticks(ms))
    }

    fn show(&mut self, ticks: u32) -> io::Result<()> {
        let frame = self.draw();
        match &mut self.pending {
            Some((last, count)) if *last == frame => *count += ticks,
            _ => {
                self.flush()?;
                self.pending = Some((frame, ticks));
            }
        }
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        match self.pending.take() {
            Some((frame, ticks)) => (self.emit)(&frame, Duration::from_secs(1) * ticks / FPS),
            None => Ok(()),
        }
    }

    /// Plays every planned move at once, easing in and out.
    fn travel(&mut self, ms: u32) -> io::Result<()> {
        if self.cars_mut().all(|car| car.path.is_empty()) {
            return Ok(());
        }
        let ticks = ticks(ms);
        let whole = isize::try_from(ticks).unwrap_or(1);
        for tick in 1..=whole {
            let done = tick * tick * (3 * whole - 2 * tick);
            for car in self.cars_mut() {
                if let Some(at) = along(&car.path, done, whole * whole * whole) {
                    car.at = at;
                }
            }
            self.show(1)?;
        }
        for car in self.cars_mut() {
            car.path.clear();
        }
        Ok(())
    }

    fn say(&mut self, color: Color, text: impl Into<String>, detail: impl Into<String>) {
        self.message = Message {
            text: text.into(),
            color,
            detail: detail.into(),
        };
    }

    /// Leaves time to read about `rule`: `ms` the first time, less once it is known.
    fn explain(&mut self, rule: &'static str, ms: u32) -> io::Result<()> {
        if self.explained.contains(&rule) {
            return self.hold(ms * 45 / 100);
        }
        self.explained.push(rule);
        self.hold(ms)
    }

    /// Shows the error and shakes every red car.
    fn fail(&mut self, error: &ShuntError, detail: impl Into<String>) -> io::Result<()> {
        self.say(Color::Red, error.to_string(), detail);
        for shift in [1, -2, 2, -2, 1] {
            for car in self.cars_mut().filter(|car| car.color == Color::Red) {
                car.at.0 += shift;
            }
            self.hold(60)?;
        }
        Ok(())
    }

    // Stage 1: text to tokens.

    fn cut_tokens(&mut self) -> io::Result<()> {
        const TITLE: &str = "The lexer cuts the text into tokens";
        self.say(Color::Paper, TITLE, "");
        self.hold(1000)?;
        let mut x = self.layout.tokens_x;
        for step in &self.trace.steps {
            let Step::Lex { token, span } = step else {
                continue;
            };
            let text = self.source.get(span.clone()).unwrap_or_default();
            let car = Car::new(token, text, (TEXT_X - 1 + int(span.start), RAW));
            self.cut = span.end;
            self.cutting = Some((span.clone(), car.color));
            let negation = is_negation(token);
            if negation {
                let place = match self.incoming.back().map(|car| &car.token) {
                    None => "comes first",
                    Some(Token::LeftParen) => "follows (",
                    Some(Token::Assign) => "follows =",
                    Some(Token::Func(_)) => "follows a function",
                    Some(_) => "follows an operator",
                };
                self.say(
                    Color::Orange,
                    format!("This - {place}, so it means \"negative\""),
                    "It gets its own name, neg, to keep it apart from subtraction",
                );
            }
            self.incoming.push_back(car);
            self.hold(120)?;
            if negation {
                self.explain("neg", 1300)?;
                if let Some(car) = self.incoming.back_mut() {
                    car.rename("neg");
                }
                self.hold(700)?;
            }
            if let Some(car) = self.incoming.back_mut() {
                car.go(&[(x, LANE)]);
                x += int(car.width) + 1;
            }
            self.travel(380)?;
            if negation {
                self.say(Color::Paper, TITLE, "");
            }
        }
        Ok(())
    }

    fn set_names_aside(&mut self) -> io::Result<()> {
        let mut x = self.layout.set_aside_x;
        for step in &self.trace.steps {
            let Step::SetAside(name) = step else {
                continue;
            };
            let text = format!("{name} = is set aside until there is an answer");
            self.say(Color::Teal, text, "");
            for mut car in self.incoming.drain(..self.incoming.len().min(2)) {
                car.go(&[(x, RAW)]);
                x += int(car.width) + 1;
                self.names.push(car);
            }
            self.travel(800)?;
            self.explain("name", 900)?;
        }
        Ok(())
    }

    fn fail_assignment(&mut self, error: &ShuntError, detail: &str) -> io::Result<()> {
        for car in self.incoming.iter_mut().take(2) {
            car.color = Color::Red;
        }
        self.fail(error, detail)
    }

    // Stage 2: the shunting yard.

    fn sort(&mut self) -> io::Result<()> {
        self.stage = Stage::Yard;
        self.say(
            Color::Paper,
            "Next, the shunting yard sorts them",
            "Values go straight to the output. Operators wait on the siding.",
        );
        self.advance_incoming(900)?;
        self.hold(1600)?;

        // Whether the message about the current `)`, or about the end of input, is up.
        let mut announced = false;
        let mut just_closed = false;
        for step in &self.trace.steps {
            match step {
                Step::Through(token) => {
                    self.advance_incoming(300)?;
                    self.pass_through(token)?;
                }
                Step::Hold(token) => {
                    self.advance_incoming(300)?;
                    self.wait_on_siding(token)?;
                }
                // A function leaves with its brackets, before the next token moves up.
                Step::Release {
                    token: Token::Func(_),
                    ..
                } if just_closed => {
                    let name = self.siding.last().map_or("", |car| &car.text);
                    let text = format!("The brackets belonged to {name}, so it leaves too");
                    self.say(Color::Orange, text, "");
                    self.hold(800)?;
                    self.release()?;
                }
                Step::Release { by, .. } => {
                    self.advance_incoming(300)?;
                    match by {
                        Some(Token::Op(by)) => self.explain_release(*by)?,
                        Some(_) if !announced => self.announce_close()?,
                        None if !announced => {
                            self.say(Color::Paper, "No more tokens: the siding empties", "");
                            self.hold(900)?;
                        }
                        _ => {}
                    }
                    announced = !matches!(by, Some(Token::Op(_)));
                    self.release()?;
                }
                Step::CloseGroup => {
                    self.advance_incoming(300)?;
                    if !announced {
                        self.announce_close()?;
                    }
                    announced = false;
                    self.close_group()?;
                }
                _ => {}
            }
            just_closed = matches!(step, Step::CloseGroup);
        }
        self.advance_incoming(300)
    }

    /// Brings the next token to the front, with a gap behind it.
    fn advance_incoming(&mut self, ms: u32) -> io::Result<()> {
        let front = self.layout.front();
        let next = self.incoming.front().map_or(0, |car| int(car.width) + 3);
        line_up(self.incoming.iter_mut().take(1), front, LANE);
        line_up(self.incoming.iter_mut().skip(1), front + next.max(8), LANE);
        self.travel(ms)
    }

    fn pass_through(&mut self, token: &Token) -> io::Result<()> {
        let Some(car) = self.incoming.pop_front() else {
            return Ok(());
        };
        let kind = match token {
            Token::Number(_) => "number",
            _ => "name",
        };
        let text = format!("{} is a {kind}: straight through", car.text);
        self.say(car.color, text, "");
        self.incoming.push_front(car);
        self.explain("value", 900)?;
        let car = self.incoming.pop_front();
        self.send_to_output(car, &[])
    }

    fn wait_on_siding(&mut self, token: &Token) -> io::Result<()> {
        let name = self.incoming.front().map_or("", |car| &car.text).to_owned();
        match token {
            Token::Op(op) => self.explain_wait(&name, *op)?,
            Token::LeftParen => {
                let text = "( opens a group and holds back what is behind it";
                self.say(Color::Muted, text, "");
                self.explain("(", 1200)?;
            }
            _ => {
                let text = format!("{name} is a function: it waits for its value");
                self.say(Color::Orange, text, "");
                self.explain("function", 1200)?;
            }
        }
        let Some(mut car) = self.incoming.pop_front() else {
            return Ok(());
        };
        let x = self.layout.junction;
        let behind = x + 4 + int(car.width);
        line_up(self.siding.iter_mut().rev(), behind, SIDING);
        self.travel(250)?;
        car.go(&[(x - 1, LANE), (x - 1, SIDING), (x + 3, SIDING)]);
        self.siding.push(car);
        self.travel(700)
    }

    fn explain_wait(&mut self, name: &str, op: Operator) -> io::Result<()> {
        let rank = op.precedence();
        let (rule, text, detail) = match self.siding.last().map(|car| (&car.token, &car.text)) {
            None => (
                "siding empty",
                format!("Nothing is waiting, so {name} takes the siding"),
                String::new(),
            ),
            Some((Token::Op(top), top_name)) if top.precedence() == rank => (
                "groups from the right",
                format!("{name} ({rank}) groups from the right"),
                format!("So {name} waits in front of {top_name}"),
            ),
            Some((Token::Op(top), top_name)) => (
                "binds tighter",
                format!(
                    "{name} ({rank}) binds tighter than {top_name} ({})",
                    top.precedence()
                ),
                format!("So {name} waits in front of it"),
            ),
            Some((Token::Func(_), top_name)) => (
                "function first",
                format!("{top_name} needs its value first"),
                format!("So {name} waits in front of it"),
            ),
            Some(_) => (
                "group empty",
                format!("Nothing is waiting in this group, so {name} waits"),
                String::new(),
            ),
        };
        self.say(Color::Orange, text, detail);
        self.explain(rule, 1400)
    }

    /// Says why the incoming operator `by` forces out the top of the siding, and flashes it.
    fn explain_release(&mut self, by: Operator) -> io::Result<()> {
        let (Some(top), Some(front)) = (self.siding.last(), self.incoming.front()) else {
            return Ok(());
        };
        let (name, by_name, rank) = (&top.text, &front.text, by.precedence());
        let (text, detail) = match &top.token {
            Token::Op(op) if op.precedence() == rank => (
                format!("{name} ({rank}) and {by_name} ({rank}) bind equally"),
                format!("So the earlier one, {name}, leaves first"),
            ),
            Token::Op(op) => (
                format!(
                    "{name} ({}) binds tighter than {by_name} ({rank})",
                    op.precedence()
                ),
                format!("So {name} leaves first"),
            ),
            _ => (
                format!("{name} is a function: it binds tighter than {by_name}"),
                format!("So {name} leaves first"),
            ),
        };
        let color = top.color;
        self.say(Color::Orange, text, detail);
        for flash in [Color::Paper, color, Color::Paper, color] {
            if let Some(top) = self.siding.last_mut() {
                top.color = flash;
            }
            self.hold(160)?;
        }
        self.explain("release", 1900)
    }

    fn announce_close(&mut self) -> io::Result<()> {
        let text = ") closes the group: release everything back to (";
        self.say(Color::Muted, text, "");
        self.hold(1100)
    }

    /// Moves the top of the siding to the output.
    fn release(&mut self) -> io::Result<()> {
        let car = self.siding.pop();
        let x = self.layout.junction - 1;
        self.send_to_output(car, &[(x, SIDING)])?;
        self.close_up_siding()
    }

    fn close_up_siding(&mut self) -> io::Result<()> {
        let x = self.layout.junction + 3;
        line_up(self.siding.iter_mut().rev(), x, SIDING);
        self.travel(220)
    }

    fn send_to_output(&mut self, car: Option<Car>, first: &[Point]) -> io::Result<()> {
        let Some(mut car) = car else { return Ok(()) };
        let taken: isize = self.output.iter().map(|car| int(car.width) + 1).sum();
        let last = [(self.layout.junction - 1, LANE), (OUTPUT_X + taken, LANE)];
        car.go(&[first, &last].concat());
        self.output.push_back(car);
        self.travel(700)
    }

    /// Brings `(` up to meet `)`, and drops both.
    fn close_group(&mut self) -> io::Result<()> {
        self.say(Color::Muted, "( and ) have done their job", "");
        let x = self.layout.junction;
        if let Some(mut open) = self.siding.pop() {
            open.go(&[(x - 1, SIDING), (x - 1, LANE)]);
            self.bench.push(open);
        }
        if let Some(mut close) = self.incoming.pop_front() {
            close.go(&[(x + 3, LANE)]);
            self.bench.push(close);
        }
        self.travel(400)?;
        self.hold(200)?;
        self.bench.clear();
        self.hold(250)?;
        self.close_up_siding()
    }

    fn fail_sorting(&mut self, error: &ShuntError) -> io::Result<()> {
        let (car, detail) = match error {
            ShuntError::InvalidToken(_) => (
                self.incoming.front_mut(),
                "A single name can go before =, and nothing else",
            ),
            _ if self.incoming.is_empty() => (self.siding.last_mut(), "This ( is never closed"),
            _ => (self.incoming.front_mut(), "This ) has no ( to go with it"),
        };
        if let Some(car) = car {
            car.color = Color::Red;
        }
        self.fail(error, detail)
    }

    // Stage 3: the stack machine.

    fn run(&mut self) -> io::Result<()> {
        if !self.output.is_empty() {
            self.say(
                Color::Paper,
                "Now it is in postfix order",
                "Every operator comes after its values, so no brackets are needed",
            );
            self.hold(2200)?;
        }
        self.stage = Stage::Machine;
        self.say(Color::Paper, "The stack machine runs it, left to right", "");
        line_up(self.output.iter_mut(), STACK_X, LANE);
        self.travel(500)?;
        self.hold(1200)?;
        for step in &self.trace.steps {
            match step {
                Step::Push { value, .. } => self.push(*value)?,
                Step::Apply {
                    operands, value, ..
                } => self.apply(operands, *value)?,
                _ => {}
            }
        }
        match &self.trace.result {
            Ok(_) => self.answer(),
            // A failed operation has already been shown, and is still on the bench.
            Err(error) if self.bench.is_empty() => self.fail_running(error),
            Err(_) => Ok(()),
        }
    }

    fn push(&mut self, value: f64) -> io::Result<()> {
        let Some(mut car) = self.output.pop_front() else {
            return Ok(());
        };
        let text = format!("{}{PUSH_MESSAGE}", car.text);
        self.say(car.color, text, "");
        if car.width > BLOCK {
            car.become_value(value);
        }
        car.go(&[self.layout.stack_slot(self.stack.len())]);
        self.stack.push(car);
        self.travel(420)?;
        if let Some(car) = self.stack.last_mut() {
            car.become_value(value);
        }
        line_up(self.output.iter_mut(), STACK_X, LANE);
        self.travel(250)?;
        self.hold(180)
    }

    fn apply(&mut self, operands: &[f64], value: Option<f64>) -> io::Result<()> {
        let Some(mut car) = self.output.pop_front() else {
            return Ok(());
        };
        let name = car.text.clone();
        let values: Vec<String> = operands.iter().copied().map(number).collect();
        let sum = match (values.as_slice(), &car.token) {
            ([left, right], _) => format!("{left} {name} {right}"),
            ([only], Token::Op(_)) => format!("{name} {only}"),
            _ => format!("{name}({})", values.join(", ")),
        };
        let count = if values.len() == 2 {
            "two values"
        } else {
            "value"
        };
        self.say(Color::Orange, format!("{name} takes the top {count}"), "");

        let x = BENCH_X + int(BLOCK) + 2;
        let width = int(car.width);
        car.go(&[(x, WORKBENCH)]);
        self.bench.push(car);
        self.travel(500)?;
        let rest = self.stack.len().saturating_sub(values.len());
        let right = x + width + 2;
        let stops = if values.len() == 2 {
            [BENCH_X, right]
        } else {
            [right, right]
        };
        for (mut car, x) in self.stack.drain(rest..).zip(stops) {
            car.go(&[(x, WORKBENCH)]);
            self.bench.push(car);
        }
        self.travel(600)?;
        self.hold(450)?;

        let Some(value) = value else {
            for car in &mut self.bench {
                car.color = Color::Red;
            }
            return match &self.trace.result {
                Err(error) => self.fail(error, format!("{STOPS_HERE}{sum}")),
                Ok(_) => Ok(()),
            };
        };
        let text = format!("{sum} = {}", number(value));
        self.say(Color::Yellow, text, "");
        self.hold(550)?;
        self.merge(x + width / 2, value)
    }

    /// Joins the cars on the bench into one value around column `middle`, and stacks it.
    fn merge(&mut self, middle: isize, value: f64) -> io::Result<()> {
        for car in &mut self.bench {
            car.go(&[(middle - int(car.width) / 2, WORKBENCH)]);
        }
        self.travel(280)?;
        let Some(mut car) = self.bench.pop() else {
            return Ok(());
        };
        self.bench.clear();
        car.become_value(value);
        car.color = Color::Paper;
        self.stack.push(car);
        self.hold(140)?;
        let slot = self.layout.stack_slot(self.stack.len().saturating_sub(1));
        if let Some(car) = self.stack.last_mut() {
            car.color = Color::Yellow;
        }
        self.hold(500)?;
        if let Some(car) = self.stack.last_mut() {
            car.go(&[slot]);
        }
        line_up(self.output.iter_mut(), STACK_X, LANE);
        self.travel(500)?;
        self.hold(180)
    }

    fn answer(&mut self) -> io::Result<()> {
        self.say(Color::Yellow, "One value left: that is the answer", "");
        self.hold(900)?;
        let mut text = String::new();
        for car in &self.names {
            text.push_str(&car.text);
            text.push(' ');
        }
        let answer = self.names.iter_mut().chain(&mut self.stack);
        line_up(answer, BENCH_X, WORKBENCH);
        self.travel(900)?;
        if let (Some(car), false) = (self.stack.last_mut(), text.is_empty()) {
            car.width = car.text.len() + 4;
            text.push_str(&car.text);
            self.say(Color::Yellow, text, "");
        }
        Ok(())
    }

    /// The machine stopped before an operation, or was left with too much or too little.
    fn fail_running(&mut self, error: &ShuntError) -> io::Result<()> {
        let next = self.output.front().map_or("", |car| &car.text);
        let detail = match error {
            ShuntError::UndefinedValue(_) => format!("{next} has no value yet"),
            ShuntError::StackUnderflow(_) => {
                format!("{next} needs more values than the stack has")
            }
            ShuntError::TrailingValues(_) => "Only one value should be left".to_owned(),
            _ => "There is nothing to work out".to_owned(),
        };
        let failed = match self.output.front_mut() {
            Some(next) => std::slice::from_mut(next),
            None => &mut self.stack,
        };
        for car in failed {
            car.color = Color::Red;
        }
        self.fail(error, detail)
    }
}

/// Number of frames in `ms`, at least one.
fn ticks(ms: u32) -> u32 {
    ((ms * FPS + 500) / 1000).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use shuntvm::Engine;

    const GOOD: [&str; 22] = [
        "sin -1 + 2",
        "7",
        "-5 ^ 2",
        "r = 5 + -2 * sin(pi / 2)",
        "a = b = 3",
        "sin 1 + 2",
        "sin(cos(0))",
        "2 ** 3 ^ 2",
        "10 - 4 - 3",
        "--5",
        "0xFF & 0b1010 xor 3 | 1 << 4 >> 1",
        "0x7FFFFFFFFFFFFFFF",
        "((1 + 2) * (3 + 4)) % 5",
        "1 + (2 + (3 + (4 + (5 + 6))))",
        "sqrt(2) / 1000000",
        "12345678901234567890 * 1",
        "a_very_long_variable_name_indeed = 1.5",
        "a_very_long_variable_name_indeed = b_very_long_variable_name_indeed = 1",
        "\t1 +\t2",
        "fact(5) - abs(-3) + log(e)",
        "ans + 1",
        "0.00000000000001 - 1",
    ];
    const BAD: [&str; 23] = [
        "1 + 2 $ 3",
        "5 < 3",
        "1 + 12.3.4",
        "x = ",
        "pi = 3",
        "a = pi = 3",
        "5 = 3",
        "= 5",
        "(1 + 2",
        "(1 + 2)) * 3",
        ")",
        "(",
        "()",
        "a = ()",
        "1 + nope",
        "an_undefined_name_that_goes_on_and_on_and_on_and_on_and_on * 2",
        "1 +",
        "* 2",
        "1 2 3 4 5",
        "10 / (4 - 4)",
        "r = sqrt(1 - 5)",
        "1.5 & 2",
        "2 ^ 5000",
    ];

    /// The rows of a frame without their colours.
    fn text(canvas: &Canvas) -> Vec<String> {
        canvas
            .rows()
            .map(|row| row.iter().map(|cell| cell.ch).collect())
            .collect()
    }

    fn needed(source: &str) -> Option<(usize, usize)> {
        size(source, &Engine::new().trace(source))
    }

    #[test]
    fn frames_have_the_promised_size_and_differ() -> io::Result<()> {
        for source in GOOD.into_iter().chain(BAD) {
            let trace = Engine::new().trace(source);
            let Some((width, height)) = size(source, &trace) else {
                // Only an error in the very first token leaves nothing to show.
                assert!(trace.steps.is_empty(), "{source}");
                continue;
            };
            let mut last: Option<Canvas> = None;
            let mut total = Duration::ZERO;
            play(source, &trace, &mut |frame, time| {
                assert_eq!(frame.rows().count(), height, "{source}");
                assert!(frame.rows().all(|row| row.len() == width), "{source}");
                assert_ne!(last.as_ref(), Some(frame), "{source}");
                assert!(!time.is_zero(), "{source}");
                last = Some(frame.clone());
                total += time;
                Ok(())
            })?;
            let shown = last.map_or_else(String::new, |frame| text(&frame).join("\n"));
            let ending = match &trace.result {
                Ok(value) => short(*value),
                Err(error) => error.to_string(),
            };
            assert!(shown.contains(&ending), "{source}:\n{shown}");
            assert_eq!(trace.result.is_ok(), GOOD.contains(&source), "{source}");
            assert!(total > Duration::from_secs(4), "{source}: {total:?}");
            assert!(total < Duration::from_secs(100), "{source}: {total:?}");
        }
        Ok(())
    }

    #[test]
    fn nothing_is_clipped() -> io::Result<()> {
        const MARGIN: usize = 40;
        let wide = [
            "3.14159265 * 2",
            "a_long_name_here = 1",
            "a_very_long_name_here * 2",
            "12345678901 - 12345678900",
            "100000000000.5 & 1",
            "-99999999999999 - 99999999999999",
        ];
        for source in GOOD.into_iter().chain(BAD).chain(wide) {
            let trace = Engine::new().trace(source);
            let Some(layout) = Layout::new(source, &trace) else {
                continue;
            };
            let (width, height) = (layout.width, layout.height);
            let canvas = (width + MARGIN, height + MARGIN);
            let mut check = |frame: &Canvas, _| {
                for (y, row) in text(frame).iter().enumerate() {
                    let inside = if y < height { width } else { 0 };
                    let spill: String = row.chars().skip(inside).collect();
                    assert!(spill.trim().is_empty(), "{source}: {spill}");
                }
                Ok(())
            };
            Scene::new(source, &trace, layout, canvas, &mut check).play()?;
        }
        Ok(())
    }

    #[test]
    fn stops_at_the_first_emit_error() {
        let trace = Engine::new().trace("1 + 2");
        let mut calls = 0;
        let result = play("1 + 2", &trace, &mut |_, _| {
            calls += 1;
            Err(io::ErrorKind::BrokenPipe.into())
        });
        assert!(result.is_err());
        assert_eq!(calls, 1);
    }

    #[test]
    fn sizes() {
        assert!(needed("-5 ^ 2").is_some_and(|(w, h)| w <= 80 && h <= 23));
        assert!(needed("3.14159265 * 2").is_some_and(|(w, _)| w < 80));
        assert!(needed("total_cost = 3 * 2").is_some_and(|(w, _)| w < 80));
        assert_eq!(needed(""), None);
        assert_eq!(needed("$"), None);
        assert_eq!(needed("1 + 2 # é"), None);
        assert_eq!(needed("1 + \u{1b}[2J"), None);
        let long = format!("{}1", "1+".repeat(100_000));
        assert!(needed(&long).is_some_and(|(w, _)| w > 100_000));
    }

    #[test]
    fn values_are_short_and_never_falsely_zero() {
        for (value, expected) in [
            (0.0, "0"),
            (3.0, "3"),
            (-0.5, "-0.5"),
            (std::f64::consts::PI, "3.1416"),
            (100.0, "100"),
            (123_456.789, "123456.789"),
            (4_294_967_295.0, "4294967295"),
            (1e15, "1e15"),
            (0.000_05, "5e-5"),
            (-1.234_56e-100, "-1.23e-100"),
        ] {
            assert_eq!(short(value), expected);
        }
        assert!(short(f64::MIN).len() <= BLOCK - CAR_PADDING);
    }
}
