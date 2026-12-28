# Contributing to Kritzl

Kritzl is a student project, and help is welcome, with or without Rust.

## Help without programming

- **Report a problem** or wish with the [issue forms](https://github.com/DukeDuneMessiah/Kritzl/issues/new/choose). Name your
  system, your pen or tablet and the version shown in the settings.
- **Test** a release on your hardware, especially pens, Linux desktops and Android tablets, and say what works too.
- **Translate or proofread**: the English texts of the app are in `kritzl-desktop/i18n/en.tsv`, the website in
  `website/src/`.
- **Improve the guide** (`website/src/*/docs.html`) or write an example from your studies.

Please do not attach private notebooks, names or course material to public issues.

## Change the code

```bash
git clone https://github.com/DukeDuneMessiah/Kritzl.git
cd Kritzl
git switch dev
cargo run --release -p kritzl-desktop
```

You need a current stable Rust. Before you open a pull request **against `dev`**:

```bash
cargo fmt
cargo clippy -p kritzl-core -p kritzl-ffi -p kritzl-desktop --all-targets -- -D warnings
cargo test -p kritzl-core && cargo test -p kritzl-desktop
```

For the website: `python3 website/build.py && python3 website/check.py`.

## Rules that matter

- Read [AGENTS.md](AGENTS.md) and [ARCHITECTURE.md](ARCHITECTURE.md): where code belongs, and how we work.
- **The pen stroke must never get slower.** Read the [performance rules](docs/stift-latenz/PERFORMANCE_RULES.md) before
  touching the editor, canvas or saving, and add a line `Tempo: …` to your commit message.
- Commit messages and code comments are English. UI strings are written in German in the code and get their English
  entry in the language table.
- Commit with your GitHub `noreply` address.

Contributions are licensed under [GPL-3.0-only](LICENSE), like the rest of the project.
