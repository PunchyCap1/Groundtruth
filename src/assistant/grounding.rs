//! Checks the core rule in code: every reading the model states (volts, amps, watts) must
//! match a number the simulator produced. Part values in ohms and farads are left out,
//! because suggesting a resistor or capacitor to try is allowed.

use super::Reply;

/// A physical quantity found in text: value in base units (V, A, Ω, W, F) and its kind.
#[derive(Clone, Debug, PartialEq)]
pub struct Quantity {
    pub value: f64,
    pub kind: char,
    pub text: String,
}

fn prefix(p: &str) -> Option<f64> {
    Some(match p {
        "" => 1.0,
        "m" => 1e-3,
        "µ" | "u" => 1e-6,
        "n" => 1e-9,
        "p" => 1e-12,
        "k" | "K" => 1e3,
        "M" => 1e6,
        _ => return None,
    })
}

/// Unit word or symbol -> (scale, kind). Kinds: V volts, A amps, R ohms, W watts, F farads.
fn unit(token: &str) -> Option<(f64, char)> {
    let words: &[(&str, f64, char)] = &[
        ("volt", 1.0, 'V'), ("volts", 1.0, 'V'), ("millivolts", 1e-3, 'V'),
        ("amp", 1.0, 'A'), ("amps", 1.0, 'A'), ("milliamp", 1e-3, 'A'), ("milliamps", 1e-3, 'A'),
        ("ohm", 1.0, 'R'), ("ohms", 1.0, 'R'), ("kilohm", 1e3, 'R'), ("kilohms", 1e3, 'R'),
        ("watt", 1.0, 'W'), ("watts", 1.0, 'W'), ("milliwatts", 1e-3, 'W'),
    ];
    let lower = token.to_lowercase();
    if let Some((_, s, k)) = words.iter().find(|(w, _, _)| *w == lower) {
        return Some((*s, *k));
    }
    for (sym, kind) in [("ohms", 'R'), ("ohm", 'R'), ("Ω", 'R'), ("V", 'V'), ("A", 'A'), ("W", 'W'), ("F", 'F')] {
        if let Some(p) = token.strip_suffix(sym)
            && let Some(scale) = prefix(p)
        {
            return Some((scale, kind));
        }
    }
    None
}

/// Every "number + unit" in `text`, like "14.7 mA", "1.77V", "4.7 kΩ" or "220 ohms".
/// Numbers glued to letters (R1, LED2, row c14) are skipped.
pub fn quantities(text: &str) -> Vec<Quantity> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let starts = chars[i].is_ascii_digit() && (i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '.' || chars[i - 1] == '_'));
        if !starts {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && (chars[i].is_ascii_digit() || (chars[i] == '.' && chars.get(i + 1).is_some_and(|c| c.is_ascii_digit()))) {
            i += 1;
        }
        let number: String = chars[start..i].iter().collect();
        let mut j = i;
        if j < chars.len() && chars[j] == ' ' {
            j += 1;
        }
        let u_start = j;
        while j < chars.len() && (chars[j].is_alphabetic() || chars[j] == 'Ω' || chars[j] == 'µ') {
            j += 1;
        }
        let token: String = chars[u_start..j].iter().collect();
        if let (Ok(v), Some((scale, kind))) = (number.parse::<f64>(), unit(&token)) {
            out.push(Quantity { value: v * scale, kind, text: format!("{number} {token}") });
            i = j;
        }
    }
    out
}

/// Quantities in `reply` that match nothing in `ctx` (same kind, within 3%, or rounding near zero).
pub fn ungrounded(reply: &str, ctx: &[Quantity]) -> Vec<String> {
    let near = |a: f64, b: f64, kind: char| {
        let floor = match kind {
            'V' => 0.015,
            'A' => 2e-5,
            _ => 1e-12,
        };
        (a.abs() - b.abs()).abs() <= (0.03 * b.abs()).max(floor)
    };
    let mut bad: Vec<String> = quantities(reply)
        .into_iter()
        .filter(|q| !ctx.iter().any(|c| c.kind == q.kind && near(q.value, c.value, q.kind)))
        .map(|q| q.text)
        .collect();
    bad.dedup();
    bad
}

/// The readings in a reply (message, issues, ideas) that the board snapshot `context` doesn't contain.
pub fn check_reply(reply: &Reply, context: &str) -> Vec<String> {
    let known = quantities(context);
    let mut text = reply.message.clone();
    for i in &reply.issues {
        text.push_str(&format!(" {} {}", i.explanation, i.suggestion));
    }
    for i in &reply.ideas {
        text.push_str(&format!(" {}", i.description));
    }
    ungrounded(&text, &known)
        .into_iter()
        .filter(|t| quantities(t).first().is_some_and(|q| matches!(q.kind, 'V' | 'A' | 'W')))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_quantities_and_skips_part_names() {
        let q = quantities("LED1 draws 14.7 mA at 1.77V, R1 is 4.7 kΩ in row c14; try 330 ohms or 2 milliamps.");
        let got: Vec<(char, String)> = q.iter().map(|q| (q.kind, q.text.clone())).collect();
        assert_eq!(
            got,
            vec![('A', "14.7 mA".into()), ('V', "1.77 V".into()), ('R', "4.7 kΩ".into()), ('R', "330 ohms".into()), ('A', "2 milliamps".into())]
        );
        assert!((q[0].value - 0.0147).abs() < 1e-12 && (q[2].value - 4700.0).abs() < 1e-9);
    }

    #[test]
    fn flags_only_numbers_the_simulator_did_not_give() {
        let ctx = quantities("- LED1 · led (red): current 14.700 mA\n- r5L = 3.234 V\n- R1 · resistor 220 Ω\n- B1 · battery 5 V");
        let bad = ungrounded("Your LED gets 14.7 mA and 3.23 V; the 220 Ω resistor is fine, but 25 mA would burn it at 9 V.", &ctx);
        assert_eq!(bad, vec!["25 mA".to_string(), "9 V".to_string()]);
    }

    #[test]
    fn check_reply_flags_readings_but_not_part_values() {
        let reply: Reply = serde_json::from_str(r#"{"message": "LED1 gets 14.7 mA. Try 330 ohms; that would give about 9 mA.", "issues": [], "ideas": []}"#).unwrap();
        assert_eq!(check_reply(&reply, "- LED1: current 14.700 mA\n- R1 · resistor 220 Ω"), vec!["9 mA".to_string()]);
    }
}
