//! Gemini provider (Google AI Studio API key, `generateContent`).

use super::prompt::{REPLY_SCHEMA, SYSTEM, user_turn};
use super::{Provider, Reply, Turn, http, parse_reply};
use anyhow::{Result, anyhow};
use serde_json::{Value, json};

pub struct Gemini {
    pub api_key: String,
    pub model: String,
}

impl Gemini {
    /// The `generateContent` request body: system prompt, history, then this turn.
    pub fn body(history: &[Turn], context: &str, question: &str) -> Result<Value> {
        let mut contents = Vec::new();
        for t in history {
            contents.push(json!({ "role": "user", "parts": [{ "text": t.user }] }));
            contents.push(json!({ "role": "model", "parts": [{ "text": t.model }] }));
        }
        contents.push(json!({ "role": "user", "parts": [{ "text": user_turn(context, question) }] }));
        Ok(json!({
            "systemInstruction": { "parts": [{ "text": SYSTEM }] },
            "contents": contents,
            "generationConfig": {
                "responseMimeType": "application/json",
                "responseSchema": serde_json::from_str::<Value>(REPLY_SCHEMA)?,
                "temperature": 0.4,
            }
        }))
    }

    /// Pulls the reply text out of a `generateContent` response and parses it.
    pub fn parse(response: &Value) -> Result<Reply> {
        let text = response["candidates"][0]["content"]["parts"][0]["text"]
            .as_str()
            .ok_or_else(|| anyhow!("Gemini response had no text part: {response}"))?;
        parse_reply("Gemini", text)
    }
}

impl Provider for Gemini {
    fn ask(&self, history: &[Turn], context: &str, question: &str) -> Result<Reply> {
        let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent", self.model);
        let body = Self::body(history, context, question)?;
        let response = http::post_json("Gemini", &url, &[("x-goog-api-key", &self.api_key)], &body, |r| r["error"]["message"].as_str())?;
        Self::parse(&response)
    }

    fn check(&self) -> Result<()> {
        let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{}", self.model);
        http::get_json("Gemini", &url, &[("x-goog-api-key", &self.api_key)], |r| r["error"]["message"].as_str())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_has_system_prompt_history_and_schema() {
        let history = [Turn { user: "hi".into(), model: "hello".into() }];
        let body = Gemini::body(&history, "CIRCUIT: x", "why?").unwrap();
        assert_eq!(body["systemInstruction"]["parts"][0]["text"], SYSTEM);
        let contents = body["contents"].as_array().unwrap();
        assert_eq!(contents.len(), 3);
        assert_eq!(contents[1]["role"], "model");
        assert_eq!(contents[2]["parts"][0]["text"], "<board>\nCIRCUIT: x\n</board>\n\nwhy?");
        assert_eq!(body["generationConfig"]["responseSchema"]["required"][0], "message");
    }

    /// A recorded `generateContent` response parses into issue cards with no network.
    #[test]
    fn parses_recorded_response() {
        let response = json!({ "candidates": [{ "content": { "role": "model", "parts": [{ "text":
            r#"{"message": "R1 and the LED are in different rows.", "issues": [{"severity": "error", "parts": ["R1", "LED1"],
                "title": "Row gap", "explanation": "Rows 10 and 11 aren't connected.", "suggestion": "Move the LED anode to row 10."}], "ideas": []}"#
        }] } }] });
        let reply = Gemini::parse(&response).unwrap();
        assert_eq!(reply.issues[0].parts, ["R1", "LED1"]);
        assert!(reply.circuit.is_none());
    }

    #[test]
    fn reports_missing_or_malformed_text() {
        assert!(Gemini::parse(&json!({ "candidates": [] })).unwrap_err().to_string().contains("no text part"));
        let bad = json!({ "candidates": [{ "content": { "parts": [{ "text": "{\"msg\": 1}" }] } }] });
        assert!(Gemini::parse(&bad).unwrap_err().to_string().contains("did not match the schema"));
    }

    /// Live call. `cargo test gemini_live -- --ignored --nocapture` (set GEMINI_MODEL to try another model)
    #[test]
    #[ignore]
    fn gemini_live() {
        let _ = dotenvy::dotenv();
        let api_key = std::env::var("GEMINI_API_KEY").expect("GEMINI_API_KEY not set");
        let model = std::env::var("GEMINI_MODEL").unwrap_or(crate::GEMINI_MODELS[0].into());
        let circuit = crate::circuit::examples().into_iter().find(|c| c.name == "LED, wrong row").unwrap();
        let out = crate::sim::run(&circuit, &crate::sim::ngspice::Ngspice { binary: crate::Config::from_env().ngspice });
        let reply = Gemini { api_key, model: model.clone() }
            .ask(&[], &super::super::context(&circuit, &out), "Review my circuit. Why isn't my LED lighting up?")
            .unwrap();
        println!("model: {model}\n{reply:#?}");
        assert!(!reply.message.is_empty());
    }
}
