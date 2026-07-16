# OpenWheel

A tiny Rust daemon that turns a Logitech G29 racing wheel into a force-feedback autothrottle quadrant for X-Plane 12.

It reads the wheel's rotation as a throttle position, mirrors your engine's actual state back through the wheel's motor, and gets out of the way when X-Plane's autothrottle is flying the plane — the wheel physically moves to match, like a real yoke-mounted throttle quadrant would.

> **Status: alpha (v0.1.0-alpha).** This works on my rig. It has not been tested on a fleet of setups, and force feedback code talking directly to a device driver is exactly the kind of thing that can go wrong in interesting ways. Read the whole README before you plug anything in, especially the force feedback section.

---

## Why this exists

X-Plane 12 doesn't know what to do with a car wheel, and there's no off-the-shelf way to get a G29 to behave like a motorized throttle quadrant that reflects autothrottle movement. OpenWheel bridges the two: it talks to the G29 directly over `evdev` for input and force feedback, and talks to X-Plane over its UDP dataref protocol for engine data.

The result — when it's working right — is a throttle lever that:

- Maps wheel rotation to throttle percentage with a configurable curve
- Sends that throttle to X-Plane in real time
- Physically drives itself to the correct position when autothrottle is engaged, using a PD controller against the throttle readback dataref
- Detects if you grab the wheel and override the autothrottle, and hands control back to you automatically

All of it runs in a terminal UI so you can watch angle, throttle %, N1, latency, and force feedback strength live while you fly.

## What you'll need

**Hardware**
- A Logitech G29 (or G920 — same driver family, untested but likely fine) with force feedback working
- Linux. This project is built entirely on `evdev` and `/dev/input`, there is no Windows or macOS support and none is planned for this alpha
- A machine running X-Plane 12, either the same box or one reachable over your LAN

**Software**
- Rust (2024 edition — see [Building](#building) for the minimum toolchain)
- X-Plane 12 with UDP enabled (it is by default)
- Your G29 recognized by the kernel with a working `hidraw`/`joydev` force feedback interface — most distros handle this out of the box, but see [Linux permissions](#linux-permissions) below if the device doesn't show up

## Building

Clone it and build in release mode — you want release mode, the force feedback loop runs on a 5ms tick and debug builds will make it feel mushy:

```bash
git clone https://github.com/enviksy/openwheel.git
cd openwheel
cargo build --release
```

The binary ends up at `target/release/openwheel`. There's no installer, no packaging, just copy it wherever you run things from, or run it in place with `cargo run --release`.

The `Cargo.toml` pins a `[profile.release]` with LTO and `codegen-units = 1`, so the first release build will take a bit longer than you're used to. That's intentional — it's shaving off latency, and latency is the entire point of this project.

## Linux permissions

By default your G29's `/dev/input/event*` node is owned by `root:input`, which means a normal user process can't open it for force feedback. You've got two options:

1. Add yourself to the `input` group and re-login:
   ```bash
   sudo usermod -aG input $USER
   ```
2. Or write a udev rule if you want it to Just Work without group changes — up to you, group membership is simpler for a single-user rig.

If OpenWheel logs `G29 not found` or `Failed to open G29`, this permissions issue is the first thing to check, right after "is it actually plugged in."

## Configuring

Everything lives in `config.toml` in the working directory. It's read on startup (`Config::load_or_default`) and falls back to sane defaults if the file is missing, so you can technically run OpenWheel with zero config — but you'll want to at least look through this once.

```toml
[xplane]
ip = "127.0.0.1"       # where X-Plane is running
port = 49000           # X-Plane's UDP port
send_rate_hz = 60       # how often we push throttle to X-Plane
receive_rate_hz = 30    # how often we ask X-Plane for dataref updates
send_throttle = true    # see the warning below before touching this

[device]
path = ""               # leave blank to auto-detect via /dev/input/by-id
ff_gain = 80             # force feedback strength, 0-100
poll_interval_us = 2000  # 2ms polling — this is what gets you <10ms round trip

[throttle]
curve = "linear"          # "linear", "exponential", or "scurve"
exponent = 2.0             # only matters if curve = "exponential"
scurve_midpoint = 0.5
scurve_steepness = 6.0
dead_zone_degrees = 5.0
rotation_range = 900.0     # the G29 has ~900° of total rotation
invert = false
servo_p = 2.0               # autothrottle servo: proportional gain
servo_d = 5.0                # autothrottle servo: derivative/damping gain

[ui]
refresh_rate_hz = 60

[logging]
level = "info"
```

### The one setting that actually matters: `send_throttle`

If `send_throttle = true`, OpenWheel writes directly to `sim/cockpit2/engine/actuators/throttle_ratio_all` over UDP. **X-Plane has no idea this is happening**, which means if your G29 axis is also bound as a joystick throttle inside X-Plane's own controller settings, the two will fight each other — X-Plane's native joystick polling will stomp on what OpenWheel just sent, and the motor will feel like it's fighting you because, electrically, it kind of is.

**Before you fly:** open X-Plane's Settings → Controllers and make sure the G29's throttle axis is unbound. Let OpenWheel own the throttle entirely. This is called out in `config.toml` itself too, so you'll see it again, but it's worth internalizing now.

### Tuning the servo

`servo_p` and `servo_d` control how the wheel physically drives to match the autothrottle position when it's engaged. Think of it as a PD loop:

- `servo_p` — how hard the motor pulls toward the target angle. Too high and it'll overshoot and oscillate. Too low and it'll lag behind and feel spongy.
- `servo_d` — damping, based on wheel velocity. This is what stops the P term from making the wheel hunt back and forth. Raise it if the wheel oscillates around the target, lower it if it feels sluggish to settle.

The defaults (`p = 2.0`, `d = 5.0`) are tuned for my G29 and my particular sense of "feels right," which is a nice way of saying you should expect to tweak these for your own unit.

### Throttle curves

- `linear` — wheel angle maps 1:1 to throttle after dead zone correction. Predictable, boring, does the job.
- `exponential` — more resolution near idle, less sensitivity near full throttle. `exponent` controls how aggressive the curve is.
- `scurve` — an S-shaped curve with a configurable inflection point (`scurve_midpoint`) and steepness (`scurve_steepness`). Useful if you want fine control in the middle of the range and don't care as much about the extremes.

## Running it

```bash
cargo run --release
# or, once built:
./target/release/openwheel
```

You'll get a terminal UI with four panels: throttle (wheel angle, throttle %), X-Plane (N1, load, readback), performance (FPS, latency, poll rate), and force feedback strength — plus a status bar showing whether the G29 and X-Plane are connected.

**Keybinds**, shown at the bottom of the UI:

| Key | Action |
|-----|--------|
| `C` | Force a (re)connect to X-Plane |
| `D` | Disconnect from X-Plane |
| `R` | Reset internal state |
| `T` | Toggle test mode |
| `Q` | Quit |

### Test mode

Hit `T` and OpenWheel will run the wheel through a short scripted force feedback sequence — full force one way, full force the other, then a settle-to-center phase — without needing X-Plane connected at all. This is the fastest way to confirm the motor and effects are working before you bother booting the sim. It runs for about 6 seconds and then switches itself off.

## How it actually works, briefly

Four async loops run concurrently under Tokio, all sharing state through a `Mutex`-wrapped struct:

- **Input loop** — polls the G29's absolute axis at `poll_interval_us` (2ms by default), converts raw axis value to degrees, applies dead zone + curve + invert, and updates throttle %.
- **Network loop** — sends throttle to X-Plane over UDP at `send_rate_hz`, and separately drains incoming RREF packets for N1, throttle readback, and autothrottle state. Also handles reconnects and the manual connect/disconnect/reset commands from the UI.
- **Feedback loop** — runs every 5ms and decides what the motor should do: nothing (test mode idle / disconnected), a scripted test pattern, a passive "feel the resistance if you turn it" damping force when autothrottle is off, or the full PD servo pulling toward the autothrottle's commanded position when it's engaged.
- **UI loop** — redraws the TUI at `refresh_rate_hz` and reads keyboard input, non-blocking.

If autothrottle is engaged and the wheel's actual angle drifts more than 15° from where the servo wants it for about half a second, OpenWheel assumes you grabbed the wheel on purpose and disengages the autothrottle link — same idea as pilot override on a real servo-driven throttle quadrant.

X-Plane communication is raw UDP using X-Plane's `RREF`/`DREF` packet formats (no external crate for this — it's all hand-rolled in `xplane.rs`), subscribing to three datarefs: `engine/indicators/N1_percent`, `engine/actuators/throttle_ratio`, and `autopilot/autothrottle_enabled`.

## Known limitations (it's an alpha, after all)

- Linux only. No Windows/macOS `evdev` equivalent has been written.
- Single-engine assumption — it reads engine index `[0]` for N1 and throttle readback, so multi-engine throttle sync isn't a thing yet.
- The autodetect logic looks specifically for `Logitech_G29` in `/dev/input/by-id/`; if your udev naming differs, just set `device.path` manually in the config.
- No packaging, no systemd unit, no auto-restart on crash. You run the binary, you watch the terminal.
- Tuning (`servo_p`/`servo_d`/gain) is manual and per-device. There's no auto-tune.

## Contributing

This started as a personal project to solve a personal itch, so the code is opinionated and not overly abstracted. If you've got a G29 and X-Plane and want to poke at it — PRs welcome, especially around:

- Multi-engine dataref support
- G920/other wheel compatibility testing
- Better auto-tuning or at least a tuning wizard
- Windows support, if someone's brave enough to tackle a different FFB backend

Open an issue first if it's a bigger change, so we're not duplicating effort.

## License

The UNLICENCE. Do what you want with it, just don't blame me if your force feedback motor decides to have opinions.
