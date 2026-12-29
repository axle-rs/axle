# Design: terminal UI

When many tasks run at once, their interleaved lines are hard to follow. In a terminal, `axle run` shows the run as a list of tasks beside the output of the one you pick, lets you search that output, type into tasks that ask for input, and restart a dev server without stopping the rest. `--ui stream` turns it off, and it never changes what runs or what the run returns.

## What the user sees

- The list groups the tasks under **Running**, **Failed**, **Done** and **Waiting**, each heading with its count and only while it holds a task, so what's finished and what's left never mix; inside a group, tasks keep the order they started in. Done tasks' names are dimmed, and a pinned task has a bold `◆`. Each has an icon in its state's colour: a spinning `⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏` while it runs, `✓` when it passed, `✗` when it failed, `■` when it was stopped, `○` when it was skipped and `·` while it waits. On the right is the time it took, or so far, and `ready` or `cached` where that applies. The icons come from the braille, dingbat and geometric shape ranges, which common terminal fonts draw one column wide, and the UI measures each one's width before drawing, so the list stays aligned. The header has the command on the left, with `axle` in bold, and on the right a bar that fills as tasks finish, `done/total`, how many came from the cache and failed, and how long the run has taken. The bar is the terminal's own text colour while the run goes, green when it ended with no failure and red once a task fails. Panes share their borders, with rounded corners only on the outside, and the bottom line shows each key as a badge beside what it does. The UI is black and white like the website: a running task, the selected task and the selected pane's border are in the terminal's own text colour, where the rest is dimmed, and search matches swap text and background. Colour only marks a state: blue for `cached`, and green `✓` and red `✗`, so pass and fail read as they do everywhere else.
- The right pane shows the selected task's output with its colours and cursor movements, as it would look in a terminal of its own. Scrolling goes back through everything the task printed in this run.
- `p` pins the selected task, and up to four pinned tasks share the right pane, side by side when the terminal is wide and stacked when it isn't. `p` on a pinned task unpins it.
- `/` searches the selected task's output; `n` and `N` move between matches, which are highlighted. `Esc` leaves the search.
- `Enter` on a task that is running and has `interactive = true` sends the keys you type to it, until `Ctrl+Z` gives them back to the UI. The bottom line says so while it lasts.
- `r` restarts a persistent task: it is stopped as on Ctrl+C, then started again with the same command. Tasks that waited for it to be ready aren't restarted.
- `q` or Ctrl+C stops the run as Ctrl+C does without the UI. A second Ctrl+C kills what is left.
- When every task has ended and none is persistent, the UI closes by itself. Then the normal terminal gets the summary of a [plain run](02-task-graph-and-runner.md), the output of every failed task, so nothing important disappears with the UI, and the time the cache saved:

```
6 tasks passed, 1 failed in 8.4s, 2 from the cache, saving 31.2s
```

### When the UI is used

It is the default. `--ui stream`, `ui = "stream"` under `[run]` or `AXLE_UI=stream` keeps the labelled logs instead, and `tui` is the other value. The [usual order](05-configuration.md#where-settings-come-from) decides between them. The UI is still left out, without a warning, when:

- the output isn't a terminal, or the `CI` variable is set to anything but an empty value, `0` or `false`;
- `--json`, `--dry` or `--output-logs=none` is given, since each of them asks for a different output;
- the run has a single task, unless that task is persistent or interactive. One task has nothing to switch between, and its plain output is easier to copy.

## Rules

- **The UI only shows and steers a run.** It reads the same events as `--json` and talks to the scheduler only through the [`Control` channel](foundations.md#running-tasks): `Stop`, `Restart(task)` and `Input(task, bytes)`. Everything that decides what runs, in which order, and whether it passed stays in `axle-run`, so a run's result and exit code are the same with or without the UI, and a test checks that for every fixture.
- **Tasks run inside a pseudo-terminal under the UI**, so tools see a terminal, keep their colours and progress bars, and an interactive task can be typed into. A pseudo-terminal merges standard output and standard error, so their lines arrive as `stdout` events. Plain logs keep using pipes, which keep the two apart.
- **The UI doesn't enter the hash.** A task cached under the UI comes back in a plain run and the other way around. The stored log is replayed as it was printed, and colours are dropped as usual when the output isn't a terminal.
- **Interactive tasks don't need the whole terminal under the UI.** In plain logs an interactive task keeps the terminal to itself and runs alone. Under the UI it gets its own pseudo-terminal, so it runs alongside the others and gets input only while you type into it.
- **Restarting a task is a new start of the same task.** The scheduler stops it, sends `task-restarted`, and starts it again, which sends `task-started`. A restarted task is never cached, since persistent tasks aren't. The run's result counts the last start only.
- **The terminal is always given back.** The UI switches to the alternate screen and raw mode, and leaves them on every exit: the run ending, an error, a panic, or Ctrl+C. A panic hook restores the terminal before the message is printed.

## Code

- **`axle-config`:** `run.ui`, a `Ui { Stream, Tui }`, set by `--ui` and `AXLE_UI` too, in the schema and in `axle show`.
- **`axle-run`:**
    - `Control::Restart` and `Control::Input`.
    - `Way.terminal`, which runs a task in a pseudo-terminal with [`portable-pty`](https://crates.io/crates/portable-pty), in a size the UI can change.
    - The `task-restarted` event, and `savedMs` on `cache-hit`: the duration stored with the entry.
    - A task's terminal can ask where its cursor is, as Windows does when a task starts, and Axle answers. What a task in a pseudo-terminal printed goes into the cache as the lines it showed, rendered with `vt100`, so a later replay as labelled lines carries no cursor moves.
- **`axle-ui`:**
    - A `tui` module. `App` folds events into each task's state and screen, a [`vt100`](https://crates.io/crates/vt100) parser per task. `View` draws `App` with [`ratatui`](https://crates.io/crates/ratatui) on [`crossterm`](https://crates.io/crates/crossterm).
    - The closing summary says how much time the cache saved, for plain logs too.
- **`axle-cli`:** chooses the UI as described above, runs the scheduler on its own thread, and gives the UI the events and the control channel.

`App` holds no terminal and draws nothing, so the tests can feed it events and key presses and look at its state. `View` draws onto any `ratatui` backend, which is how the snapshot tests see the screen.

## Tests

- **Screens:** `View` drawn on `ratatui`'s test backend. A run with a task in every state is compared whole, as plain text in the test; search, pinning, typing, restarting and scrolling are checked by what the screen shows.
- **State:** `App` fed events and key presses, checking the order of tasks, selection, the controls it sends, pins and scrolling.
- **End to end:** `axle run --ui=tui` started inside a pseudo-terminal on Linux, macOS and Windows: restart a dev server with `r` and stop the run with `q`. The screen is read back with the same `vt100` parser.
- **Same result:** a passing and a failing run with `--ui=stream` and `--ui=tui` give the same exit code and summary, and a run under the UI caches output that replays as clean labelled lines.
- **When the UI is left out:** not a terminal, `CI`, `--json`, `--dry`, `--output-logs=none` and a single task all print plain logs.

### Speed

Drawing must never slow the run: the UI redraws at most 30 times a second and writes only the cells that changed, and a task printing faster than that is read in full but drawn once per frame. Running a task in a terminal costs time by itself: a Node script writing 50,000 lines takes about twice as long into a terminal as into a pipe, under the UI or not. So the UI is measured against the same tasks running straight in a terminal. With two tasks printing 500,000 lines between them, it adds about 20% on Linux and 12% on Windows, half of it from following each task's screen and half from the same line handling labelled logs use; tasks that print a normal amount add nothing noticeable. A release-build test fails if the UI takes more than half as long again as the terminal alone.

## Out of scope

- Mouse support beyond the scroll wheel.
- Saving a run's screen to look at later; `--json` output saved to a file serves that.
- Showing the task graph in the terminal. `axle graph --web` shows it in the browser; see the [graph explorer](11-graph-explorer-and-ai-agents.md).

## Decisions

1. **Draw with `ratatui` on `crossterm`, and emulate each task's terminal with `vt100`.** `ratatui` is the standard Rust library for terminal UIs and `crossterm` works the same on Linux, macOS and Windows. A full emulator, such as the one inside a terminal app, would handle more escape codes, but is several times the size, and `vt100` covers colours, cursor movement and clearing, which is what build tools and dev servers print.
2. **Run tasks in a pseudo-terminal only under the UI.** Tools then behave as in a terminal and interactive tasks can be typed into. Plain logs keep pipes, so standard output and standard error stay apart where scripts and CI read them.
3. **Leave the UI out quietly** when the output isn't a terminal, in CI, with `--json`, `--dry` or `--output-logs=none`, and for a single task that isn't persistent or interactive. It can then be the default without breaking CI logs or scripts, and a warning on every CI run would only be noise.
4. **Close the UI when the run ends,** unless a persistent task is still running, and print the summary and the output of failed tasks to the normal terminal. Failures stay in the scrollback, where people copy them from, instead of vanishing with the alternate screen.
5. **Interactive tasks run alongside the others under the UI.** Each has its own pseudo-terminal and gets input only when you type into it, so an interactive task doesn't hold up the run. In plain logs it still runs alone with the terminal.
6. **Restart only persistent tasks, and not the tasks that wait for them.** Restarting a dev server is the common need. Restarting what depends on it would rerun builds that didn't change; [watch mode](09-watch-mode.md) is where reruns on change belong.
7. **Snapshot tests compare plain text written in the test**, not snapshot files managed by a tool. The screens are small, a reviewer sees the expected screen next to the code that makes it, and there is no extra dependency.
8. **The UI is the default in a terminal.** It was opt-in at first, behind `--ui tui`. Where it can't help, decision 3 leaves it out anyway, and `--ui stream`, `ui = "stream"` or `AXLE_UI=stream` turns it off.
