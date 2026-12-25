//! Breakpoints of number abbreviations. The documentation names the checks
//! (`Enum.AbbreviationDataError`) but not their limits, so the limits here are INFERRED from
//! the breakpoints that widespread addons use in 12.x without an error.
use rilua::{LuaResult, runtime_error};

#[derive(Clone, Debug)]
pub(super) struct Breakpoint {
    pub threshold: f64,
    pub abbreviation: String,
    pub significand: f64,
    pub fraction: f64,
    pub global: bool,
    pub secret: bool,
}

/// The precondition of the function that takes the breakpoints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Precondition {
    /// `RequiresValidAbbreviationBreakpoints`: `AbbreviatedNumberFormatter`.
    Valid,
    /// `RequiresRestrictedAbbreviationBreakpoints`: `AbbreviateNumbers` and its relatives.
    Restricted,
}

/// Restricted breakpoints are 0, a power of ten such as 0.000001 or 1, or a multiple of ten.
pub(super) fn validate_threshold(number: f64, precondition: Precondition) -> LuaResult<f64> {
    if !number.is_finite() || number < 0.0 {
        return Err(runtime_error(
            "abbreviation breakpoint must be a finite number of at least 0",
        ));
    }
    if precondition == Precondition::Restricted && number % 10.0 != 0.0 && !is_power_of_ten(number)
    {
        return Err(runtime_error(
            "abbreviation breakpoint must be a multiple of ten",
        ));
    }
    Ok(number)
}

fn is_power_of_ten(number: f64) -> bool {
    let power = 10_f64.powi(number.log10().round() as i32);
    (number - power).abs() <= power * 1e-9
}

pub(super) fn validate_divisor(number: f64, key: &str) -> LuaResult<f64> {
    if number.is_finite() && number > 0.0 {
        return Ok(number);
    }
    Err(runtime_error(format!(
        "abbreviation {key} must be a positive finite number"
    )))
}

/// From smallest to largest. Of equal breakpoints the first one given counts, so it comes last.
pub(super) fn sort_breakpoints(mut rows: Vec<Breakpoint>) -> Vec<Breakpoint> {
    rows.reverse();
    rows.sort_by(|left, right| left.threshold.total_cmp(&right.threshold));
    rows
}

#[cfg(test)]
mod tests {
    use super::{Precondition, validate_divisor, validate_threshold};

    #[test]
    fn restricted_breakpoints_are_zero_or_belong_to_ten() {
        for number in [0.0, 0.000001, 1.0, 10.0, 60.0, 3600.0, 1e13] {
            let result = validate_threshold(number, Precondition::Restricted);
            assert!(result.is_ok(), "{number}");
        }
        for number in [-10.0, 3.0, 1234.0, 0.5, f64::NAN, f64::INFINITY] {
            let result = validate_threshold(number, Precondition::Restricted);
            assert!(result.is_err(), "{number}");
        }
        assert!(validate_threshold(1234.0, Precondition::Valid).is_ok());
    }

    #[test]
    fn divisors_are_positive() {
        for number in [0.07, 0.2, 1.0, 60.0] {
            assert!(validate_divisor(number, "significandDivisor").is_ok());
        }
        for number in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(validate_divisor(number, "significandDivisor").is_err());
        }
    }
}
