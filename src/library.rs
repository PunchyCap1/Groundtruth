//! The part library: values you can actually buy, and what each part can take.
//!
//! These are catalog numbers, not readings. Limits are for one common part of each kind
//! (named in [`Limits::model`]) at 25 °C ambient unless noted; other makes differ.

use crate::circuit::{Kind, Part, fmt_si};

/// Preferred numbers per decade (IEC 60063), as two-digit mantissas.
const E6: [u32; 6] = [10, 15, 22, 33, 47, 68];
const E24: [u32; 24] = [10, 11, 12, 13, 15, 16, 18, 20, 22, 24, 27, 30, 33, 36, 39, 43, 47, 51, 56, 62, 68, 75, 82, 91];

/// Bourns 3362 trimmer values. Pots don't follow an E-series.
const POT_OHMS: [f64; 19] =
    [10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1e3, 2e3, 5e3, 10e3, 20e3, 25e3, 50e3, 100e3, 200e3, 250e3, 500e3, 1e6, 2e6];

/// Every value of `series` from 1×10^`lo` up to and including 1×10^`hi`.
fn decades(series: &[u32], lo: i32, hi: i32) -> Vec<f64> {
    // Parsing "47e2" gives the same f64 as typing 4.7k, which 47.0 * 1e2 doesn't always.
    let value = |m: u32, e: i32| format!("{m}e{}", e - 1).parse::<f64>().expect("a valid number");
    let mut all: Vec<f64> = (lo..hi).flat_map(|e| series.iter().map(move |m| value(*m, e))).collect();
    all.push(value(10, hi));
    all
}

/// Values this kind is sold in, ascending. Empty if any value is fine (batteries) or it has none.
pub fn standard_values(kind: Kind) -> Vec<f64> {
    match kind {
        Kind::Resistor => decades(&E24, 0, 7),
        Kind::Capacitor => decades(&E6, -11, -2),
        Kind::Pot => POT_OHMS.to_vec(),
        _ => Vec::new(),
    }
}

/// Name of the value series, for labels.
pub fn series_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Resistor => "E24",
        Kind::Capacitor => "E6",
        _ => "standard",
    }
}

/// A short list of the values found in most starter kits.
pub fn common_values(kind: Kind) -> &'static [f64] {
    match kind {
        Kind::Battery => &[1.5, 3.0, 3.3, 5.0, 9.0, 12.0],
        Kind::Resistor => &[10.0, 100.0, 220.0, 330.0, 470.0, 1e3, 2.2e3, 4.7e3, 10e3, 47e3, 100e3, 1e6],
        Kind::Pot => &[1e3, 10e3, 100e3],
        Kind::Capacitor => &[100e-12, 10e-9, 100e-9, 1e-6, 10e-6, 100e-6],
        _ => &[],
    }
}

/// Equal apart from floating-point rounding.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * b.abs()
}

pub fn is_standard(kind: Kind, v: f64) -> bool {
    let all = standard_values(kind);
    all.is_empty() || all.iter().any(|s| same(v, *s))
}

/// The closest standard value by ratio, so 700 Ω is judged like 7 kΩ.
pub fn nearest_standard(kind: Kind, v: f64) -> Option<f64> {
    let off = |s: f64| (s / v).ln().abs();
    standard_values(kind).into_iter().min_by(|a, b| off(*a).total_cmp(&off(*b)))
}

/// The next standard value above `v`.
pub fn step_up(kind: Kind, v: f64) -> Option<f64> {
    standard_values(kind).into_iter().find(|s| *s > v && !same(v, *s))
}

/// The next standard value below `v`.
pub fn step_down(kind: Kind, v: f64) -> Option<f64> {
    standard_values(kind).into_iter().rev().find(|s| *s < v && !same(v, *s))
}

/// Ratings the user can choose between: watts for resistors, volts for capacitors.
pub fn rating_choices(kind: Kind) -> &'static [f64] {
    match kind {
        Kind::Resistor => &[0.125, 0.25, 0.5, 1.0, 2.0],
        Kind::Capacitor => &[6.3, 10.0, 16.0, 25.0, 50.0, 100.0],
        _ => &[],
    }
}

pub fn rating_unit(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::Resistor => Some("W"),
        Kind::Capacitor => Some("V"),
        _ => None,
    }
}

/// The part's chosen rating, or what a starter kit would contain if none was chosen:
/// 1/4 W resistors, 50 V ceramic capacitors, 25 V electrolytics (1 µF and up).
pub fn rating(part: &Part) -> Option<f64> {
    match part.kind {
        Kind::Resistor => Some(part.rating.unwrap_or(0.25)),
        Kind::Capacitor => Some(part.rating.unwrap_or(if part.value.unwrap_or(1e-6) < 1e-6 { 50.0 } else { 25.0 })),
        _ => None,
    }
}

/// "1/4 W", "2 W", "6.3 V": ratings the way they are printed on the bag.
pub fn fmt_rating(kind: Kind, v: f64) -> String {
    match (kind, v) {
        (Kind::Resistor, 0.125) => "1/8 W".into(),
        (Kind::Resistor, 0.25) => "1/4 W".into(),
        (Kind::Resistor, 0.5) => "1/2 W".into(),
        _ => fmt_si(v, rating_unit(kind).unwrap_or("")),
    }
}

/// One datasheet maximum.
pub struct Limit {
    pub name: &'static str,
    pub max: f64,
    pub unit: &'static str,
}

/// Datasheet maximums for a kind of part whose rating isn't chosen by the user.
pub struct Limits {
    /// The real part these numbers belong to.
    pub model: &'static str,
    pub limits: &'static [Limit],
}

const fn limit(name: &'static str, max: f64, unit: &'static str) -> Limit {
    Limit { name, max, unit }
}

pub fn limits(kind: Kind) -> Option<Limits> {
    let (model, limits): (_, &'static [Limit]) = match kind {
        // Kingbright WP7113 family: 25 or 30 mA depending on color; the lower one is used for all.
        Kind::Led => ("5 mm LED", &const { [limit("Forward current", 25e-3, "A"), limit("Reverse voltage", 5.0, "V")] }),
        // Vishay document 81857.
        Kind::Diode => ("1N4148", &const { [limit("Forward current", 300e-3, "A"), limit("Reverse voltage", 75.0, "V")] }),
        // onsemi 2N3903/D, TO-92 package.
        Kind::Npn => (
            "2N3904",
            &const {
                [
                    limit("Collector current", 200e-3, "A"),
                    limit("Collector–emitter", 40.0, "V"),
                    limit("Emitter–base", 6.0, "V"),
                    limit("Power", 625e-3, "W"),
                ]
            },
        ),
        // Bourns 3362; the power rating holds up to 70 °C.
        Kind::Pot => ("Bourns 3362", &const { [limit("Power", 0.5, "W"), limit("Voltage", 300.0, "V")] }),
        // GL55 series.
        Kind::Ldr => ("GL5528", &const { [limit("Power", 100e-3, "W"), limit("Voltage", 150.0, "V")] }),
        Kind::Button => ("Omron B3F", &const { [limit("Current", 50e-3, "A"), limit("Voltage", 24.0, "V")] }),
        Kind::Switch => ("E-Switch EG1218", &const { [limit("Current", 200e-3, "A"), limit("Voltage", 30.0, "V")] }),
        Kind::Battery | Kind::Wire | Kind::Resistor | Kind::Capacitor => return None,
    };
    Some(Limits { model, limits })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit::{Circuit, Col, Hole, examples, parse_si};

    #[test]
    fn standard_values_are_sorted_and_match_typed_ones() {
        for kind in Kind::ALL {
            let all = standard_values(kind);
            assert!(all.windows(2).all(|w| w[0] < w[1]), "{kind:?}: {all:?}");
        }
        let r = standard_values(Kind::Resistor);
        assert_eq!((r.first(), r.last(), r.len()), (Some(&1.0), Some(&10e6), 24 * 7 + 1));
        assert!(r.contains(&parse_si("4k7").unwrap()) && r.contains(&parse_si("5.1").unwrap()));
        let c = standard_values(Kind::Capacitor);
        assert_eq!((c.first(), c.last()), (Some(&10e-12), Some(&10e-3)));
        assert!(c.contains(&parse_si("2200u").unwrap()));
    }

    #[test]
    fn nearest_and_steps() {
        use Kind::{Battery, Capacitor, Resistor};
        assert!(is_standard(Resistor, 4700.0) && !is_standard(Resistor, 500.0));
        assert!(is_standard(Battery, 4.2), "any battery voltage is allowed");
        assert_eq!(nearest_standard(Resistor, 500.0), Some(510.0));
        assert_eq!(nearest_standard(Resistor, 1e9), Some(10e6));
        assert_eq!(nearest_standard(Capacitor, 5e-6), Some(4.7e-6));
        assert_eq!(nearest_standard(Battery, 5.0), None);
        assert_eq!((step_down(Resistor, 220.0), step_up(Resistor, 220.0)), (Some(200.0), Some(240.0)));
        assert_eq!((step_down(Resistor, 500.0), step_up(Resistor, 500.0)), (Some(470.0), Some(510.0)));
        assert_eq!((step_down(Resistor, 1.0), step_up(Resistor, 10e6)), (None, None));
    }

    #[test]
    fn presets_defaults_and_examples_use_standard_values() {
        for kind in Kind::ALL {
            for v in common_values(kind).iter().copied().chain(kind.default_value()) {
                assert!(is_standard(kind, v), "{kind:?} {v}");
            }
        }
        for c in examples() {
            for p in &c.parts {
                assert!(p.value.is_none_or(|v| is_standard(p.kind, v)), "{}: {}", c.name, p.describe());
            }
        }
    }

    #[test]
    fn rating_defaults_and_old_files() {
        let mut c = Circuit::default();
        let r = c.add(Kind::Resistor, Hole { row: 1, col: Col::A }).unwrap();
        let cap = c.add(Kind::Capacitor, Hole { row: 10, col: Col::A }).unwrap();
        assert_eq!((rating(c.part(&r).unwrap()), rating(c.part(&cap).unwrap())), (Some(0.25), Some(25.0)));
        c.part_mut(&cap).unwrap().value = Some(100e-9);
        assert_eq!(rating(c.part(&cap).unwrap()), Some(50.0));

        // Unchosen ratings stay out of the file; chosen ones survive a round trip.
        assert!(!serde_json::to_string(&c).unwrap().contains("rating"));
        c.part_mut(&r).unwrap().rating = Some(1.0);
        let back: Circuit = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back, c);
        assert_eq!(back.part(&r).unwrap().describe(), "R1 · resistor 220 Ω, rated 1 W");
        c.part_mut(&r).unwrap().rating = Some(0.0);
        assert!(c.validate().is_err());
    }

    #[test]
    fn ratings_read_like_the_bag() {
        assert_eq!(fmt_rating(Kind::Resistor, 0.25), "1/4 W");
        assert_eq!(fmt_rating(Kind::Resistor, 2.0), "2 W");
        assert_eq!(fmt_rating(Kind::Capacitor, 6.3), "6.3 V");
    }
}
