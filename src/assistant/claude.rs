//! Claude provider (Claude Console API key, Messages API through the official `anthropic` crate).

use super::prompt::{SYSTEM, strict_schema, user_turn};
use super::{Provider, Reply, Turn, parse_reply};
use anthropic::types::beta::messages::{
    BetaCacheControl, BetaContentBlock, BetaEffortLevel, BetaFallbacksParam, BetaJsonOutputFormat, BetaMessageParam, BetaOutputConfig, BetaStopReason, MessageCreateParams,
};
use anyhow::{Context, Result, anyhow, bail};

pub struct Claude {
    pub api_key: String,
    pub model: String,
}

impl Claude {
    fn client(&self) -> Result<anthropic::Client> {
        anthropic::Client::new(self.api_key.clone()).context("setting up the Claude client")
    }

    /// The Messages request: system prompt, history, this turn, and the reply schema as
    /// structured output. If the model declines, the API retries on its default fallback model.
    pub fn params(&self, history: &[Turn], context: &str, question: &str) -> MessageCreateParams {
        let mut messages = Vec::new();
        for t in history {
            messages.push(BetaMessageParam::user(t.user.clone()));
            messages.push(BetaMessageParam::assistant(t.model.clone()));
        }
        messages.push(BetaMessageParam::user(user_turn(context, question)));
        MessageCreateParams::new(self.model.clone(), messages, 16000)
            .system(SYSTEM)
            .output_config(BetaOutputConfig::new().format(BetaJsonOutputFormat::new(strict_schema())).effort(BetaEffortLevel::Medium))
            // Cache the stable prefix (system prompt, earlier turns) so follow-ups cost less.
            .cache_control(BetaCacheControl::ephemeral())
            .add_beta("server-side-fallback-2026-07-01")
            .fallbacks(BetaFallbacksParam::Default)
    }
}

/// The SDK is async; the app calls providers from a worker thread, so each call gets a small runtime.
fn block_on<F: std::future::Future>(f: F) -> Result<F::Output> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().context("starting the network runtime")?;
    Ok(rt.block_on(f))
}

impl Provider for Claude {
    fn ask(&self, history: &[Turn], context: &str, question: &str) -> Result<Reply> {
        let client = self.client()?;
        let params = self.params(history, context, question);
        let message = block_on(async { client.beta().messages().create(params).await })?.map_err(|e| anyhow!("Claude: {e}"))?;
        match message.stop_reason {
            Some(BetaStopReason::Refusal) => bail!("Claude declined to answer this one. Try rewording the question."),
            Some(BetaStopReason::MaxTokens) => bail!("Claude's answer was cut off. Try a narrower question."),
            _ => {}
        }
        // With a fallback, the last text block is the answer that counts.
        let text = message
            .content
            .iter()
            .rev()
            .find_map(|b| match b {
                BetaContentBlock::Text(t) => Some(t.text.clone()),
                _ => None,
            })
            .ok_or_else(|| anyhow!("Claude's reply had no text"))?;
        parse_reply("Claude", &text)
    }

    fn check(&self) -> Result<()> {
        let client = self.client()?;
        let model = self.model.clone();
        block_on(async { client.models().retrieve(model).await })?.map_err(|e| anyhow!("Claude: {e}"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_has_system_prompt_history_and_strict_schema() {
        let claude = Claude { api_key: "test".into(), model: "claude-opus-5-5".into() };
        let history = [Turn { user: "hi".into(), model: "hello".into() }];
        let body = serde_json::to_value(claude.params(&history, "CIRCUIT: x", "why?")).unwrap();
        assert_eq!(body["model"], "claude-opus-5-5");
        assert_eq!(body["system"], SYSTEM);
        assert_eq!(body["messages"].as_array().unwrap().len(), 3);
        assert_eq!(body["messages"][1]["role"], "assistant");
        assert_eq!(body["output_config"]["format"]["type"], "json_schema");
        assert_eq!(body["output_config"]["format"]["schema"]["additionalProperties"], false);
        assert!(body.get("temperature").is_none(), "current Claude models reject temperature");
    }

    /// Live call. `ANTHROPIC_API_KEY=... cargo test claude_live -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn claude_live() {
        let _ = dotenvy::dotenv();
        let api_key = std::env::var("ANTHROPIC_API_KEY").expect("ANTHROPIC_API_KEY not set");
        let model = std::env::var("CLAUDE_MODEL").unwrap_or("claude-opus-5-5".into());
        let circuit = crate::circuit::examples().into_iter().find(|c| c.name == "LED, wrong row").unwrap();
        let out = crate::sim::run(&circuit, &crate::sim::ngspice::Ngspice { binary: crate::Config::from_env().ngspice });
        let claude = Claude { api_key, model: model.clone() };
        claude.check().unwrap();
        let reply = claude.ask(&[], &super::super::context(&circuit, &out), "Review my circuit. Why isn't my LED lighting up?").unwrap();
        println!("model: {model}\n{reply:#?}");
        assert!(!reply.message.is_empty());
    }
}
