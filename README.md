# Niebo

Niebo is an experimental compiler and language project. It is aimed at end-to-end compiler construction rather than isolated parsing work, so the repository covers the full path from grammar and parsing through AST construction, project loading, preprocessing, LLVM lowering, and native object generation.

The current implementation already includes a custom frontend built with Pest, a project model loaded from `chmura.toml`, a code generator built on Inkwell, and early C interop support through `libclang`. During code generation, local variables and callable functions are tracked separately, which keeps lvalue handling and call lowering clean and matches the shape of an LLVM-backed compiler.

## Language Scope

Niebo is intended as a systems language with explicit types, compiled native output, and visible low-level interop. At the language-design level, the project is aiming for modules, interfaces, inherent method blocks, trait-style extension blocks, algebraic and low-level data types, generics, pattern matching, and direct access to C headers through declarations such as `header stdio::printf;`.

## Example

```niebo
header stdio::printf;

fn main() -> i32 {
    let mut i : i32 = 0;
    while i < 10 {
        printf("%d\n", i);
        i = i + 1;
    }
}
```

## How To Use

Use the `stable` branch to run the application, the `main` branch may contain work-in-progress compiler changes, while `stable` is the better default for trying the project.

```bash
git clone -b stable https://github.com/HasSak-47/yaidl.git
```

The compiler can load either a Niebo project directory or a single `.nb` script file. To compile a project, run:

```bash
cargo run -- ./test --mode project --out out.o
```

This treats `./test` as a project directory containing `chmura.toml` and a `src/` tree. To compile a standalone script instead, run:

```bash
cargo run -- ./test/src/main.nb --mode script --out out.o
```

In both cases, `PATH` is the input path, `--mode` selects whether that path is interpreted as a project or a single script, and `--out` chooses the backend output path.

## Lowering

The backend lowers the validated slot IR to LLVM IR. The lowerer keeps the validation `TypeRegistry` so named types can be resolved to their full shapes before LLVM types and member layouts are created.

The current lowering path includes:

- struct aggregates and named struct member access;
- writable member addresses for assignments such as `data.field = value`;
- raw-pointer indexing through typed LLVM `getelementptr` instructions;
- integer and floating-point arithmetic and comparisons;
- numeric coercions such as `@into<f32>(value)`;
- direct calls, C declarations, and C variadic calls, including the required `float`-to-`double` promotion for variadic arguments.

The compiler currently writes generated `.proc.nb`, `.ir`, and `.ll` files when the output path is a directory. Native object generation and broader language support remain in progress.

## Tech Stack

The project is built primarily

- Rust
- Pest
- Inkwell
- LLVM
- `libclang`
- `serde`
- `toml`

## Status

The parser and AST describe more of the language than the backend fully lowers today. The implemented subset includes functions, blocks, local variables, integer and floating-point literals, arithmetic and comparison expressions, assignments, `while` loops, struct values and member access, pointer indexing, direct calls, numeric coercions, and C-style imports.

Niebo is in active development. The frontend and backend pipeline are functional for a limited subset of the language, while broader type resolution, richer expression support, and more complete lowering are still being built out.
