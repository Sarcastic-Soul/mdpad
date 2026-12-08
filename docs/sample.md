# Markdown test file

Plain text with **bold**, *italic*, ~~strike~~, `inline code` and a [link](https://example.com).

## Table

| Feature | Left | Center | Right |
|:--------|:-----|:------:|------:|
| Tables  | yes  | yes    | 1.00  |
| Long cell text that should wrap nicely inside the column without breaking the layout | a | b | 22.50 |
| Unicode | ✓ é ü 日本 | — | 300 |

## Task list

- [x] Parse markdown
- [ ] Render Mermaid
  - [ ] Nested item

## Code

```rust
fn main() {
    let words = vec!["fast", "small", "native"];
    for w in &words {
        println!("{w}");
    }
}
```

```python
def fib(n: int) -> int:
    return n if n < 2 else fib(n - 1) + fib(n - 2)
```

## Math

Inline: $E = mc^2$ and $\sum_{i=1}^{n} i = \frac{n(n+1)}{2}$.

$$
\int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}
$$

## Mermaid flowchart

```mermaid
flowchart LR
    A[Open file] --> B{Changed?}
    B -- yes --> C[Re-parse]
    B -- no --> D[Idle]
    C --> E[Render preview]
    E --> B
```

## Mermaid sequence

```mermaid
sequenceDiagram
    participant U as User
    participant E as Editor
    participant P as Preview
    U->>E: types
    E->>P: debounced update
    P-->>U: rendered view
```

## Quote and footnote

> Fast software is a feature.

Here is a footnote reference.[^1]

[^1]: And here is the footnote.

## Image

![Rust logo](https://www.rust-lang.org/logos/rust-logo-512x512.png)

---

End of file.
