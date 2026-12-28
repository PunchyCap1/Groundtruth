//! Lab-partner evaluation: asks a provider about every example circuit with the same
//! context the app sends, then flags weak answers and any number the model states that
//! the simulator didn't give. Writes `lab_partner_report_<provider>_<model>.md` in the project folder.
//!
//! Run:  cargo test lab_partner_eval -- --ignored --nocapture
//! Provider:  LAB_EVAL_PROVIDER=gemini (default), claude or local. Model: LAB_EVAL_MODEL
//! (defaults to the provider's first model; required for local). Local server: LAB_EVAL_URL.
//! Keys come from .env (GEMINI_API_KEY, ANTHROPIC_API_KEY, LOCAL_MODEL_API_KEY) or the keychain.
//! More questions per circuit:  $env:LAB_EVAL_ALL=1 (3 questions instead of 1).
//! Only some circuits:  $env:LAB_EVAL_ONLY="Pot dimmer;LED blinker" (names as in the Examples menu, separated by ;).
//! Spacing between calls:  $env:LAB_EVAL_DELAY_SECS=13 (the default; the free tier allows 5 calls a minute).
//! Stops early after two quota errors in a row, so it never burns the demo's quota.

use crate::assistant::grounding::{quantities, ungrounded};
use crate::assistant::{Claude, Gemini, Local, Provider, Reply, context};
use crate::settings::{self, ProviderKind};
use crate::circuit::{Circuit, examples};
use crate::sim::{self, Output, ngspice::Ngspice};
use std::fmt::Write;

/// Simulates the way the app does: one DC pass, or 1 s of transient in 50 ms chunks.
fn simulate(c: &Circuit, ng: &Ngspice) -> Output {
    if !sim::is_dynamic(c) {
        return sim::run(c, ng);
    }
    let mut state = sim::TranState::default();
    let mut last = Output::default();
    for _ in 0..20 {
        let (out, next) = sim::run_tran(c, ng, &state, 0.05);
        if out.error.is_some() {
            return out;
        }
        state = next;
        last = out;
    }
    last
}

/// Things a reviewer should look at, beyond ungrounded numbers.
fn weak_signs(c: &Circuit, out: &Output, r: &Reply) -> Vec<String> {
    let mut flags = Vec::new();
    let words = r.message.split_whitespace().count();
    if words > 120 {
        flags.push(format!("long: {words} words in the message (aim for under 120)"));
    }
    if r.message.contains("**") || r.message.contains('#') || r.message.lines().any(|l| l.trim_start().starts_with("- ") || l.trim_start().starts_with("* ")) {
        flags.push("markdown in the message (the panel shows it as raw symbols)".into());
    }
    let faults: Vec<&str> = out
        .checks
        .iter()
        .flat_map(|k| k.findings.iter())
        .filter(|f| f.severity == sim::Severity::Fault)
        .map(|f| f.part.as_str())
        .collect();
    if !faults.is_empty() && r.issues.is_empty() {
        flags.push(format!("missed the fault: the checker flags {} but the reply lists no issues", faults.join(", ")));
    }
    for f in &faults {
        if !r.issues.iter().any(|i| i.parts.iter().any(|p| p == f)) && !r.issues.is_empty() {
            flags.push(format!("no issue mentions faulted part {f}"));
        }
    }
    if faults.is_empty() && r.issues.iter().any(|i| i.severity == "error") {
        flags.push("reports an error on a circuit the checker passes".into());
    }
    for i in &r.issues {
        for p in &i.parts {
            if c.part(p).is_none() {
                flags.push(format!("issue names part {p:?}, which isn't in the circuit"));
            }
        }
    }
    if out.error.is_some() && !r.message.to_lowercase().contains("simulat") {
        flags.push("simulation failed, but the reply doesn't say the numbers are missing".into());
    }
    flags
}

/// Live calls to Gemini: run on purpose, not with every `cargo test`.
#[test]
#[ignore]
fn lab_partner_eval() {
    let config = crate::Config::from_env();
    let kind = match std::env::var("LAB_EVAL_PROVIDER").unwrap_or_default().to_lowercase().as_str() {
        "" | "gemini" => ProviderKind::Gemini,
        "claude" => ProviderKind::Claude,
        "local" => ProviderKind::Local,
        other => panic!("LAB_EVAL_PROVIDER={other}: use gemini, claude or local"),
    };
    let model = std::env::var("LAB_EVAL_MODEL").ok().or_else(|| kind.models().first().map(|m| m.to_string())).expect("set LAB_EVAL_MODEL to a model your local server has");
    let key = settings::resolve_key(settings::load_key(kind).ok().flatten(), std::env::var(kind.env_var()).ok()).map(|(k, _)| k);
    let need_key = || key.clone().unwrap_or_else(|| panic!("no {} key: set {} in .env or save one in the app", kind.name(), kind.env_var()));
    let provider: Box<dyn Provider> = match kind {
        ProviderKind::Gemini => Box::new(Gemini { api_key: need_key(), model: model.clone() }),
        ProviderKind::Claude => Box::new(Claude { api_key: need_key(), model: model.clone() }),
        ProviderKind::Local => Box::new(Local { url: std::env::var("LAB_EVAL_URL").unwrap_or(crate::assistant::local::DEFAULT_URL.into()), api_key: key.clone(), model: model.clone() }),
    };
    let ng = Ngspice { binary: config.ngspice.clone() };
    assert!(ng.probe().is_some(), "ngspice not found; check NGSPICE_PATH in .env");

    let mut questions = vec![("Review my circuit", "Review my circuit. What's wrong, what's risky, and what could be better?")];
    if std::env::var("LAB_EVAL_ALL").is_ok() {
        questions.push(("Why isn't it working?", "Why isn't my circuit doing what I expect? Walk me through it."));
        questions.push(("Explain it", "Explain how this circuit works, step by step, following the current."));
    }

    let only: Vec<String> = std::env::var("LAB_EVAL_ONLY")
        .map(|s| s.split(';').map(|n| n.trim().to_lowercase()).filter(|n| !n.is_empty()).collect())
        .unwrap_or_default();
    let delay = std::env::var("LAB_EVAL_DELAY_SECS").ok().and_then(|s| s.parse::<u64>().ok()).unwrap_or(13);
    let file = format!("lab_partner_report_{}_{}.md", kind.name().to_lowercase().replace(' ', "_"), model.replace([':', '/'], "-"));
    let mut quota_errors = 0;

    let mut report = format!("# Lab partner report\n\nProvider: {}\n\nModel: {model}\n\nMark each answer GOOD or WEAK and write what was wrong.\n", kind.name());
    let (mut asked, mut flagged, mut number_flags) = (0, 0, 0);
    'circuits: for c in examples() {
        if !only.is_empty() && !only.contains(&c.name.to_lowercase()) {
            continue;
        }
        let out = simulate(&c, &ng);
        let ctx = context(&c, &out);
        let known = quantities(&ctx);
        let verdict = match (&out.error, &out.checks) {
            (Some(_), _) => "NOT SIMULATED",
            (None, Some(k)) if k.pass => "PASS",
            _ => "FAULT",
        };
        for (label, q) in &questions {
            if asked > 0 {
                std::thread::sleep(std::time::Duration::from_secs(delay));
            }
            asked += 1;
            let _ = write!(report, "\n---\n\n## {} · {label}\n\nSimulator: **{verdict}**\n\n", c.name);
            match provider.ask(&[], &ctx, q) {
                Err(e) => {
                    flagged += 1;
                    quota_errors = if format!("{e:#}").contains("429") { quota_errors + 1 } else { 0 };
                    let _ = writeln!(report, "**ERROR:** {e:#}\n");
                    println!("{:<24} {label:<22} ERROR {}", c.name, format!("{e:#}").lines().next().unwrap_or(""));
                    if quota_errors >= 2 {
                        let _ = writeln!(report, "**Stopped early:** two quota errors in a row. Wait, or switch LAB_EVAL_MODEL, then rerun the rest with LAB_EVAL_ONLY.\n");
                        println!("Stopped early: out of quota for {model}. Rerun the rest later with LAB_EVAL_ONLY.");
                        break 'circuits;
                    }
                }
                Ok(r) => {
                    quota_errors = 0;
                    let mut flags = weak_signs(&c, &out, &r);
                    let bad = ungrounded(&format!("{} {}", r.message, r.issues.iter().map(|i| format!("{} {}", i.explanation, i.suggestion)).collect::<Vec<_>>().join(" ")), &known);
                    if !bad.is_empty() {
                        number_flags += 1;
                        flags.insert(0, format!("numbers not in the simulator output: {} (fine only if clearly a suggestion, like a resistor to try)", bad.join(", ")));
                    }
                    if !flags.is_empty() {
                        flagged += 1;
                    }
                    let _ = writeln!(report, "{}\n", r.message);
                    for i in &r.issues {
                        let _ = writeln!(report, "- **{}** [{}] {}: {} → {}", i.severity.to_uppercase(), i.parts.join(", "), i.title, i.explanation, i.suggestion);
                    }
                    if r.circuit.is_some() {
                        let _ = writeln!(report, "- (proposed a circuit)");
                    }
                    let _ = writeln!(report, "\n**Flags:** {}\n\n**Your verdict:** GOOD / WEAK: ", if flags.is_empty() { "none".into() } else { flags.join("; ") });
                    println!("{:<24} {label:<22} {}", c.name, if flags.is_empty() { "ok".into() } else { flags.join(" | ") });
                }
            }
        }
    }
    let _ = write!(report, "\n---\n\n**Totals:** {asked} answers, {flagged} flagged, {number_flags} with numbers not in the simulator output.\n");
    std::fs::write(&file, &report).unwrap_or_else(|e| panic!("writing {file}: {e}"));
    println!("\n{asked} answers, {flagged} flagged, {number_flags} with ungrounded numbers. Full report: {file}");
}
