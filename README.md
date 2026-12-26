# ![shuntvm](docs/images/logo.svg)

[![crates.io](https://img.shields.io/crates/v/shuntvm.svg)](https://crates.io/crates/shuntvm)
[![License](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)](#license)
[![Zero Panic](https://img.shields.io/badge/safety-zero--panic-brightgreen.svg)](#safety--error-taxonomy-shunterror)

**`shuntvm`** is a deterministic, zero-dependency mathematical and bitwise expression engine written in safe Rust. It compiles infix expressions into Reverse Polish Notation (RPN) via Dijkstra's Shunting-Yard algorithm and executes the resulting bytecode stream on a stateful stack virtual machine.

Built with strict compile-time lint enforcement (`#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]`), `shuntvm` guarantees that arbitrary or malformed user input never causes a runtime panic—every lexical, syntactic, and mathematical fault is surfaced as a strongly-typed `ShuntError`.

![A shuntvm session: two bad expressions each get a clear error, then 5 + 2 * 3 returns 11](docs/images/repl.gif)

---

## Architecture Pipeline

Every expression goes through three stages. Each one either passes its result on or stops with a typed `ShuntError`.

![Pipeline diagram. The text "pi * r ^ 2" goes through the lexer to become the tokens pi, *, r, ^, 2. The shunting yard reorders them into postfix: pi, r, 2, ^, *. The stack machine, with r = 5, returns 78.53981633974483. Each stage can instead return a ShuntError.](docs/images/architecture.png)

1. **Lexer** ([`src/lexer.rs`](src/lexer.rs)): reads decimal, hexadecimal and binary numbers, names and operators, and decides whether each `-` is a subtraction or a negation.
2. **Shunting yard** ([`src/parser.rs`](src/parser.rs)): uses Dijkstra's algorithm to turn the tokens into postfix order, so precedence and parentheses are settled before anything runs.
3. **Stack machine** ([`src/vm.rs`](src/vm.rs)): evaluates the postfix tokens on a stack of `f64` values and keeps variables, constants and `ans` between expressions.

Here is the second stage at work. Numbers and names roll straight through, while operators wait on the stack:

![Animation of the shunting yard: pi, r and 2 move straight to the output while * and ^ wait on the operator stack, then ^ leaves first because it has higher precedence](docs/images/shunting-yard.gif)

---

## Key Features

- **Zero-Panic Execution**: Total resilience against invalid syntax, stack underflows, domain violations, and division by zero.
- **Checked Against a Second Calculator**: A million generated expressions compared with a separate implementation, with [zero disagreements](#checking-the-answers).
- **Zero External Dependencies**: Implemented entirely with the Rust standard library (`std`).
- **Multi-Base Numeric Literals**: Native support for IEEE-754 floats (`3.1415`), hexadecimal (`0xFF`), and binary (`0b1010`) literals.
- **Bitwise Operations with Integer Guards**: Supports bitwise AND (`&`), OR (`|`), XOR (`xor`), left shift (`<<`), and right shift (`>>`). Rejects floating-point numbers with fractional components via `ShuntError::IntegerRequired`.
- **Context-Aware Unary Operators**: Automatically distinguishes binary subtraction (`5 - 3`) from unary negation (`-5`, `3 * -2`, `--4`, `-5 ^ 2`) at the lexical boundary.
- **Right-Associative Exponentiation**: Properly evaluates chained powers (`2 ^ 3 ^ 2` evaluates to `2 ^ 9 = 512`, not `64`).
- **Step-by-Step Replay**: `:track` animates how an expression is evaluated, right in the terminal.
- **Stateful Register Memory**: Built-in constants (`pi`, `e`), automatic `ans` register tracking, and user-defined variable assignment (`x = 0x10 * 2`).

---

## Supported Grammar & Precedence Table

Operators are listed from highest to lowest precedence:

| Precedence | Operator / Construct                       | Associativity | Description                                        |
| :--------: | :----------------------------------------- | :-----------: | :------------------------------------------------- |
|   **9**    | `sin`, `cos`, `sqrt`, `abs`, `log`, `fact` |    Prefix     | Built-in scientific & combinatorial functions      |
|   **8**    | `-` (Unary)                                |     Right     | Unary negation, so `-5 ^ 2` is `(-5) ^ 2 = 25`     |
|   **7**    | `^` (or `**`)                              |     Right     | Exponentiation                                     |
|   **6**    | `*`, `/`, `%`                              |     Left      | Multiplication, division, modulo                   |
|   **5**    | `+`, `-`                                   |     Left      | Addition, subtraction                              |
|   **4**    | `<<`, `>>`                                 |     Left      | Bitwise shifts (integer guard enforced)            |
|   **3**    | `&`                                        |     Left      | Bitwise AND (integer guard enforced)               |
|   **2**    | `xor`                                      |     Left      | Bitwise XOR (integer guard enforced)               |
|   **1**    | `\|`                                       |     Left      | Bitwise OR (integer guard enforced)                |
|   **0**    | `=`                                        |     Right     | Variable assignment (`ident = expr`)               |

---

## Quick Start

### Interactive REPL CLI

Install shuntvm and start the interactive shell:

```bash
cargo install shuntvm
shuntvm
```

Example session:

```text
shuntvm v0.1.2 — Type 'exit' or 'quit' to leave.
› 3 + 4 * 2 / (1 - 5) ^ 2 ^ 3
3.0001220703125
› mask = 0b1010 | 0x05
15
› (mask & 0x0F) + sqrt(16)
19
› 3.5 & 2
Error: integer operand required for '&'
› 10 / (5 - 5)
Error: division by zero
```

The prompt has the editing keys you'd expect: the arrow keys move through the line and bring back earlier ones, and Ctrl+C clears it.

### Watch It Think: `:track`

Put `:track` in front of any expression to see how it is worked out. The text is cut into tokens, the shunting yard sorts them, and the stack machine runs the result:

![:track pi * r ^ 2, animated. The text splits into coloured tokens. Names and numbers roll straight to the output while the operators wait on a siding, and ^ leaves before *. The stack machine then turns 3.1416, 5 and 2 into 78.5398.](docs/images/track.gif)

It replays the steps the real parser and VM took, including where an expression fails. Your variables and `ans` are left alone.

- Press any key to skip to the end.
- `:speed 1` slows it down and `:speed 4` speeds it up. Any number from 0.25 to 10 works, and 2 is the default.
- In a small window, on Windows, or when the output is piped, the same steps are shown as a table.

### Library Usage

`shuntvm` can be embedded directly as a library crate to evaluate expressions inside your own Rust applications. Add it to your project:

```bash
cargo add shuntvm
```

Then create an `Engine` and evaluate expressions:

```rust
use shuntvm::{Engine, ShuntError};

fn main() -> Result<(), ShuntError> {
    let mut vm = Engine::new();

    vm.eval("radius = 5")?;
    let area = vm.eval("pi * radius ^ 2")?;

    println!("Computed Area: {:.4}", area);
    Ok(())
}
```

To get the steps as data, use `Engine::trace`. It leaves the engine's variables unchanged:

```rust
use shuntvm::{Engine, Step};

let trace = Engine::new().trace("2 + 3 * 4");
assert_eq!(trace.result, Ok(14.0));

let operations = trace.steps.iter().filter(|step| matches!(step, Step::Apply { .. }));
assert_eq!(operations.count(), 2);
```

---

## Safety & Error Taxonomy (`ShuntError`)

Every failure state across the lexer, parser, and virtual machine maps to a deterministic variant in `ShuntError`:

- `InvalidToken(String)` — Unrecognized or malformed token encountered during tokenization.
- `MalformedNumber(String)` — Invalid numeric literal (e.g., `3.14.15`, `0xZZ`, lone `.`).
- `MismatchedParenthesis` — Unclosed `(` or stray `)` detected during Shunting-Yard compilation.
- `EmptyExpression` — Empty input or whitespace-only expression.
- `StackUnderflow(String)` — Operator or function invoked with insufficient operands on the VM stack.
- `TrailingValues(usize)` — Evaluation terminated with multiple unconsumed values on the stack (e.g., `5 5`).
- `DivisionByZero` — Attempted division (`/`) or modulo (`%`) by `0.0`.
- `DomainError(String)` — Mathematical domain violation (e.g., `sqrt(-1)`, `log(0)`).
- `UndefinedValue(String)` — Referenced identifier does not exist in VM register memory.
- `ConstantAssignment(String)` — Attempted to assign to a built-in constant (`pi`, `e`).
- `IntegerRequired(String)` — Bitwise or factorial operation invoked on a number with a non-zero fractional part.

---

## Running the Test Suite

Run the unit and integration test suites (covering precedence, associativity, multi-base literals, register state, and all error variants):

```bash
cargo test
cargo clippy -- -D warnings
```

### Checking the Answers

[`tests/second_opinion.py`](tests/second_opinion.py) compares shuntvm with a second calculator, written separately in Python with a different method. It generates a million expressions, always the same ones, and both sides must give the same number to 12 digits or both refuse the expression:

```bash
cargo build --release
python3 tests/second_opinion.py
```

```text
1,000,000 expressions compared, 552,400 of them different
685,933 have an answer, 314,067 should be refused
0 disagreements
```

The second calculator follows shuntvm's own rules, such as `-5 ^ 2` being 25. Run against version 0.1.1, which got `2 + sin -1` wrong, the same check finds 10,348 disagreements.

## License

Licensed under either of the [MIT license](LICENSE) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
