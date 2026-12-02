# Microbenchmarks (2026-11-28)

Small programs that each do one ordinary thing many times, in Hex and in
Go and Node (some in Rust), written for the performance survey behind
T248–T255 of `docs/plan-m6.md`. They are not part of `bench/check.sh`.

- `str/`, `arr/`, `cow/`, `map/`, `lang/`, `json/`, `html/`, `conc/` and
  `conc2/` each hold `main.hex`, `main.go`, `main.js` and sometimes
  `main.rs`. A program takes a mode and a size: `./main interp 2000000`.
  `results.txt` in each folder is what was measured on 2026-11-28
  (compiler 5cb4cd9, `--release`, macOS arm64).
- `diag/` to `diag5/` measure single constructs: one array store, one
  `push`, one call that returns a small value, one `Shared.update`.
- `hello/` is the cost of starting a program, which the ratios leave out.
- `html2/` is a page of `Html` with `Html.Css` (head, nav, hero, a list
  of rows, footer) for T260 and T261 (2026-12-01): `per.sh ./main` prints
  the cost of one round of each mode, from the difference between two
  round counts. `srv/` serves the same page over `Http`; `srv/http.sh`
  needs the load generator of `bench/load` built as `srv/load`.

## Running

Build each program where it is, then measure it:

```bash
hex build --release main.hex
go build -o main_go main.go
```

```bash
./run3.sh str interp 2000000
```

`m.sh` runs a command twice under `/usr/bin/time -l` and prints the lower
count of instructions retired, the peak memory, and with `HEXS=1` the
allocation counts of `HEX_STATS`. `mc.sh` is the same with three runs, for
the concurrency programs. `run3.sh` and `run4.sh` run one mode in every
language that has a binary in the folder. `table.py` turns the
`results.txt` files into one table.

Compare instructions, not seconds: the counts hold on a busy machine, the
times do not. The scripts read macOS's `time -l`; on Linux use `perf stat`.
