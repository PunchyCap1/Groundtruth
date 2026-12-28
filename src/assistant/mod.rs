//! Lab partner: reviews the circuit, answers questions, suggests experiments.
//!
//! - `prompt`: the system prompt and reply schema every provider uses
//! - `context`: the board and its simulation, written out as text for the model
//! - `gemini`, `claude`, `local`: the providers (Gemini and Claude with an API key,
//!   local models through any OpenAI-compatible server such as Ollama or LM Studio)
//!
//! The app talks to a `Provider`, so adding a model vendor means adding one module.

mod claude;
mod context;
mod gemini;
pub mod grounding;
mod http;
pub mod local;
pub mod prompt;

pub use claude::Claude;
pub use context::context;
pub use gemini::Gemini;
pub use local::Local;

use crate::circuit::Circuit;
use anyhow::Result;
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct Reply {
    pub message: String,
    #[serde(default)]
    pub issues: Vec<Issue>,
    #[serde(default)]
    pub ideas: Vec<Idea>,
    /// A circuit the model proposes, in the same JSON shape as `circuits/*.json`.
    /// Checked with `check_proposal` before it can be loaded onto the board.
    #[serde(default)]
    pub circuit: Option<Circuit>,
    /// Who answered ("Claude", "Gemini", "Local model"), filled in by the app, for labels.
    #[serde(skip)]
    pub from: String,
    /// Readings in the reply that the simulator didn't produce (`grounding::check_reply`).
    #[serde(skip)]
    pub ungrounded: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Issue {
    /// "error", "warning" or "tip".
    pub severity: String,
    #[serde(default)]
    pub parts: Vec<String>,
    pub title: String,
    pub explanation: String,
    #[serde(default)]
    pub suggestion: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Idea {
    pub title: String,
    pub description: String,
}

/// One past exchange, kept short: the user's text, and the model's message plus the
/// titles of the issues it raised (so "how do I fix the second one?" works).
#[derive(Clone, Debug)]
pub struct Turn {
    pub user: String,
    pub model: String,
}

impl Turn {
    pub fn new(question: &str, reply: &Reply) -> Self {
        let mut model = reply.message.clone();
        if !reply.issues.is_empty() {
            let titles: Vec<String> = reply.issues.iter().enumerate().map(|(n, i)| format!("{}. {} ({})", n + 1, i.title, i.parts.join(", "))).collect();
            model.push_str(&format!("\n[Issues listed: {}]", titles.join("; ")));
        }
        Self { user: question.to_string(), model }
    }
}

/// A model vendor that can answer the lab partner. Each one turns the shared prompt,
/// history and board snapshot into its own request and parses the reply into `Reply`.
pub trait Provider: Send {
    /// Asks one question. Blocks; the app calls it on a worker thread.
    fn ask(&self, history: &[Turn], context: &str, question: &str) -> Result<Reply>;
    /// Checks that the key works and the model exists, without asking a question.
    fn check(&self) -> Result<()>;
}

/// Parses the model's JSON text into a `Reply`, with the raw text in the error.
pub(crate) fn parse_reply(provider: &str, text: &str) -> Result<Reply> {
    use anyhow::Context as _;
    serde_json::from_str(text).with_context(|| format!("{provider} reply did not match the schema: {text}"))
}

/// Checks a circuit the model (`from`) proposed before it goes on the board: right leg count per
/// part, unique ids, every hole on a 30/45/60-row board and used once. Missing values
/// get the part's default. The result is only a layout; ngspice still supplies every number.
pub fn check_proposal(proposed: &Circuit, from: &str) -> std::result::Result<Circuit, String> {
    if proposed.parts.is_empty() {
        return Err("The proposed circuit has no parts.".into());
    }
    let max_row = proposed.parts.iter().flat_map(|p| p.legs.iter().map(|h| h.row)).max().unwrap_or(1);
    let rows = [30u8, 45, 60].into_iter().find(|r| max_row <= *r).ok_or(format!("A leg is in row {max_row}; the biggest board has 60 rows."))?;
    let mut c = Circuit {
        name: proposed.name.trim().to_string(),
        description: format!("Proposed by {from}. {}", proposed.description.trim()).trim().to_string(),
        rows,
        parts: Vec::new(),
        expect: None,
    };
    if c.name.is_empty() {
        c.name = format!("{from}'s circuit");
    }
    for p in &proposed.parts {
        let want = p.kind.leg_names().len();
        if p.legs.len() != want {
            return Err(format!("{} is a {} with {} legs; it needs {want}.", p.id, p.kind.name().to_lowercase(), p.legs.len()));
        }
        if p.id.trim().is_empty() || c.part(&p.id).is_some() {
            return Err(format!("Part id \"{}\" is empty or used twice.", p.id));
        }
        if let Some(h) = p.legs.iter().find(|h| h.row == 0) {
            return Err(format!("{} has a leg in row 0; rows start at 1 ({}).", p.id, h.short()));
        }
        if !c.fits(&p.legs, None) {
            return Err(format!("{} would share a hole with another leg.", p.id));
        }
        let mut part = p.clone();
        part.value = match p.kind.unit() {
            Some(_) => p.value.filter(|v| v.is_finite() && *v > 0.0).or(p.kind.default_value()),
            None => None,
        };
        part.pressed = false;
        c.parts.push(part);
    }
    // Same rules as opening a file (also catches ids ngspice can't use, like "R 1").
    c.validate().map_err(|e| format!("{e:#}"))?;
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A canned Gemini reply with a proposed circuit loads and simulates without a key.
    #[test]
    fn proposed_circuit_loads_and_simulates() {
        let text = r#"{
          "message": "Here's a red LED with a current-limiting resistor.",
          "issues": [], "ideas": [],
          "circuit": { "name": "Red LED", "description": "5 V, 220 ohm, red LED.", "parts": [
            { "id": "B1", "kind": "battery", "legs": [{"row": 1, "col": "L+"}, {"row": 1, "col": "L-"}], "value": 5 },
            { "id": "W1", "kind": "wire", "legs": [{"row": 5, "col": "L+"}, {"row": 5, "col": "a"}], "color": "red" },
            { "id": "R1", "kind": "resistor", "legs": [{"row": 5, "col": "c"}, {"row": 10, "col": "c"}] },
            { "id": "LED1", "kind": "led", "legs": [{"row": 10, "col": "d"}, {"row": 11, "col": "d"}], "color": "red" },
            { "id": "W2", "kind": "wire", "legs": [{"row": 11, "col": "a"}, {"row": 11, "col": "L-"}], "color": "black" }
          ] }
        }"#;
        let reply: Reply = serde_json::from_str(text).unwrap();
        let c = check_proposal(reply.circuit.as_ref().unwrap(), "Claude").unwrap();
        assert_eq!(c.part("R1").unwrap().value, Some(220.0), "missing value falls back to the default");
        assert!(c.description.starts_with("Proposed by Claude."));

        let ng = crate::sim::ngspice::Ngspice { binary: crate::Config::from_env().ngspice };
        if ng.probe().is_none() {
            return;
        }
        let out = crate::sim::run(&c, &ng);
        assert!(out.checks.unwrap().pass);
        assert!(out.sim.unwrap().current("LED1").unwrap() > 5e-3);
    }

    #[test]
    fn bad_proposals_are_rejected() {
        let parse = |parts: &str| serde_json::from_str::<Circuit>(&format!(r#"{{"name": "x", "parts": {parts}}}"#)).unwrap();
        let shared = parse(r#"[{"id": "R1", "kind": "resistor", "legs": [{"row": 5, "col": "c"}, {"row": 9, "col": "c"}]},
                              {"id": "R2", "kind": "resistor", "legs": [{"row": 9, "col": "c"}, {"row": 12, "col": "c"}]}]"#);
        assert!(check_proposal(&shared, "Gemini").is_err());
        let three_legged_led = parse(r#"[{"id": "LED1", "kind": "led", "legs": [{"row": 1, "col": "a"}, {"row": 2, "col": "a"}, {"row": 3, "col": "a"}]}]"#);
        assert!(check_proposal(&three_legged_led, "Gemini").is_err());
        let off_board = parse(r#"[{"id": "R1", "kind": "resistor", "legs": [{"row": 70, "col": "c"}, {"row": 72, "col": "c"}]}]"#);
        assert!(check_proposal(&off_board, "Gemini").is_err());
        assert!(check_proposal(&parse("[]"), "Gemini").is_err());
    }
}
