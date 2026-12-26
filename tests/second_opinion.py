#!/usr/bin/env python3
"""Checks shuntvm against a second calculator, written separately in Python.

    cargo build --release
    python3 tests/second_opinion.py [path to shuntvm]

Generates a million expressions, always the same ones, and compares every answer. Both sides must
give the same number, to 12 digits, or both must refuse the expression.

The second calculator follows shuntvm's own rules, such as -5 ^ 2 being 25. It shares no code with
shuntvm and works differently: by recursive descent, with no shunting yard and no stack machine.
"""

import math
import random
import re
import subprocess
import sys
from multiprocessing import Pool
from pathlib import Path

BATCHES, BATCH = 40, 25_000
BINARY = Path(__file__).parent.parent / "target" / "release" / "shuntvm"

TOKEN = re.compile(r"0x[0-9A-F]+|0b[01]+|\d*\.?\d+|[a-z]+|<<|>>|\*\*|[-+*/%^&|()]")
# Loosest first. Powers, signs and functions bind tighter and have their own methods.
LEVELS = [["|"], ["xor"], ["&"], ["<<", ">>"], ["+", "-"], ["*", "/", "%"]]
FUNCTIONS = {"sin": math.sin, "cos": math.cos, "abs": abs, "sqrt": math.sqrt, "log": math.log}


class Refused(Exception):
    """The expression has no answer."""


def integer(value):
    """Bitwise operators only take whole numbers that fit in 64 bits."""
    if value != int(value) or not -(2**63) <= value < 2**63:
        raise Refused
    return int(value)


def binary(op, a, b):
    if op == "+":
        return a + b
    if op == "-":
        return a - b
    if op == "*":
        return a * b
    if op in "/%":
        if b == 0:
            raise Refused
        return a / b if op == "/" else math.fmod(a, b)
    a, b = integer(a), integer(b)
    if op in ("<<", ">>"):
        if not 0 <= b < 64:
            raise Refused
        result = a << b if op == "<<" else a >> b
    else:
        result = {"&": a & b, "|": a | b, "xor": a ^ b}[op]
    # Bits shifted past the 64th are lost.
    return float((result + 2**63) % 2**64 - 2**63)


def finite(value):
    if isinstance(value, complex) or not math.isfinite(value):
        raise Refused
    return float(value)


class Calculator:
    def __init__(self, text):
        self.tokens = TOKEN.findall(text)

    def next_is(self, options):
        return bool(self.tokens) and self.tokens[0] in options

    def answer(self):
        value = self.level(0)
        if self.tokens:
            raise Refused
        return value

    def level(self, n):
        if n == len(LEVELS):
            return self.power()
        value = self.level(n + 1)
        while self.next_is(LEVELS[n]):
            op = self.tokens.pop(0)
            value = finite(binary(op, value, self.level(n + 1)))
        return value

    def power(self):
        base = self.signed()
        if self.next_is(["^", "**"]):
            self.tokens.pop(0)
            return finite(base ** self.power())
        return base

    def signed(self):
        """A minus sign or a function, and the value it applies to."""
        if self.next_is(["-"]):
            self.tokens.pop(0)
            return -self.signed()
        if self.next_is(["fact"]):
            self.tokens.pop(0)
            value = integer(self.signed())
            if not 0 <= value <= 20:
                raise Refused
            return float(math.factorial(value))
        if self.next_is(FUNCTIONS):
            return finite(FUNCTIONS[self.tokens.pop(0)](self.signed()))
        return self.value()

    def value(self):
        token = self.tokens.pop(0)
        if token == "(":
            value = self.level(0)
            if not self.next_is([")"]):
                raise Refused
            self.tokens.pop(0)
            return value
        if token in ("pi", "e"):
            return getattr(math, token)
        return float(int(token, 0)) if token[:2] in ("0x", "0b") else float(token)


def second_opinion(text):
    """The answer, or None if there is none."""
    try:
        return Calculator(text).answer()
    except (Refused, ValueError, OverflowError, ZeroDivisionError):
        return None


def expression(rng, depth=0):
    kind = rng.random()
    if depth > 3 or kind < 0.3:
        simple = "0 1 2 3 4 7 10 1000 3.5 .25 12.75 pi e 0xFF 0b101".split()
        return rng.choice([*simple, str(rng.randint(0, 10**6)), f"{rng.uniform(0, 100):.3f}"])
    inner = expression(rng, depth + 1)
    if kind < 0.42:
        return "-" + inner
    if kind < 0.55:
        name = rng.choice([*FUNCTIONS, "fact"])
        return name + rng.choice([f"({inner})", f" {inner}"])
    if kind < 0.68:
        return f"({inner})"
    op = rng.choice("+ - * / + - * / ^ ** % << >> & | xor".split())
    return f"{inner} {op} {expression(rng, depth + 1)}"


def check(job):
    binary_path, seed = job
    rng = random.Random(seed)
    lines = [expression(rng) for _ in range(BATCH)]
    run = subprocess.run(
        [binary_path], input="\n".join(lines) + "\n", capture_output=True, text=True, check=True
    )
    answers = run.stdout.splitlines()[1:]  # After the banner.
    assert len(answers) == len(lines), "expected one answer per line"

    numbers, wrong = 0, []
    for line, answer in zip(lines, answers):
        expected = second_opinion(line)
        if expected is None:
            agree = answer.startswith("Error")
        else:
            numbers += 1
            agree = not answer.startswith("Error") and math.isclose(
                float(answer), expected, rel_tol=1e-12
            )
        if not agree:
            wrong.append((line, answer, expected))
    return numbers, wrong, set(lines)


def main():
    path = sys.argv[1] if len(sys.argv) > 1 else str(BINARY)
    with Pool() as pool:
        results = pool.map(check, [(path, seed) for seed in range(BATCHES)])
    total = BATCHES * BATCH
    numbers = sum(result[0] for result in results)
    wrong = [item for result in results for item in result[1]]
    different = len(set().union(*(result[2] for result in results)))
    print(f"{total:,} expressions compared, {different:,} of them different")
    print(f"{numbers:,} have an answer, {total - numbers:,} should be refused")
    print(f"{len(wrong):,} disagreements")
    for line, answer, expected in sorted(wrong, key=lambda item: len(item[0]))[:10]:
        print(f"  {line}\n    shuntvm: {answer}\n    second opinion: {expected}")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
