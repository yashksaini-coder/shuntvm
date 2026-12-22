# shuntvm

[![License](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)](#license)
[![Zero Panic](https://img.shields.io/badge/safety-zero--panic-brightgreen.svg)](#safety--error-taxonomy-shunterror)

**`shuntvm`** is a deterministic, zero-dependency mathematical and bitwise expression engine written in safe Rust. It compiles infix expressions into Reverse Polish Notation (RPN) via Dijkstra's Shunting-Yard algorithm and executes the resulting bytecode stream on a stateful stack virtual machine.

Built with strict compile-time lint enforcement (`#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]`), `shuntvm` guarantees that arbitrary or malformed user input never causes a runtime panic—every lexical, syntactic, and mathematical fault is surfaced as a strongly-typed `ShuntError`.

---

## Architecture Pipeline

```text
Raw Input (&str)
   │
   ▼  [Stage 1: Lexer (src/lexer.rs)]
   │  • Peekable character stream scanner
   │  • Multi-base literal parsing (Decimal, 0x Hex, 0b Binary)
   │  • Context-sensitive unary negation disambiguation
   │
Infix Token Stream (Vec<Token>)
   │
   ▼  [Stage 2: Shunting-Yard Compiler (src/parser.rs)]
   │  • Operator precedence & associativity resolution
   │  • Function call & parenthesis validation via operator stack
   │
Postfix / RPN Bytecode (Vec<Token>)
   │
   ▼  [Stage 3: Stack Virtual Machine (src/vm.rs)]
   │  • Operand evaluation stack (Vec<f64>)
   │  • Strict integer guards for bitwise & factorial operations
   │  • Stateful session register memory (HashMap<String, f64>)
   │
Result<f64, ShuntError>
```

---

## Key Features

- **Zero-Panic Execution**: Total resilience against invalid syntax, stack underflows, domain violations, and division by zero.
- **Zero External Dependencies**: Implemented entirely with the Rust standard library (`std`).
- **Multi-Base Numeric Literals**: Native support for IEEE-754 floats (`3.1415`), hexadecimal (`0xFF`), and binary (`0b1010`) literals.
- **Bitwise Operations with Integer Guards**: Supports bitwise AND (`&`), OR (`|`), XOR (`xor`), left shift (`<<`), and right shift (`>>`). Rejects floating-point numbers with fractional components via `ShuntError::IntegerRequired`.
- **Context-Aware Unary Operators**: Automatically distinguishes binary subtraction (`5 - 3`) from unary negation (`-5`, `3 * -2`, `--4`, `-5 ^ 2`) at the lexical boundary.
- **Right-Associative Exponentiation**: Properly evaluates chained powers (`2 ^ 3 ^ 2` evaluates to `2 ^ 9 = 512`, not `64`).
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

Clone the repository and launch the interactive virtual machine shell:

```bash
git clone https://github.com/yashksaini-coder/shuntvm.git
cd shuntvm
cargo run --release
```

Example session (each expression is followed by the REPL's reply):

```text
shuntvm v0.1.0 — Type 'exit' or 'quit' to leave.
3 + 4 * 2 / (1 - 5) ^ 2 ^ 3
3.0001220703125
mask = 0b1010 | 0x05
15
(mask & 0x0F) + sqrt(16)
19
3.5 & 2
Error: integer operand required for '&'
10 / (5 - 5)
Error: division by zero
```

### Library Usage

`shuntvm` can be embedded directly as a library crate to evaluate expressions inside your own Rust applications. Add it as a Git dependency:

```toml
[dependencies]
shuntvm = { git = "https://github.com/yashksaini-coder/shuntvm" }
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

## License

Licensed under either of the [MIT license](LICENSE) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
