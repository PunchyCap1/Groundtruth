# Ground Truth

A drag-and-drop breadboard playground for learning electronics. Build a circuit on a virtual breadboard, watch [ngspice](https://ngspice.sourceforge.io/) simulate it live, and get plain-language help when something is wrong. It is friendly enough for a first LED, and has a schematic view, a scope and the SPICE netlist for when you want more depth.

The simulator supplies the numbers; the AI supplies the teaching. Every voltage and current reading in the app comes from ngspice. An optional AI lab partner (Gemini, Claude or a model running on your own computer) explains the circuit and suggests what to try next. Its replies are labeled as AI output, and numbers it states that ngspice didn't produce are flagged "Not from the simulator".

![A wrong-row LED circuit flagged as a fault, with the fix shown as a ghost](docs/screenshots/02-fault-wrong-row.png)

**Demo video:** [docs/demo.mp4](docs/demo.mp4) (under 2 minutes). It was recorded with an earlier dark theme; the features work the same way.

## Quick start

You need [Rust](https://rustup.rs/) 1.95 or newer and ngspice.

**1. Install ngspice**

- **macOS:** `brew install ngspice`
- **Debian/Ubuntu:** `sudo apt install ngspice`
- **Windows:** install [MSYS2](https://www.msys2.org/), then run this in its UCRT64 terminal:

  ```sh
  pacman -S mingw-w64-ucrt-x86_64-ngspice
  ```

  After cloning the repository (step 2), create a file named `.env` in its folder with this line. It must point to `ngspice_con.exe`, because the plain `ngspice.exe` opens its own window.

  ```sh
  NGSPICE_PATH=C:/msys64/ucrt64/bin/ngspice_con.exe
  ```

**2. Get the code and run it**

```sh
git clone https://github.com/ohnoitsnoah/groundtruth.git
cd groundtruth
cargo run
```

The first build takes a few minutes. The status bar at the bottom right shows the ngspice version, or "ngspice missing" if the app can't find it.

**3. Try a circuit**

Open **Examples > LED, wrong row**, find the mistake, and click **Apply fix**. The lab partner is optional, and everything else works without it.

## What it does

**Spot the mistake.** The rule checker reads the simulated numbers and flags faults on the board. In the picture above, the resistor ends in row 14 but the LED's anode sits in row 15, so no current flows. A ghost marks where the leg should go, and **Apply fix** moves it.

![After Apply fix the LED lights at 14.69 mA and the checks pass](docs/screenshots/03-fix-applied.png)

**Watch it work.** Readouts update on every edit. In the "Transistor switch" example, select SW1 and hold Space: a small base current through R2 switches the LED current through Q1.

![Transistor switch with SW1 held: the LED draws 5.51 mA](docs/screenshots/04-transistor-pressed.png)

**See it change over time.** Circuits with capacitors run continuously, and the scope plots the last 5 seconds. Select a part to probe it, pause, or slow time down to 0.1×.

![LED blinker running, with both capacitor voltages on the scope](docs/screenshots/07-blinker-scope.png)

**Read the schematic.** It is generated from the same circuit and laid out by simulated voltage. Selecting a part in one view selects it in the other.

![Split view with the breadboard above and the generated schematic below](docs/screenshots/05-split-schematic.png)

**Build your own.** Drag parts onto the board, and drag from any empty hole to draw a wire. The parts bin has a battery, jumper wire, resistor, LED, push button, potentiometer, capacitor, diode, NPN transistor, photoresistor and slide switch. Hover over a part to see its legs, default value and shortcut key.

<img src="docs/screenshots/06-parts-tooltip.png" alt="Parts bin tooltip for the potentiometer" width="290">

## Examples

| Working circuits | Broken circuits to debug |
| --- | --- |
| LED + resistor | LED, wrong row |
| Button + LED | LED, reversed |
| Pot dimmer | LED, no resistor |
| Voltage divider | Battery short |
| Two LEDs in parallel | |
| Transistor switch | |
| Night light | |
| Fading LED | |
| LED blinker | |

Circuits are saved as JSON. Open one from the File menu, drop it on the window, or pass it on the command line: `cargo run -- circuits/pot_dimmer.json --split`.

## Setting up the lab partner

Open **Tools > Lab partner settings** and pick a provider:

| Provider | What you need |
| --- | --- |
| Gemini | A free API key from [Google AI Studio](https://aistudio.google.com/apikey) |
| Claude | An API key from the [Claude Console](https://platform.claude.com/keys/api-keys) (pay per use) |
| Local model | [Ollama](https://ollama.com/download) and a model, for example `ollama pull llama3.2`. No key needed. LM Studio and other OpenAI-compatible servers also work if you change the server address. |

Then ask a question, or use a button: **Review**, **Why isn't it working?**, **Explain**, **Ideas**, or **Build one for me**, which proposes a circuit you can load onto the board. Hover over an issue it reports to highlight the parts involved.

Keys you save in the app are kept in the macOS Keychain, Windows Credential Manager or Linux Secret Service, not in circuit or settings files. With Gemini or Claude, your question and a description of the circuit are sent to that provider. With a local model on your computer, they stay there.

## How it works

1. **Editor.** Parts snap onto breadboard holes. Holes a–e and f–j in the same row are connected, plus four power rails, just like a real breadboard.
2. **Simulation.** Every edit rebuilds a SPICE netlist and runs ngspice on a background thread. Zero-volt sources act as ammeters on the parts' legs. Circuits with capacitors run as a live transient simulation.
3. **Rule checks.** The checker reports faults in plain language: an LED in the wrong row, backwards, or without a resistor; a shorted battery; a resistor over its power rating; a transistor base drawing too much current. When it knows which leg to move, it offers **Apply fix**.
4. **Lab partner.** The model gets the circuit, the simulated numbers, the rule findings and the netlist. It replies with a message, issues tied to parts, and ideas to try.

## Development

```sh
cargo test                                  # simulation tests need ngspice, and are skipped without it
cargo clippy --all-targets -- -D warnings
```

Every example in `circuits/` has an `expect` block that the tests check against the simulation, so the examples double as regression tests. CI runs clippy and the tests on Linux, macOS and Windows.

These call a real model, so they only run when asked:

```sh
cargo test gemini_live -- --ignored --nocapture    # needs GEMINI_API_KEY
cargo test claude_live -- --ignored --nocapture    # needs ANTHROPIC_API_KEY

# Asks about every example and writes a report. Provider: gemini, claude or local.
LAB_EVAL_PROVIDER=local LAB_EVAL_MODEL=llama3.2 cargo test lab_partner_eval -- --ignored --nocapture
```

For development, keys and settings can also come from a `.env` file. Copy `.env.example` to start. `.env` is gitignored; never commit API keys.

| Path | What's there |
| --- | --- |
| `src/circuit.rs` | Holes, parts, circuits, value parsing |
| `src/library.rs` | Standard part values, ratings and datasheet limits |
| `src/sim/` | Netlist builder, ngspice runner, rule checks |
| `src/assistant/` | Lab partner: prompt, providers, number check |
| `src/settings.rs` | Provider settings and key storage |
| `src/ui/` | Breadboard editor, schematic, settings window, theme |
| `src/app.rs` | Panels, undo/redo, save/open, background work |
| `circuits/` | Example circuits |

## What's next

- Check the simulation against measurements from real breadboard circuits.
- Checks for every part's datasheet limits.
- Plugins, with the lab partner as the first one.
- More parts, starting with the 555 timer.
