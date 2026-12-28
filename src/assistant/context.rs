//! The board as text: parts, nets, simulated numbers, checker findings and netlist.

use crate::circuit::{Circuit, Kind, fmt_si};
use crate::sim::checks::milliamps;
use crate::sim::{Output, Severity};
use std::fmt::Write;

/// Plain-text snapshot of the circuit and its simulation for the prompt.
pub fn context(circuit: &Circuit, out: &Output) -> String {
    let mut s = String::new();
    let sim = out.sim.as_ref();
    let _ = writeln!(s, "CIRCUIT: {} ({} rows)", circuit.name, circuit.rows);
    if !circuit.description.is_empty() {
        let _ = writeln!(s, "{}", circuit.description);
    }

    if let Some(t) = sim.and_then(|s| s.time) {
        let _ = writeln!(s, "\nSIMULATION: live transient at t = {t:.3} s. Values below are instantaneous.");
    }
    let _ = writeln!(s, "\nPARTS:");
    if circuit.parts.is_empty() {
        let _ = writeln!(s, "(empty board)");
    }
    for p in &circuit.parts {
        let legs: Vec<String> =
            p.legs.iter().zip(p.kind.leg_names()).map(|(h, n)| format!("{n} at {}", h.short())).collect();
        let mut extra = String::new();
        match p.kind {
            Kind::Button => extra = if p.pressed { " [pressed]".into() } else { " [not pressed]".into() },
            Kind::Switch => extra = if p.pressed { " [on]".into() } else { " [off]".into() },
            Kind::Pot => extra = format!(" [wiper at {:.0}% from end A]", p.wiper * 100.0),
            Kind::Capacitor => {
                if let Some((a, b)) = sim.and_then(|s| Some((s.voltage(&p.legs[0])?, s.voltage(&p.legs[1])?))) {
                    extra = format!(" [charged to {:.3} V]", a - b);
                }
            }
            Kind::Ldr => extra = format!(" [light {:.0}%, {}]", p.light * 100.0, fmt_si(p.ldr_ohms(), "Ω")),
            _ => {}
        }
        let current = sim.and_then(|s| s.current(&p.id)).map(|i| format!(", current {:.3} mA", milliamps(i))).unwrap_or_default();
        let _ = writeln!(s, "- {}{extra}: {}{current}", p.describe(), legs.join(", "));
    }

    let _ = writeln!(s, "\nNETS (holes the breadboard connects, with what is plugged in):");
    for (net, legs) in circuit.nets() {
        let who: Vec<String> = legs
            .iter()
            .map(|(id, leg)| {
                let p = circuit.part(id).unwrap();
                format!("{id} {} ({})", p.kind.leg_names()[*leg], p.legs[*leg].short())
            })
            .collect();
        let volts = sim.and_then(|s| s.net_voltage.get(&net)).map(|v| format!(" = {v:.3} V")).unwrap_or_default();
        let _ = writeln!(s, "- {net}{volts}: {}", who.join(", "));
    }

    match (&out.error, &out.checks) {
        (Some(e), _) => {
            let _ = writeln!(s, "\nSIMULATION: could not run: {}", e.lines().next().unwrap_or(""));
        }
        (None, Some(checks)) => {
            let _ = writeln!(s, "\nRULE CHECKER ({}):", if checks.pass { "no faults" } else { "faults found" });
            for f in &checks.findings {
                let tag = match f.severity {
                    Severity::Fault => "FAULT",
                    Severity::Warning => "WARNING",
                    Severity::Info => "INFO",
                    Severity::Ok => "OK",
                };
                let _ = writeln!(s, "- {tag} {}: {} {}", f.part, f.headline, f.detail);
            }
        }
        _ => {}
    }
    if let Some(nl) = &out.netlist {
        let _ = writeln!(s, "\nSPICE NETLIST:\n{}", nl.spice.trim());
    }
    s
}
