# Burn Rate Tracker

A desktop app that shows how much of the week you have left, and lets you compare it against your own usage — rendered as a glowing 3D plasma tube with a countdown clock.

Type a percentage and the app tells you whether you are **ahead** or **behind** the schedule, and how long until the schedule catches up with your usage.

![Burn Rate Tracker — idle state](docs/screenshot-idle.png)

![Burn Rate Tracker — ahead of schedule (85%)](docs/screenshot-ahead.png)

![Burn Rate Tracker — behind schedule (30%)](docs/screenshot-behind.png)

## What it does

- **Weekly burn rate** — tracks the percentage of the current week that has elapsed (the week runs from Wednesday 15:30 UTC to the following Wednesday 15:30 UTC).
- **Your usage** — enter a percentage (0–100) in the glass pill to see where you stand.
- **Ahead / behind verdict** — a boxed callout tells you if your usage is ahead of or behind the schedule, with the exact difference.
- **Countdown clock** — a floating ring shows how long until the schedule catches up with your usage, in hours, minutes, and seconds.
- **3D plasma scene** — the whole thing is drawn with a custom GLSL shader: a plasma-filled tube, glowing rings, lightning, cinders, and a countdown ring, all animated continuously.

## Screenshots

| Idle | Ahead of schedule | Behind schedule |
|---|---|---|
| ![Idle](docs/screenshot-idle.png) | ![Ahead](docs/screenshot-ahead.png) | ![Behind](docs/screenshot-behind.png) |

## Building

Requires the Rust toolchain (stable).

```bash
cargo build --release
```

Or run the build script, which also copies the executable to the repo root:

```cmd
build.cmd
```

## Running

```bash
cargo run --release
```

Or run the built executable:

```cmd
burn-rate.exe
```

## Configuration

Two environment variables are available:

- `BURN_RATE_INPUT` — pre-fills the usage input field on launch (handy for testing and screenshots).
- `BURN_RATE_FPS` — when set, prints frame time to stderr each second (for performance tuning).

## Tech stack

- **Rust** with [eframe](https://github.com/emilk/egui) / egui for the window and UI.
- A custom GLSL fragment shader (`src/scene.frag`) rendered through `egui_glow` for the 3D plasma scene.
- [chrono](https://github.com/Chronoster/chrono) for date/time math.

## License

MIT OR Apache-2.0