//! Owned by WP2 (shapes, geometry and arrange). Written by the scaffold.
//!
//! The shape guide language of ECMA-376 Part 1, 20.1.9.11: a guide is a
//! name and a formula of one operator and up to three arguments, each a
//! number or the name of a guide already worked out. Angles are in
//! 60,000ths of a degree, as everywhere else in DrawingML.

use std::collections::HashMap;

/// Guide values by name.
pub type Env = HashMap<String, f64>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormulaError(pub String);

impl std::fmt::Display for FormulaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// 60,000ths of a degree to radians.
pub fn radians(angle: f64) -> f64 {
    (angle / 60_000.0).to_radians()
}

/// Radians to 60,000ths of a degree.
pub fn angle(radians: f64) -> f64 {
    radians.to_degrees() * 60_000.0
}

/// An argument: a number, or a guide by name.
pub fn value(arg: &str, env: &Env) -> Result<f64, FormulaError> {
    if let Ok(n) = arg.parse::<f64>() {
        return Ok(n);
    }
    env.get(arg).copied().ok_or_else(|| FormulaError(format!("no guide called {arg}")))
}

/// Work out one formula.
pub fn eval(formula: &str, env: &Env) -> Result<f64, FormulaError> {
    let mut parts = formula.split_whitespace();
    let op = parts.next().ok_or_else(|| FormulaError("an empty formula".into()))?;
    let args: Vec<&str> = parts.collect();
    let arity = match op {
        "val" | "abs" | "sqrt" => 1,
        "at2" | "cos" | "sin" | "tan" | "max" | "min" => 2,
        "*/" | "+-" | "+/" | "?:" | "mod" | "pin" | "cat2" | "sat2" => 3,
        _ => return Err(FormulaError(format!("no operator {op}"))),
    };
    if args.len() != arity {
        return Err(FormulaError(format!("{op} takes {arity} arguments, not {}", args.len())));
    }
    let v = args.iter().map(|a| value(a, env)).collect::<Result<Vec<f64>, _>>()?;
    let at = |i: usize| v[i];
    Ok(match op {
        "val" => at(0),
        "abs" => at(0).abs(),
        "sqrt" => at(0).max(0.0).sqrt(),
        "*/" => {
            if at(2) == 0.0 {
                0.0
            } else {
                at(0) * at(1) / at(2)
            }
        }
        "+-" => at(0) + at(1) - at(2),
        "+/" => {
            if at(2) == 0.0 {
                0.0
            } else {
                (at(0) + at(1)) / at(2)
            }
        }
        "?:" => {
            if at(0) > 0.0 {
                at(1)
            } else {
                at(2)
            }
        }
        "at2" => angle(at(1).atan2(at(0))),
        "cos" => at(0) * radians(at(1)).cos(),
        "sin" => at(0) * radians(at(1)).sin(),
        "tan" => at(0) * radians(at(1)).tan(),
        "max" => at(0).max(at(1)),
        "min" => at(0).min(at(1)),
        "mod" => (at(0) * at(0) + at(1) * at(1) + at(2) * at(2)).sqrt(),
        "pin" => {
            if at(1) < at(0) {
                at(0)
            } else if at(1) > at(2) {
                at(2)
            } else {
                at(1)
            }
        }
        "cat2" => at(0) * at(2).atan2(at(1)).cos(),
        "sat2" => at(0) * at(2).atan2(at(1)).sin(),
        _ => unreachable!("the arity match names every operator"),
    })
}

/// The guides every shape starts with, for a shape `w` by `h`.
pub fn builtins(w: f64, h: f64) -> Env {
    let ss = w.min(h);
    let mut env = Env::new();
    let mut put = |name: &str, value: f64| {
        env.insert(name.to_string(), value);
    };
    put("w", w);
    put("h", h);
    put("l", 0.0);
    put("t", 0.0);
    put("r", w);
    put("b", h);
    put("hc", w / 2.0);
    put("vc", h / 2.0);
    put("ss", ss);
    put("ls", w.max(h));
    for d in [2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 32.0] {
        put(&format!("wd{d}"), w / d);
        put(&format!("hd{d}"), h / d);
        put(&format!("ssd{d}"), ss / d);
    }
    put("cd2", 10_800_000.0);
    put("cd4", 5_400_000.0);
    put("cd8", 2_700_000.0);
    put("3cd4", 16_200_000.0);
    put("3cd8", 8_100_000.0);
    put("5cd8", 13_500_000.0);
    put("7cd8", 18_900_000.0);
    env
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn every_operator() {
        let mut env = builtins(400.0, 200.0);
        env.insert("x".into(), -3.0);
        let e = |f: &str| eval(f, &env).unwrap();
        assert_eq!(e("val 7"), 7.0);
        assert_eq!(e("val x"), -3.0);
        assert_eq!(e("abs x"), 3.0);
        assert_eq!(e("sqrt 16"), 4.0);
        assert_eq!(e("*/ w 3 4"), 300.0);
        assert_eq!(e("+- w h 50"), 550.0);
        assert_eq!(e("+/ w h 2"), 300.0);
        assert_eq!(e("?: x 1 2"), 2.0);
        assert_eq!(e("?: w 1 2"), 1.0);
        assert_eq!(e("?: 0 1 2"), 2.0, "zero is not more than zero");
        assert!(close(e("at2 1 1"), 2_700_000.0));
        assert!(close(e("at2 -1 0"), 10_800_000.0));
        assert!(close(e("cos 100 cd4"), 0.0));
        assert!(close(e("cos 100 0"), 100.0));
        assert!(close(e("sin 100 cd4"), 100.0));
        assert!(close(e("tan 100 cd8"), 100.0));
        assert_eq!(e("max w h"), 400.0);
        assert_eq!(e("min w h"), 200.0);
        assert_eq!(e("mod 2 3 6"), 7.0);
        assert_eq!(e("pin 0 x 10"), 0.0);
        assert_eq!(e("pin 0 5 10"), 5.0);
        assert_eq!(e("pin 0 50 10"), 10.0);
        assert!(close(e("cat2 10 3 4"), 6.0));
        assert!(close(e("sat2 10 3 4"), 8.0));
    }

    #[test]
    fn built_in_guides() {
        let env = builtins(400.0, 200.0);
        assert_eq!(env["ss"], 200.0);
        assert_eq!(env["ls"], 400.0);
        assert_eq!(env["wd4"], 100.0);
        assert_eq!(env["hd2"], 100.0);
        assert_eq!(env["ssd8"], 25.0);
        assert_eq!(env["3cd4"], 16_200_000.0);
    }

    #[test]
    fn a_division_by_zero_is_zero_not_infinity() {
        let env = builtins(0.0, 0.0);
        assert_eq!(eval("*/ 5 5 w", &env).unwrap(), 0.0);
        assert_eq!(eval("+/ 5 5 h", &env).unwrap(), 0.0);
    }

    #[test]
    fn mistakes_are_errors() {
        let env = builtins(1.0, 1.0);
        assert!(eval("", &env).is_err());
        assert!(eval("frob 1", &env).is_err());
        assert!(eval("*/ 1 2", &env).is_err());
        assert!(eval("val nothing", &env).is_err());
    }
}
