---
title: A Small Guide to Rust Errors
author: Minho
description: Example book for ebookify
---

# Getting Started

Rust makes error handling explicit[^why]. This short guide shows the basics.

![A diagram of Result](img/result.svg)

## Installing

Use the official installer, then check the version:

```sh
rustc --version
```

# Results and Options

A `Result<T, E>` is either `Ok(T)` or `Err(E)`.

```rust
fn parse(s: &str) -> Result<i32, std::num::ParseIntError> {
    s.trim().parse::<i32>()
}
```

| Type      | Success | Failure |
|-----------|---------|---------|
| `Result`  | `Ok`    | `Err`   |
| `Option`  | `Some`  | `None`  |

## The question mark

The `?` operator returns early on errors[^q]. See also [the first chapter](#getting-started).

> Tip: keep error types small.

# Wrapping Up

- [x] Learned `Result`
- [ ] Learned custom error types

[^why]: Unlike exceptions, errors are ordinary values.
[^q]: It also converts the error with `From`.
