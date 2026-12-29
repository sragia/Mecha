//! String library: pattern matching, formatting, string manipulation.
//!
//! Reference: `lstrlib.c` in PUC-Rio Lua 5.1.1.

use super::{
    arg, arg_error, check_int, check_number, check_string, library_error, nargs, opt_int,
    type_error,
};
use crate::error::LuaResult;
use crate::table_security::{BOOLEAN_TEST, checked_truthiness, is_secret_value};
use crate::vm::gc::arena::GcRef;
use crate::vm::state::LuaState;
use crate::vm::string::LuaString;
use crate::vm::value::{Userdata, Val};

// ---------------------------------------------------------------------------
// Argument helpers
// ---------------------------------------------------------------------------

/// Relative string position: negative means back from end.
/// PUC-Rio's `posrelat`.
fn posrelat(pos: i64, len: usize) -> i64 {
    if pos >= 0 { pos } else { pos + len as i64 + 1 }
}

// ---------------------------------------------------------------------------
// string.len
// ---------------------------------------------------------------------------

/// `string.len(s)` -- Returns the length of a string.
pub fn str_len(state: &mut LuaState) -> LuaResult<u32> {
    let s = check_string(state, 0)?;
    #[allow(clippy::cast_precision_loss)]
    let len = s.len() as f64;
    state.push(Val::Num(len));
    Ok(1)
}

// ---------------------------------------------------------------------------
// string.byte
// ---------------------------------------------------------------------------

/// `string.byte(s [, i [, j]])` -- Returns byte values of characters.
pub fn str_byte(state: &mut LuaState) -> LuaResult<u32> {
    let s = check_string(state, 0)?;
    let len = s.len();

    let posi = opt_int(state, 1, 1).map(|i| posrelat(i, len))?;
    let pose = opt_int(state, 2, posi).map(|j| posrelat(j, len))?;

    let posi = posi.max(1) as usize;
    let pose = pose.min(len as i64).max(0) as usize;

    if posi > pose {
        return Ok(0);
    }

    let n = pose - posi + 1;
    state.ensure_stack(state.top + n);

    for i in posi..=pose {
        state.push(Val::Num(f64::from(s[i - 1])));
    }

    Ok(n as u32)
}

// ---------------------------------------------------------------------------
// string.char
// ---------------------------------------------------------------------------

/// `string.char(...)` -- Returns a string of characters from byte values.
pub fn str_char(state: &mut LuaState) -> LuaResult<u32> {
    let n = nargs(state);
    let mut buf = Vec::with_capacity(n);

    for i in 0..n {
        let c = check_number(state, i)?;
        #[allow(clippy::cast_possible_truncation)]
        let byte = c as i64;
        if !(0..=255).contains(&byte) {
            return Err(arg_error(state, i + 1, "invalid value"));
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        buf.push(byte as u8);
    }

    let r = state.gc.intern_string(&buf);
    state.push(Val::Str(r));
    Ok(1)
}

// ---------------------------------------------------------------------------
// string.sub
// ---------------------------------------------------------------------------

/// `string.sub(s, i [, j])` -- Returns a substring.
pub fn str_sub(state: &mut LuaState) -> LuaResult<u32> {
    let s = check_string(state, 0)?;
    let len = s.len();

    let start = posrelat(check_int(state, 1)?, len);
    #[allow(clippy::cast_possible_truncation)]
    let end = opt_int(state, 2, len as i64).map(|j| posrelat(j, len))?;

    let start = start.max(1) as usize;
    let end = end.min(len as i64).max(0) as usize;

    if start <= end {
        let r = state.gc.intern_string(&s[start - 1..end]);
        state.push(Val::Str(r));
    } else {
        let r = state.gc.intern_string_static(b"");
        state.push(Val::Str(r));
    }
    Ok(1)
}

/// Leaf-compatible `string.sub` for embedders that register leaf functions.
pub fn str_sub_leaf(state: &mut LuaState) -> LuaResult<u32> {
    if let Some(result) = intern_numeric_slice(state) {
        let value = Val::Str(result);
        if state.in_leaf_call() {
            state.leaf_result(0, value);
        } else {
            state.push(value);
        }
        return Ok(1);
    }
    if state.in_leaf_call() {
        return Ok(crate::LEAF_FALLBACK_RESULT);
    }
    str_sub(state)
}

#[inline]
fn intern_numeric_slice(state: &mut LuaState) -> Option<GcRef<LuaString>> {
    if nargs(state) < 2 {
        return None;
    }
    let (Val::Str(source), Val::Num(first)) = (arg(state, 0), arg(state, 1)) else {
        return None;
    };
    let len = state.gc.string_arena.get(source)?.len();
    let last = match arg(state, 2) {
        Val::Num(last) => posrelat(last as i64, len),
        Val::Nil => len as i64,
        _ => return None,
    };
    let start = posrelat(first as i64, len).max(1) as usize;
    let end = last.clamp(0, len as i64) as usize;
    if start == 1 && end == len {
        return Some(source);
    }
    let (start, end) = if start <= end {
        (start - 1, end)
    } else {
        (0, 0)
    };
    state.gc.intern_string_subslice(source, start, end)
}

// ---------------------------------------------------------------------------
// string.rep
// ---------------------------------------------------------------------------

/// PUC-Rio 32-bit limit: ~4GB. Use same limit for cross-platform consistency.
const MAX_STRING_SIZE: usize = (u32::MAX - 2) as usize;

/// `string.rep(s, n)` -- Returns a string repeated n times.
pub fn str_rep(state: &mut LuaState) -> LuaResult<u32> {
    let s = check_string(state, 0)?;
    let n = check_int(state, 1)?;

    if n <= 0 {
        let r = state.gc.intern_string_static(b"");
        state.push(Val::Str(r));
    } else {
        let total = s.len().saturating_mul(n as usize);
        if total > MAX_STRING_SIZE {
            return Err(library_error("string length overflow"));
        }
        let mut buf = Vec::with_capacity(total);
        for _ in 0..n {
            buf.extend_from_slice(&s);
        }
        let r = state.gc.intern_string(&buf);
        state.push(Val::Str(r));
    }
    Ok(1)
}

// ---------------------------------------------------------------------------
// string.reverse
// ---------------------------------------------------------------------------

/// `string.reverse(s)` -- Returns the string reversed.
pub fn str_reverse(state: &mut LuaState) -> LuaResult<u32> {
    let s = check_string(state, 0)?;
    let mut reversed = s;
    reversed.reverse();
    let r = state.gc.intern_string(&reversed);
    state.push(Val::Str(r));
    Ok(1)
}

// ---------------------------------------------------------------------------
// string.lower
// ---------------------------------------------------------------------------

/// `string.lower(s)` -- Returns the string with all uppercase letters lowered.
/// Uses libc `tolower` for locale-aware conversion (matching PUC-Rio).
#[allow(unsafe_code)]
pub fn str_lower(state: &mut LuaState) -> LuaResult<u32> {
    let s = check_string(state, 0)?;
    let lowered: Vec<u8> = s
        .iter()
        .map(|&c| unsafe { tolower(i32::from(c)) as u8 })
        .collect();
    let r = state.gc.intern_string(&lowered);
    state.push(Val::Str(r));
    Ok(1)
}

// ---------------------------------------------------------------------------
// string.upper
// ---------------------------------------------------------------------------

/// `string.upper(s)` -- Returns the string with all lowercase letters raised.
/// Uses libc `toupper` for locale-aware conversion (matching PUC-Rio).
#[allow(unsafe_code)]
pub fn str_upper(state: &mut LuaState) -> LuaResult<u32> {
    let s = check_string(state, 0)?;
    let uppered: Vec<u8> = s
        .iter()
        .map(|&c| unsafe { toupper(i32::from(c)) as u8 })
        .collect();
    let r = state.gc.intern_string(&uppered);
    state.push(Val::Str(r));
    Ok(1)
}

// ---------------------------------------------------------------------------
// string.format
// ---------------------------------------------------------------------------

/// Maximum number of captures for pattern matching.
const LUA_MAXCAPTURES: usize = 32;

/// `string.format(formatstring, ...)` -- Formats values into a string.
///
/// Supports: %d, %i, %u, %f, %e, %E, %g, %G, %o, %x, %X, %c, %s, %q, %%.
/// Width, precision, and flags (-, +, space, 0, #) are supported.
///
/// Reference: `str_format` in `lstrlib.c`.
pub fn str_format(state: &mut LuaState) -> LuaResult<u32> {
    let fmt = check_string(state, 0)?;
    let secret_result = (0..nargs(state)).any(|index| is_secret_value(state, arg(state, index)));
    let mut result = Vec::new();
    let mut arg_idx = 1usize; // Next argument index (0 = format string itself).
    let mut i = 0;

    while i < fmt.len() {
        if fmt[i] != b'%' {
            result.push(fmt[i]);
            i += 1;
            continue;
        }
        i += 1; // Skip '%'.
        if i >= fmt.len() {
            return Err(arg_error(state, 1, "invalid format string (ends with '%')"));
        }

        // %% escape.
        if fmt[i] == b'%' {
            result.push(b'%');
            i += 1;
            continue;
        }

        // Parse flags.
        let spec_start = i - 1;
        while i < fmt.len() && b"-+ #0".contains(&fmt[i]) {
            i += 1;
        }

        // Parse width.
        while i < fmt.len() && fmt[i].is_ascii_digit() {
            i += 1;
        }

        // Parse precision.
        if i < fmt.len() && fmt[i] == b'.' {
            i += 1;
            while i < fmt.len() && fmt[i].is_ascii_digit() {
                i += 1;
            }
        }

        if i >= fmt.len() {
            return Err(arg_error(state, 1, "invalid format string"));
        }

        let spec_char = fmt[i];
        let spec = &fmt[spec_start..=i];
        i += 1;

        match spec_char {
            b'd' | b'i' => {
                let val = arg(state, arg_idx);
                arg_idx += 1;
                let n = coerce_to_number_err(state, val, arg_idx)?;
                #[allow(clippy::cast_possible_truncation)]
                let int_val = n as i64;
                let formatted = format_with_spec(spec, &FormatArg::Int(int_val));
                result.extend_from_slice(formatted.as_bytes());
            }
            b'u' => {
                let val = arg(state, arg_idx);
                arg_idx += 1;
                let n = coerce_to_number_err(state, val, arg_idx)?;
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let uint_val = n as u64;
                let formatted = format_with_spec(spec, &FormatArg::Uint(uint_val));
                result.extend_from_slice(formatted.as_bytes());
            }
            b'o' => {
                let val = arg(state, arg_idx);
                arg_idx += 1;
                let n = coerce_to_number_err(state, val, arg_idx)?;
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let uint_val = n as u64;
                let formatted = format_with_spec(spec, &FormatArg::Oct(uint_val));
                result.extend_from_slice(formatted.as_bytes());
            }
            b'x' | b'X' => {
                let val = arg(state, arg_idx);
                arg_idx += 1;
                let n = coerce_to_number_err(state, val, arg_idx)?;
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let uint_val = n as u64;
                let formatted = if spec_char == b'x' {
                    format_with_spec(spec, &FormatArg::Hex(uint_val))
                } else {
                    format_with_spec(spec, &FormatArg::HexUpper(uint_val))
                };
                result.extend_from_slice(formatted.as_bytes());
            }
            b'f' | b'e' | b'E' | b'g' | b'G' => {
                let val = arg(state, arg_idx);
                arg_idx += 1;
                let n = coerce_to_number_err(state, val, arg_idx)?;
                let formatted = format_with_spec(spec, &FormatArg::Float(n));
                result.extend_from_slice(formatted.as_bytes());
            }
            b'c' => {
                let val = arg(state, arg_idx);
                arg_idx += 1;
                let n = coerce_to_number_err(state, val, arg_idx)?;
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let ch = (n as u32 & 0xFF) as u8;
                result.push(ch);
            }
            b's' => {
                let val = arg(state, arg_idx);
                arg_idx += 1;
                if append_secret_format_string(state, val, &mut result, arg_idx)? {
                    continue;
                }
                // Lua strings are byte arrays, not UTF-8. We must work
                // with raw bytes to avoid replacing high bytes with the
                // UTF-8 replacement character (U+FFFD).
                let s_bytes: Vec<u8> = match val {
                    Val::Str(r) => state
                        .gc
                        .string_arena
                        .get(r)
                        .map(|s| s.data().to_vec())
                        .unwrap_or_default(),
                    Val::Nil => b"nil".to_vec(),
                    Val::Bool(b) => {
                        if b {
                            b"true".to_vec()
                        } else {
                            b"false".to_vec()
                        }
                    }
                    _ => format!("{val}").into_bytes(),
                };
                let formatted = format_string_with_spec_bytes(spec, &s_bytes);
                result.extend_from_slice(&formatted);
            }
            b'q' => {
                // %q: quoted string (adds quotes and escapes special chars).
                let val = arg(state, arg_idx);
                arg_idx += 1;
                let Val::Str(r) = val else {
                    return Err(type_error(state, arg_idx - 1, "string"));
                };
                let s = state
                    .gc
                    .string_arena
                    .get(r)
                    .map(|s| s.data().to_vec())
                    .unwrap_or_default();
                result.push(b'"');
                for &byte in &s {
                    match byte {
                        b'\\' => result.extend_from_slice(b"\\\\"),
                        b'"' => result.extend_from_slice(b"\\\""),
                        // PUC-Rio: newline is escaped as backslash + actual newline.
                        b'\n' if state.quote_line_break_as_n => result.extend_from_slice(b"\\n"),
                        b'\n' => {
                            result.push(b'\\');
                            result.push(b'\n');
                        }
                        b'\r' => result.extend_from_slice(b"\\r"),
                        // PUC-Rio: null byte is escaped as \000 (3-digit octal).
                        b'\0' => result.extend_from_slice(b"\\000"),
                        _ => result.push(byte),
                    }
                }
                result.push(b'"');
            }
            _ => {
                return Err(library_error(format!(
                    "invalid option '%{}' to 'format'",
                    char::from(spec_char)
                )));
            }
        }
    }

    let r = state.gc.intern_string(&result);
    let output = if secret_result {
        Val::Userdata(state.gc.alloc_userdata(Userdata::secret(Val::Str(r))))
    } else {
        Val::Str(r)
    };
    state.push(output);
    Ok(1)
}

/// Opaque `%s` operation: copy VM-private string bytes without exposing a Lua
/// payload. Secret strings ignore width and precision; the caller wraps the
/// complete result. Tainted-call permission is inferred, not native-verified.
fn append_secret_format_string(
    state: &LuaState,
    value: Val,
    output: &mut Vec<u8>,
    arg_index: usize,
) -> LuaResult<bool> {
    let Val::Userdata(reference) = value else {
        return Ok(false);
    };
    let Some(payload) = state
        .gc
        .userdata
        .get(reference)
        .and_then(Userdata::secret_value)
    else {
        return Ok(false);
    };
    let reference = match payload {
        Val::Str(reference) => reference,
        Val::Nil | Val::Bool(_) | Val::Num(_) => {
            output.extend_from_slice(payload.to_string().as_bytes());
            return Ok(true);
        }
        _ => {
            return Err(arg_error(state, arg_index, "secret string expected"));
        }
    };
    let string = state
        .gc
        .string_arena
        .get(reference)
        .ok_or_else(|| arg_error(state, arg_index, "secret string has been collected"))?;
    output.extend_from_slice(string.data());
    Ok(true)
}

/// Coerce a value to f64 or return an error.
///
/// Only `string.format` calls this; its result is secret when an input is, so
/// secret numbers are readable here (warcraft.wiki.gg "Secret Values").
fn coerce_to_number_err(state: &LuaState, val: Val, arg_n: usize) -> LuaResult<f64> {
    match crate::table_security::host_secret_payload(state, val) {
        Val::Num(n) => Ok(n),
        Val::Str(r) => {
            let s = state
                .gc
                .string_arena
                .get(r)
                .map(|s| String::from_utf8_lossy(s.data()).to_string())
                .unwrap_or_default();
            s.trim()
                .parse::<f64>()
                .map_err(|_| type_error(state, arg_n - 1, "number"))
        }
        _ => Err(type_error(state, arg_n - 1, "number")),
    }
}

/// Format argument types for the spec formatter.
enum FormatArg {
    Int(i64),
    Uint(u64),
    Oct(u64),
    Hex(u64),
    HexUpper(u64),
    Float(f64),
}

/// Formats a value using a C-style format specifier.
///
/// We parse the spec manually to extract flags, width, precision, then
/// use Rust's formatting to approximate C printf behavior.
fn format_with_spec(spec: &[u8], arg: &FormatArg) -> String {
    let spec_str = String::from_utf8_lossy(spec);

    // Parse flags, width, precision from spec like "%-10.3f"
    let mut flags = String::new();
    let mut width: Option<usize> = None;
    let mut precision: Option<usize> = None;

    let chars: Vec<char> = spec_str.chars().collect();
    let mut idx = 1; // Skip '%'

    // Parse flags.
    while idx < chars.len() && "-+ #0".contains(chars[idx]) {
        flags.push(chars[idx]);
        idx += 1;
    }

    // Parse width.
    let width_start = idx;
    while idx < chars.len() && chars[idx].is_ascii_digit() {
        idx += 1;
    }
    if idx > width_start {
        width = chars[width_start..idx]
            .iter()
            .collect::<String>()
            .parse()
            .ok();
    }

    // Parse precision.
    if idx < chars.len() && chars[idx] == '.' {
        idx += 1;
        let prec_start = idx;
        while idx < chars.len() && chars[idx].is_ascii_digit() {
            idx += 1;
        }
        precision = if idx > prec_start {
            chars[prec_start..idx]
                .iter()
                .collect::<String>()
                .parse()
                .ok()
        } else {
            Some(0)
        };
    }

    let left_align = flags.contains('-');
    let pad_zero = flags.contains('0') && !left_align;
    let plus_sign = flags.contains('+');
    let space_sign = flags.contains(' ');
    let alt = flags.contains('#');
    let w = width.unwrap_or(0);
    // C printf ignores the 0 flag of an integer conversion with a precision.
    let pad_integer = pad_zero && precision.is_none();

    match *arg {
        FormatArg::Int(n) => {
            let sign = if n < 0 {
                "-"
            } else if plus_sign {
                "+"
            } else if space_sign {
                " "
            } else {
                ""
            };
            let digits = with_min_digits(n.unsigned_abs().to_string(), precision);
            pad_number(sign, &digits, w, left_align, pad_integer)
        }
        FormatArg::Uint(n) => {
            let digits = with_min_digits(n.to_string(), precision);
            pad_number("", &digits, w, left_align, pad_integer)
        }
        FormatArg::Oct(n) => {
            let digits = with_min_digits(format!("{n:o}"), precision);
            let prefix = if alt && !digits.starts_with('0') {
                "0"
            } else {
                ""
            };
            pad_number(prefix, &digits, w, left_align, pad_integer)
        }
        FormatArg::Hex(n) => {
            let digits = with_min_digits(format!("{n:x}"), precision);
            let prefix = if alt && n != 0 { "0x" } else { "" };
            pad_number(prefix, &digits, w, left_align, pad_integer)
        }
        FormatArg::HexUpper(n) => {
            let digits = with_min_digits(format!("{n:X}"), precision);
            let prefix = if alt && n != 0 { "0X" } else { "" };
            pad_number(prefix, &digits, w, left_align, pad_integer)
        }
        FormatArg::Float(n) => format_float(
            n, &chars, w, precision, left_align, pad_zero, plus_sign, space_sign,
        ),
    }
}

/// The precision of an integer conversion is its minimum number of digits.
/// Zero with precision 0 has no digits.
fn with_min_digits(digits: String, precision: Option<usize>) -> String {
    match precision {
        Some(0) if digits == "0" => String::new(),
        Some(min_digits) => format!("{digits:0>min_digits$}"),
        None => digits,
    }
}

/// Pads a number with sign/prefix, digits, and appropriate padding.
fn pad_number(sign: &str, digits: &str, width: usize, left_align: bool, pad_zero: bool) -> String {
    let total = sign.len() + digits.len();
    if total >= width {
        return format!("{sign}{digits}");
    }
    let padding = width - total;
    if left_align {
        format!("{sign}{digits}{:padding$}", "")
    } else if pad_zero {
        format!("{sign}{:0>padding$}{digits}", "")
    } else {
        format!("{:>padding$}{sign}{digits}", "")
    }
}

/// Normalizes the exponent in scientific notation strings to match C printf:
/// - Always includes a sign (`e+10` not `e10`)
/// - Pads to at least 2 digits (`e+05` not `e+5`)
fn normalize_exponent_sign(s: &str) -> String {
    if let Some(e_pos) = s.find(['e', 'E']) {
        let (before, exp_part) = s.split_at(e_pos);
        let e_char = &exp_part[..1];
        let exp_digits = &exp_part[1..];
        // Separate sign and digits.
        let (sign, digits) = if let Some(rest) = exp_digits.strip_prefix('-') {
            ("-", rest)
        } else if let Some(rest) = exp_digits.strip_prefix('+') {
            ("+", rest)
        } else {
            ("+", exp_digits)
        };
        // C printf pads exponent to at least 2 digits.
        if digits.len() < 2 {
            format!("{before}{e_char}{sign}0{digits}")
        } else {
            format!("{before}{e_char}{sign}{digits}")
        }
    } else {
        s.to_string()
    }
}

/// Formats a float value with the given spec.
///
/// The parameter count mirrors PUC-Rio's format spec fields: value, spec chars,
/// width, precision, and four boolean flags. Grouping into a struct would add
/// indirection without reducing complexity since this is the only call site.
#[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
fn format_float(
    n: f64,
    chars: &[char],
    width: usize,
    precision: Option<usize>,
    left_align: bool,
    pad_zero: bool,
    plus_sign: bool,
    space_sign: bool,
) -> String {
    let spec_char = chars[chars.len() - 1];
    let prec = precision.unwrap_or(6);

    // Handle NaN and infinity specially to match C printf behavior.
    if n.is_nan() || n.is_infinite() {
        let upper = matches!(spec_char, 'E' | 'G');
        let mut formatted = if n.is_nan() {
            if upper {
                "nan".to_uppercase()
            } else {
                "nan".to_string()
            }
        } else if upper {
            "inf".to_uppercase()
        } else {
            "inf".to_string()
        };
        // Sign handling.
        if n.is_sign_negative() {
            formatted.insert(0, '-');
        } else if plus_sign {
            formatted.insert(0, '+');
        } else if space_sign {
            formatted.insert(0, ' ');
        }
        // Pad to width.
        if formatted.len() >= width {
            return formatted;
        }
        let padding = width - formatted.len();
        return if left_align {
            format!("{formatted}{:padding$}", "")
        } else {
            format!("{:>padding$}{formatted}", "")
        };
    }

    let mut formatted = match spec_char {
        'f' => format!("{n:.prec$}"),
        'e' => normalize_exponent_sign(&format!("{n:.prec$e}")),
        'E' => normalize_exponent_sign(&format!("{n:.prec$E}")),
        'g' | 'G' => {
            // %g: use %e if exponent < -4 or >= precision, else %f.
            // Remove trailing zeros from fractional part.
            let effective_prec = if prec == 0 { 1 } else { prec };
            format_g(n, effective_prec, spec_char == 'G')
        }
        _ => format!("{n}"),
    };

    // Add sign if needed.
    if n >= 0.0 && !n.is_nan() {
        if plus_sign {
            formatted.insert(0, '+');
        } else if space_sign {
            formatted.insert(0, ' ');
        }
    }

    // Pad to width.
    if formatted.len() >= width {
        formatted
    } else {
        let padding = width - formatted.len();
        if left_align {
            format!("{formatted}{:padding$}", "")
        } else if pad_zero {
            // Insert zeros after sign.
            if formatted.starts_with('-')
                || formatted.starts_with('+')
                || formatted.starts_with(' ')
            {
                let (sign, rest) = formatted.split_at(1);
                format!("{sign}{:0>padding$}{rest}", "")
            } else {
                format!("{:0>padding$}{formatted}", "")
            }
        } else {
            format!("{:>padding$}{formatted}", "")
        }
    }
}

/// Format a float using %g/%G rules.
fn format_g(n: f64, prec: usize, upper: bool) -> String {
    // Special cases: NaN and infinity are handled by format_float's sign logic,
    // but we need to handle them here for standalone %g calls.
    if n.is_nan() {
        // Match C printf: lowercase, with sign.
        return if upper {
            if n.is_sign_negative() {
                "-NAN".to_string()
            } else {
                "NAN".to_string()
            }
        } else if n.is_sign_negative() {
            "-nan".to_string()
        } else {
            "nan".to_string()
        };
    }
    if n.is_infinite() {
        return if upper {
            if n < 0.0 {
                "-INF".to_string()
            } else {
                "INF".to_string()
            }
        } else if n < 0.0 {
            "-inf".to_string()
        } else {
            "inf".to_string()
        };
    }
    if n == 0.0 {
        // Preserve negative zero.
        return if n.is_sign_negative() {
            "-0".to_string()
        } else {
            "0".to_string()
        };
    }

    // Use scientific notation to determine which format to use.
    let exp = if n == 0.0 {
        0
    } else {
        n.abs().log10().floor() as i32
    };

    if exp < -4 || exp >= prec as i32 {
        // Use %e format, then strip trailing zeros.
        let e_prec = prec.saturating_sub(1);
        let formatted = if upper {
            format!("{n:.e_prec$E}")
        } else {
            format!("{n:.e_prec$e}")
        };
        strip_trailing_zeros_scientific(&formatted)
    } else {
        // Use %f format with adjusted precision, then strip trailing zeros.
        // prec = total significant digits, exp+1 = digits before decimal point.
        // When exp is negative, we need MORE fractional digits, not fewer.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let f_prec = (prec as i32 - (exp + 1)).max(0) as usize;
        let formatted = format!("{n:.f_prec$}");
        strip_trailing_zeros_fixed(&formatted)
    }
}

/// Strip trailing zeros from a fixed-point formatted number.
fn strip_trailing_zeros_fixed(s: &str) -> String {
    if s.contains('.') {
        let trimmed = s.trim_end_matches('0');
        let trimmed = trimmed.trim_end_matches('.');
        trimmed.to_string()
    } else {
        s.to_string()
    }
}

/// Strip trailing zeros from a scientific notation number.
/// Also normalizes the exponent to always include a sign (C printf compat).
fn strip_trailing_zeros_scientific(s: &str) -> String {
    // Split at 'e' or 'E'.
    if let Some(e_pos) = s.find(['e', 'E']) {
        let (mantissa, exp_part) = s.split_at(e_pos);
        let trimmed = strip_trailing_zeros_fixed(mantissa);
        // Recombine with normalized exponent sign.
        normalize_exponent_sign(&format!("{trimmed}{exp_part}"))
    } else {
        s.to_string()
    }
}

/// Format a string with width/precision from a `%s` specifier.
/// Lua strings are byte arrays; we must avoid any UTF-8 conversion so that
/// raw bytes (like 0xed) pass through unchanged.
fn format_string_with_spec_bytes(spec: &[u8], s: &[u8]) -> Vec<u8> {
    let mut idx = 1; // Skip '%'.

    let mut left_align = false;
    while idx < spec.len() && b"-+ #0".contains(&spec[idx]) {
        if spec[idx] == b'-' {
            left_align = true;
        }
        idx += 1;
    }

    let mut width: Option<usize> = None;
    let width_start = idx;
    while idx < spec.len() && spec[idx].is_ascii_digit() {
        idx += 1;
    }
    if idx > width_start {
        width = std::str::from_utf8(&spec[width_start..idx])
            .ok()
            .and_then(|s| s.parse().ok());
    }

    let precision = if idx < spec.len() && spec[idx] == b'.' {
        idx += 1;
        let prec_start = idx;
        while idx < spec.len() && spec[idx].is_ascii_digit() {
            idx += 1;
        }
        if idx > prec_start {
            std::str::from_utf8(&spec[prec_start..idx])
                .ok()
                .and_then(|s| s.parse().ok())
        } else {
            Some(0)
        }
    } else {
        None
    };

    // Apply precision (truncate string at byte level).
    let truncated = if let Some(prec) = precision {
        if prec < s.len() { &s[..prec] } else { s }
    } else {
        s
    };

    // Apply width.
    let w = width.unwrap_or(0);
    if truncated.len() >= w {
        truncated.to_vec()
    } else {
        let padding = w - truncated.len();
        let mut out = Vec::with_capacity(w);
        if left_align {
            out.extend_from_slice(truncated);
            out.resize(out.len() + padding, b' ');
        } else {
            out.resize(padding, b' ');
            out.extend_from_slice(truncated);
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Pattern matching engine
// ---------------------------------------------------------------------------

/// Match state for pattern matching operations.
struct MatchState<'a> {
    /// Source string being searched.
    src: &'a [u8],
    /// Pattern string.
    pat: &'a [u8],
    /// Captures.
    captures: Vec<Capture>,
    /// Number of open (incomplete) captures.
    level: usize,
    /// Recursion depth counter for match_ function.
    depth: u32,
}

/// A pattern capture result.
#[derive(Clone, Copy)]
struct Capture {
    /// Start position in source string.
    start: usize,
    /// Length of capture. `CAP_UNFINISHED` = not yet closed,
    /// `CAP_POSITION` = position capture.
    len: CaptureLen,
}

#[derive(Clone, Copy)]
enum CaptureLen {
    Finished(usize),
    Unfinished,
    Position,
}

/// Lua 5.1 has no limit for the recursion of a pattern. This one only protects the stack.
const MAXCCALLS: u32 = 2_000;

enum Quantifier {
    Greedy,   // *
    Plus,     // +
    Lazy,     // -
    Optional, // ?
    None,
}

// Locale-aware character classification and case conversion.
// On native targets, these are libc functions that respect the current
// C locale (set via os.setlocale). On WASM, ASCII-only stubs are used.
// All declarations live in platform.rs.
use crate::platform::{
    isalnum, isalpha, iscntrl, isdigit, islower, ispunct, isspace, isupper, isxdigit, tolower,
    toupper,
};

/// Match a character against a character class letter.
/// Uses libc functions for locale-aware classification (matching PUC-Rio).
#[allow(unsafe_code)]
fn matchclass(ch: u8, class: u8) -> bool {
    let c = i32::from(ch);
    let lower_class = class.to_ascii_lowercase();
    // SAFETY: isalpha et al. are standard C functions that accept any int
    // value; unsigned char values (0-255) are always valid arguments.
    let result = match lower_class {
        b'a' => unsafe { isalpha(c) != 0 },
        b'c' => unsafe { iscntrl(c) != 0 },
        b'd' => unsafe { isdigit(c) != 0 },
        b'l' => unsafe { islower(c) != 0 },
        b'p' => unsafe { ispunct(c) != 0 },
        b's' => unsafe { isspace(c) != 0 },
        b'u' => unsafe { isupper(c) != 0 },
        b'w' => unsafe { isalnum(c) != 0 },
        b'x' => unsafe { isxdigit(c) != 0 },
        b'z' => ch == 0,         // PUC-Rio: case 'z': res = (c == 0)
        _ => return ch == class, // Literal match for non-class escapes.
    };
    // Uppercase class means complement.
    if class.is_ascii_uppercase() {
        !result
    } else {
        result
    }
}

impl<'a> MatchState<'a> {
    fn new(src: &'a [u8], pat: &'a [u8]) -> Self {
        Self {
            src,
            pat,
            captures: Vec::new(),
            level: 0,
            depth: 0,
        }
    }

    /// Main pattern matching function. Tries to match pattern starting at
    /// `pat_pos` against source starting at `src_pos`.
    ///
    /// Returns `Some(end_pos)` where end_pos is the position past the match
    /// in the source, or `None` if no match.
    fn match_(&mut self, src_pos: usize, pat_pos: usize) -> LuaResult<Option<usize>> {
        self.depth += 1;
        if self.depth > MAXCCALLS {
            return Err(library_error("pattern too complex"));
        }
        let result = self.match_inner(src_pos, pat_pos);
        self.depth -= 1;
        result
    }

    fn match_inner(&mut self, mut src_pos: usize, mut pat_pos: usize) -> LuaResult<Option<usize>> {
        loop {
            if pat_pos >= self.pat.len() {
                return Ok(Some(src_pos));
            }

            match self.pat[pat_pos] {
                b'(' => {
                    if pat_pos + 1 < self.pat.len() && self.pat[pat_pos + 1] == b')' {
                        // Position capture.
                        return self.match_position_capture(src_pos, pat_pos);
                    }
                    return self.match_open_capture(src_pos, pat_pos);
                }
                b')' => {
                    return self.match_close_capture(src_pos, pat_pos);
                }
                b'$' if pat_pos + 1 >= self.pat.len() => {
                    // End anchor.
                    return Ok(if src_pos == self.src.len() {
                        Some(src_pos)
                    } else {
                        None
                    });
                }
                b'%' => match self.pat.get(pat_pos + 1) {
                    Some(b'b') => return self.match_balance(src_pos, pat_pos),
                    Some(b'f') => return self.match_frontier(src_pos, pat_pos),
                    Some(digit) if digit.is_ascii_digit() => {
                        return self.match_backref(src_pos, pat_pos);
                    }
                    _ => {}
                },
                _ => {}
            }

            // Check for class followed by quantifier.
            let (class_end, quantifier) = self.get_quantifier(pat_pos)?;

            match quantifier {
                Quantifier::Greedy => {
                    // '*' - match 0 or more, greedy.
                    return self.match_greedy(src_pos, pat_pos, class_end + 1);
                }
                Quantifier::Lazy => {
                    // '-' - match 0 or more, lazy.
                    return self.match_lazy(src_pos, pat_pos, class_end + 1);
                }
                Quantifier::Plus => {
                    // '+' - match 1 or more, greedy.
                    if src_pos < self.src.len() && self.singlematch(src_pos, pat_pos) {
                        return self.match_greedy(src_pos + 1, pat_pos, class_end + 1);
                    }
                    return Ok(None);
                }
                Quantifier::Optional => {
                    // '?' - match 0 or 1.
                    if src_pos < self.src.len()
                        && self.singlematch(src_pos, pat_pos)
                        && let Some(end) = self.match_(src_pos + 1, class_end + 1)?
                    {
                        return Ok(Some(end));
                    }
                    pat_pos = class_end + 1;
                }
                Quantifier::None => {
                    // No quantifier. Single match.
                    if src_pos < self.src.len() && self.singlematch(src_pos, pat_pos) {
                        src_pos += 1;
                        pat_pos = class_end;
                        continue;
                    }
                    return Ok(None);
                }
            }
        }
    }

    /// Greedy match: match as many as possible, then backtrack.
    fn match_greedy(
        &mut self,
        src_pos: usize,
        pat_class_start: usize,
        pat_rest: usize,
    ) -> LuaResult<Option<usize>> {
        let mut count = 0;
        while src_pos + count < self.src.len() && self.singlematch(src_pos + count, pat_class_start)
        {
            count += 1;
        }
        // Try from longest match down.
        while count >= 0_i64 as usize {
            if let Some(end) = self.match_(src_pos + count, pat_rest)? {
                return Ok(Some(end));
            }
            if count == 0 {
                break;
            }
            count -= 1;
        }
        Ok(None)
    }

    /// Lazy match: match as few as possible, grow.
    fn match_lazy(
        &mut self,
        src_pos: usize,
        pat_class_start: usize,
        pat_rest: usize,
    ) -> LuaResult<Option<usize>> {
        let mut count = 0;
        loop {
            if let Some(end) = self.match_(src_pos + count, pat_rest)? {
                return Ok(Some(end));
            }
            if src_pos + count < self.src.len()
                && self.singlematch(src_pos + count, pat_class_start)
            {
                count += 1;
            } else {
                return Ok(None);
            }
        }
    }

    /// Match a single character against the pattern class at `pat_pos`.
    fn singlematch(&self, src_pos: usize, pat_pos: usize) -> bool {
        if src_pos >= self.src.len() {
            return false;
        }
        let ch = self.src[src_pos];
        let p = self.pat[pat_pos];
        match p {
            b'.' => true, // Match any character.
            b'%' => {
                if pat_pos + 1 < self.pat.len() {
                    matchclass(ch, self.pat[pat_pos + 1])
                } else {
                    false
                }
            }
            b'[' => {
                // Bracket class.
                let (matches, _end) = self.matchbracketclass(ch, pat_pos);
                matches
            }
            _ => ch == p,
        }
    }

    /// Match a character against a bracket class `[set]`.
    /// PUC-Rio: `matchbracketclass(c, p, ec)` where p points to `[` and ec to `]`.
    fn matchbracketclass(&self, ch: u8, pat_pos: usize) -> (bool, usize) {
        // Find the closing ']' first (class_end handles ] after [^ correctly). A class
        // without an end has raised its error by now.
        let class_end_pos = self.class_end(pat_pos).unwrap_or(self.pat.len());
        // ec is the position of ']', class_end returns one past it.
        let ec = class_end_pos - 1;

        let mut pos = pat_pos + 1; // Skip '['.
        let complement = pos < ec && self.pat[pos] == b'^';
        if complement {
            pos += 1;
        }

        // PUC-Rio: while (++p < ec) — pre-increment processes chars between
        // (the opening `[`/`^`) and `ec` (the closing `]`).
        let mut matched = false;
        while pos < ec {
            if self.pat[pos] == b'%' && pos + 1 < ec {
                pos += 1;
                if matchclass(ch, self.pat[pos]) {
                    matched = true;
                }
                pos += 1;
            } else if pos + 2 < ec && self.pat[pos + 1] == b'-' {
                // Range a-z.
                if ch >= self.pat[pos] && ch <= self.pat[pos + 2] {
                    matched = true;
                }
                pos += 3;
            } else {
                if ch == self.pat[pos] {
                    matched = true;
                }
                pos += 1;
            }
        }

        (if complement { !matched } else { matched }, class_end_pos)
    }

    /// Returns the end position of the pattern class and what quantifier follows.
    fn get_quantifier(&self, pat_pos: usize) -> LuaResult<(usize, Quantifier)> {
        let class_end = self.class_end(pat_pos)?;
        let quantifier = match self.pat.get(class_end) {
            Some(b'*') => Quantifier::Greedy,
            Some(b'+') => Quantifier::Plus,
            Some(b'-') => Quantifier::Lazy,
            Some(b'?') => Quantifier::Optional,
            _ => Quantifier::None,
        };
        Ok((class_end, quantifier))
    }

    /// Returns the position past the class pattern at `pat_pos`. PUC-Rio's `classend`.
    fn class_end(&self, pat_pos: usize) -> LuaResult<usize> {
        let mut pos = pat_pos + 1;
        match self.pat.get(pat_pos) {
            Some(b'%') if pos >= self.pat.len() => {
                Err(library_error("malformed pattern (ends with '%')"))
            }
            Some(b'%') => Ok(pos + 1),
            Some(b'[') => {
                if self.pat.get(pos) == Some(&b'^') {
                    pos += 1;
                }
                // At least one character comes before the closing ']': "[]]" and "[^]]"
                // contain it.
                loop {
                    let Some(&byte) = self.pat.get(pos) else {
                        return Err(library_error("malformed pattern (missing ']')"));
                    };
                    pos += 1;
                    if byte == b'%' && pos < self.pat.len() {
                        pos += 1; // Skip escaped char in bracket.
                    }
                    if self.pat.get(pos) == Some(&b']') {
                        return Ok(pos + 1);
                    }
                }
            }
            _ => Ok(pos),
        }
    }

    /// Opens a new capture group.
    fn match_open_capture(&mut self, src_pos: usize, pat_pos: usize) -> LuaResult<Option<usize>> {
        if self.captures.len() >= LUA_MAXCAPTURES {
            return Err(library_error("too many captures"));
        }
        let cap_idx = self.captures.len();
        self.captures.push(Capture {
            start: src_pos,
            len: CaptureLen::Unfinished,
        });
        self.level += 1;

        let result = self.match_(src_pos, pat_pos + 1)?;
        if result.is_none() {
            // Backtrack: remove the capture.
            self.captures.truncate(cap_idx);
            self.level -= 1;
        }
        Ok(result)
    }

    /// Handles a position capture `()`.
    fn match_position_capture(
        &mut self,
        src_pos: usize,
        pat_pos: usize,
    ) -> LuaResult<Option<usize>> {
        if self.captures.len() >= LUA_MAXCAPTURES {
            return Err(library_error("too many captures"));
        }
        let cap_idx = self.captures.len();
        self.captures.push(Capture {
            start: src_pos,
            len: CaptureLen::Position,
        });
        self.level += 1;

        let result = self.match_(src_pos, pat_pos + 2)?;
        if result.is_none() {
            self.captures.truncate(cap_idx);
            self.level -= 1;
        }
        Ok(result)
    }

    /// Closes the most recent open capture.
    fn match_close_capture(&mut self, src_pos: usize, pat_pos: usize) -> LuaResult<Option<usize>> {
        // Find the most recent unfinished capture.
        let cap_idx = self.find_open_capture()?;
        let start = self.captures[cap_idx].start;
        self.captures[cap_idx].len = CaptureLen::Finished(src_pos - start);
        self.level -= 1;

        let result = self.match_(src_pos, pat_pos + 1)?;
        if result.is_none() {
            // Backtrack: reopen.
            self.captures[cap_idx].len = CaptureLen::Unfinished;
            self.level += 1;
        }
        Ok(result)
    }

    /// Finds the most recent unfinished capture index.
    fn find_open_capture(&self) -> LuaResult<usize> {
        for i in (0..self.captures.len()).rev() {
            if matches!(self.captures[i].len, CaptureLen::Unfinished) {
                return Ok(i);
            }
        }
        Err(library_error("invalid pattern capture"))
    }

    /// Match `%bxy`: balanced match for delimiters x and y.
    fn match_balance(&mut self, src_pos: usize, pat_pos: usize) -> LuaResult<Option<usize>> {
        if pat_pos + 3 >= self.pat.len() {
            return Err(library_error("unbalanced pattern"));
        }
        let open = self.pat[pat_pos + 2];
        let close = self.pat[pat_pos + 3];

        if src_pos >= self.src.len() || self.src[src_pos] != open {
            return Ok(None);
        }

        let mut count = 1i32;
        let mut pos = src_pos + 1;
        while pos < self.src.len() {
            // PUC-Rio checks close first, so when open==close,
            // each occurrence decrements (matching nearest pair).
            if self.src[pos] == close {
                count -= 1;
                if count == 0 {
                    return self.match_(pos + 1, pat_pos + 4);
                }
            } else if self.src[pos] == open {
                count += 1;
            }
            pos += 1;
        }
        Ok(None)
    }

    /// Match `%f[set]`: frontier pattern.
    fn match_frontier(&mut self, src_pos: usize, pat_pos: usize) -> LuaResult<Option<usize>> {
        if pat_pos + 2 >= self.pat.len() || self.pat[pat_pos + 2] != b'[' {
            return Err(library_error("missing '[' after '%f' in pattern"));
        }

        self.class_end(pat_pos + 2)?;
        let prev = if src_pos > 0 {
            self.src[src_pos - 1]
        } else {
            b'\0'
        };
        let curr = if src_pos < self.src.len() {
            self.src[src_pos]
        } else {
            b'\0'
        };

        let (prev_matches, bracket_end) = self.matchbracketclass(prev, pat_pos + 2);
        let (curr_matches, _) = self.matchbracketclass(curr, pat_pos + 2);

        if !prev_matches && curr_matches {
            self.match_(src_pos, bracket_end)
        } else {
            Ok(None)
        }
    }

    /// Match `%N` back-reference (1-9).
    fn match_backref(&mut self, src_pos: usize, pat_pos: usize) -> LuaResult<Option<usize>> {
        // PUC-Rio's check_capture: l = digit - '1'; error if l < 0 || l >= level || unfinished
        let n = (self.pat[pat_pos + 1] - b'0') as usize;
        if n == 0 || n > self.captures.len() {
            return Err(library_error("invalid capture index"));
        }
        let cap = self.captures[n - 1];
        let len = match cap.len {
            CaptureLen::Finished(len) => len,
            CaptureLen::Unfinished => return Err(library_error("invalid capture index")),
            // PUC-Rio takes the mark of a position capture for a length that never fits.
            CaptureLen::Position => return Ok(None),
        };

        if src_pos + len > self.src.len() {
            return Ok(None);
        }
        if self.src[src_pos..src_pos + len] == self.src[cap.start..cap.start + len] {
            self.match_(src_pos + len, pat_pos + 2)
        } else {
            Ok(None)
        }
    }
}

// ---------------------------------------------------------------------------
// string.find / string.match
// ---------------------------------------------------------------------------

/// `luaL_checkstring` that leaves the converted string in the argument's slot, where the
/// garbage collector finds it.
fn check_string_ref(state: &mut LuaState, n: usize) -> LuaResult<GcRef<LuaString>> {
    if let Val::Str(string) = arg(state, n) {
        return Ok(string);
    }
    let text = check_string(state, n)?;
    let string = state.gc.intern_string(&text);
    state.stack_set(state.base + n, Val::Str(string));
    Ok(string)
}

fn bytes_of(state: &LuaState, string: GcRef<LuaString>) -> &[u8] {
    state
        .gc
        .string_arena
        .get(string)
        .map_or(b"".as_slice(), LuaString::data)
}

/// A part of the source string and the captures in it.
struct Match {
    start: usize,
    end: usize,
    captures: Vec<Capture>,
}

impl Match {
    /// PUC-Rio's `push_onecapture`: a capture, or the whole match if there is none.
    fn capture(
        &self,
        state: &mut LuaState,
        source: GcRef<LuaString>,
        index: usize,
    ) -> LuaResult<Val> {
        let (start, end) = match self.captures.get(index) {
            None if index == 0 => (self.start, self.end),
            None => return Err(library_error("invalid capture index")),
            Some(capture) => match capture.len {
                CaptureLen::Finished(len) => (capture.start, capture.start + len),
                CaptureLen::Unfinished => return Err(library_error("unfinished capture")),
                #[allow(clippy::cast_precision_loss)]
                CaptureLen::Position => return Ok(Val::Num((capture.start + 1) as f64)),
            },
        };
        let text = state
            .gc
            .intern_string_subslice(source, start, end)
            .ok_or_else(|| library_error("invalid capture index"))?;
        Ok(Val::Str(text))
    }

    /// Pushes all captures, or the whole match if there are none.
    fn push(&self, state: &mut LuaState, source: GcRef<LuaString>) -> LuaResult<u32> {
        let count = self.captures.len().max(1);
        state.ensure_stack(state.top + count);
        for index in 0..count {
            let value = self.capture(state, source, index)?;
            state.push(value);
        }
        Ok(count as u32)
    }
}

/// Matches `pattern` at `start` or, unless `anchored`, at the first place after it.
fn first_match(
    source: &[u8],
    pattern: &[u8],
    start: usize,
    anchored: bool,
) -> LuaResult<Option<Match>> {
    let mut start = start;
    while start <= source.len() {
        let mut matcher = MatchState::new(source, pattern);
        if let Some(end) = matcher.match_(start, 0)? {
            return Ok(Some(Match {
                start,
                end,
                captures: matcher.captures,
            }));
        }
        if anchored {
            break;
        }
        start += 1;
    }
    Ok(None)
}

/// The pattern without the anchor at its start, and whether it has one.
fn split_anchor(pattern: &[u8]) -> (&[u8], bool) {
    match pattern.strip_prefix(b"^") {
        Some(rest) => (rest, true),
        None => (pattern, false),
    }
}

/// The start of a search from the argument `n`, from 0 and inside the string.
#[allow(clippy::cast_sign_loss)]
fn search_start(state: &LuaState, n: usize, length: usize) -> LuaResult<usize> {
    let start = posrelat(opt_int(state, n, 1)?, length).max(1) as usize - 1;
    Ok(start.min(length))
}

/// `string.find(s, pattern [, init [, plain]])` -- Find first match.
///
/// Returns start and end indices (1-based) plus captures, or nil.
pub fn str_find(state: &mut LuaState) -> LuaResult<u32> {
    let source = check_string_ref(state, 0)?;
    let pattern = check_string_ref(state, 1)?;
    let start = search_start(state, 2, bytes_of(state, source).len())?;
    let plain = checked_truthiness(state, arg(state, 3), BOOLEAN_TEST, None)?;

    let (text, wanted) = (bytes_of(state, source), bytes_of(state, pattern));
    let found = if plain || !wanted.iter().any(|byte| b"^$*+?.([%-".contains(byte)) {
        find_plain(&text[start..], wanted).map(|offset| Match {
            start: start + offset,
            end: start + offset + wanted.len(),
            captures: Vec::new(),
        })
    } else {
        let (wanted, anchored) = split_anchor(wanted);
        first_match(text, wanted, start, anchored)?
    };
    let Some(found) = found else {
        state.push(Val::Nil);
        return Ok(1);
    };
    #[allow(clippy::cast_precision_loss)]
    {
        state.push(Val::Num((found.start + 1) as f64));
        state.push(Val::Num(found.end as f64));
    }
    if found.captures.is_empty() {
        return Ok(2);
    }
    Ok(2 + found.push(state, source)?)
}

/// Plain substring search.
fn find_plain(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// `string.match(s, pattern [, init])` -- Extract captures from first match.
pub fn str_match(state: &mut LuaState) -> LuaResult<u32> {
    let source = check_string_ref(state, 0)?;
    let pattern = check_string_ref(state, 1)?;
    let start = search_start(state, 2, bytes_of(state, source).len())?;

    let (wanted, anchored) = split_anchor(bytes_of(state, pattern));
    let Some(found) = first_match(bytes_of(state, source), wanted, start, anchored)? else {
        state.push(Val::Nil);
        return Ok(1);
    };
    found.push(state, source)
}

// ---------------------------------------------------------------------------
// string.gmatch
// ---------------------------------------------------------------------------

/// `string.gmatch(s, pattern)` -- Returns an iterator for all matches.
///
/// We implement this by creating a Rust closure that holds state.
pub fn str_gmatch(state: &mut LuaState) -> LuaResult<u32> {
    let source = check_string_ref(state, 0)?;
    let pattern = check_string_ref(state, 1)?;

    // Store the source string and pattern as upvalues, plus the current position.
    let closure = crate::vm::closure::Closure::Rust(crate::vm::closure::RustClosure {
        func: gmatch_aux,
        upvalues: vec![Val::Str(source), Val::Str(pattern), Val::Num(0.0)],
        name: "gmatch_aux".to_string(),
        env: None,
        leaf: false,
        boundary: 0,
    });
    let closure_ref = state.gc.alloc_closure(closure);
    state.push(Val::Function(closure_ref));
    Ok(1)
}

/// Iterator function for gmatch. Upvalues: [source_string, pattern, position].
///
/// Lua 5.1 has no anchor here: a "^" at the start of the pattern is a plain character.
fn gmatch_aux(state: &mut LuaState) -> LuaResult<u32> {
    let Val::Function(closure_ref) = state.stack_get(state.call_stack[state.ci].func) else {
        return Ok(0);
    };
    let Some(crate::vm::closure::Closure::Rust(closure)) = state.gc.closures.get(closure_ref)
    else {
        return Ok(0);
    };
    let [Val::Str(source), Val::Str(pattern), Val::Num(position)] = closure.upvalues[..] else {
        return Ok(0);
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let position = position as usize;

    let (text, wanted) = (bytes_of(state, source), bytes_of(state, pattern));
    let Some(found) = first_match(text, wanted, position, false)? else {
        return Ok(0);
    };
    // Go on by at least one character after an empty match.
    let next = found.end + usize::from(found.end == found.start);
    if let Some(crate::vm::closure::Closure::Rust(closure)) = state.gc.closures.get_mut(closure_ref)
    {
        #[allow(clippy::cast_precision_loss)]
        {
            closure.upvalues[2] = Val::Num(next as f64);
        }
    }
    found.push(state, source)
}

// ---------------------------------------------------------------------------
// string.gsub
// ---------------------------------------------------------------------------

/// `string.gsub(s, pattern, repl [, n])` -- Global substitution.
///
/// `repl` can be a string, table, or function.
pub fn str_gsub(state: &mut LuaState) -> LuaResult<u32> {
    let source = check_string_ref(state, 0)?;
    let pattern = check_string_ref(state, 1)?;
    let length = bytes_of(state, source).len();
    #[allow(clippy::cast_possible_wrap)]
    let limit = opt_int(state, 3, length as i64 + 1)?;
    let replacement = match arg(state, 2) {
        Val::Num(_) => Val::Str(check_string_ref(state, 2)?),
        value @ (Val::Str(_) | Val::Function(_) | Val::Table(_)) => value,
        _ => return Err(arg_error(state, 3, "string/function/table expected")),
    };

    let mut result = Vec::new();
    let mut position = 0usize;
    let mut count = 0_i64;
    while count < limit {
        let (wanted, anchored) = split_anchor(bytes_of(state, pattern));
        // One place at a time: the characters between the matches stay.
        let found = first_match(bytes_of(state, source), wanted, position, true)?;
        let end = found.as_ref().map(|found| found.end);
        if let Some(found) = found {
            count += 1;
            append_replacement(state, source, &found, replacement, &mut result)?;
        }
        match end {
            Some(end) if end > position => position = end,
            _ if position < length => {
                result.push(bytes_of(state, source)[position]);
                position += 1;
            }
            _ => break,
        }
        if anchored {
            break;
        }
    }
    result.extend_from_slice(&bytes_of(state, source)[position..]);

    let text = state.gc.intern_string(&result);
    state.push(Val::Str(text));
    #[allow(clippy::cast_precision_loss)]
    state.push(Val::Num(count as f64));
    Ok(2)
}

/// Appends what `string.gsub` puts in the place of a match. PUC-Rio's `add_value`.
fn append_replacement(
    state: &mut LuaState,
    source: GcRef<LuaString>,
    found: &Match,
    replacement: Val,
    result: &mut Vec<u8>,
) -> LuaResult<()> {
    let value = match replacement {
        Val::Str(text) => {
            let text = bytes_of(state, text).to_vec();
            return append_text(state, source, found, &text, result);
        }
        Val::Table(_) => {
            // Uses gettable for __index metamethod support.
            let key = found.capture(state, source, 0)?;
            state.gettable(replacement, key)?
        }
        _ => {
            let call_base = state.top;
            state.ensure_stack(call_base + LUA_MAXCAPTURES + 2);
            state.stack_set(call_base, replacement);
            state.top = call_base + 1;
            found.push(state, source)?;
            state.call_function(call_base, 1)?;
            state.top = call_base;
            state.stack_get(call_base)
        }
    };
    match value {
        Val::Nil | Val::Bool(false) => {
            result.extend_from_slice(&bytes_of(state, source)[found.start..found.end]);
        }
        Val::Str(text) => result.extend_from_slice(bytes_of(state, text)),
        Val::Num(_) => result.extend_from_slice(format!("{value}").as_bytes()),
        _ => {
            return Err(library_error(format!(
                "invalid replacement value (a {})",
                value.type_name()
            )));
        }
    }
    Ok(())
}

/// A replacement text with its captures "%0" to "%9". PUC-Rio's `add_s`.
fn append_text(
    state: &mut LuaState,
    source: GcRef<LuaString>,
    found: &Match,
    text: &[u8],
    result: &mut Vec<u8>,
) -> LuaResult<()> {
    let mut bytes = text.iter();
    while let Some(&byte) = bytes.next() {
        if byte != b'%' {
            result.push(byte);
            continue;
        }
        match bytes.next() {
            // The end of the C string.
            None => result.push(0),
            Some(b'0') => {
                result.extend_from_slice(&bytes_of(state, source)[found.start..found.end]);
            }
            Some(digit) if digit.is_ascii_digit() => {
                match found.capture(state, source, usize::from(digit - b'1'))? {
                    Val::Str(text) => result.extend_from_slice(bytes_of(state, text)),
                    value => result.extend_from_slice(format!("{value}").as_bytes()),
                }
            }
            Some(&other) => result.push(other),
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// string.dump (stub)
// ---------------------------------------------------------------------------

/// `string.dump(function)` -- Serializes a function to a binary string.
///
/// Stub: not yet implemented (requires bytecode serialization).
pub fn str_dump(state: &mut LuaState) -> LuaResult<u32> {
    let func_val = arg(state, 0);
    let Val::Function(closure_ref) = func_val else {
        return Err(type_error(state, 0, "function"));
    };

    // Get the Proto from the closure (must be a Lua closure).
    let proto = {
        let Some(closure) = state.gc.closures.get(closure_ref) else {
            return Err(library_error("unable to dump given function"));
        };
        match closure {
            crate::vm::closure::Closure::Lua(lua_cl) => {
                crate::vm::proto::ProtoRef::clone(&lua_cl.proto)
            }
            crate::vm::closure::Closure::Rust(_) => {
                return Err(library_error("unable to dump given function"));
            }
        }
    };

    // Dump with the string arena (patched Proto from a live closure).
    let bytes = crate::vm::dump::dump(&proto, Some(&state.gc.string_arena), false);

    // Intern the result bytes as a Lua string.
    let str_ref = state.gc.intern_string(&bytes);
    state.push(Val::Str(str_ref));
    Ok(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::error::LuaError;
    use crate::vm::table::Table;

    fn string_val(state: &mut LuaState, value: &str) -> Val {
        Val::Str(state.gc.intern_string(value.as_bytes()))
    }

    fn bytes_val(state: &mut LuaState, value: &[u8]) -> Val {
        Val::Str(state.gc.intern_string(value))
    }

    fn decode_bytes(state: &LuaState, value: Val) -> Vec<u8> {
        match value {
            Val::Str(string_ref) => state
                .gc
                .string_arena
                .get(string_ref)
                .map(|s| s.data().to_vec())
                .expect("missing string ref"),
            other => panic!("expected string, got {other:?}"),
        }
    }

    fn decode_string(state: &LuaState, value: Val) -> String {
        String::from_utf8_lossy(&decode_bytes(state, value)).into_owned()
    }

    fn runtime_message(err: LuaError) -> String {
        match err {
            LuaError::Runtime(err) => err.message,
            other => panic!("expected runtime error, got {other:?}"),
        }
    }

    fn set_args(state: &mut LuaState, args: &[Val]) {
        state.base = 0;
        state.call_stack[state.ci].base = 0;
        state.top = 0;
        state.ensure_stack(args.len());
        for (idx, arg) in args.iter().enumerate() {
            state.stack_set(idx, *arg);
        }
        state.top = args.len();
    }

    #[test]
    fn sub_and_rep_handle_boundaries_and_size_limit() {
        let mut state = LuaState::new();

        let abcdef = string_val(&mut state, "abcdef");
        let sub_args = [abcdef, Val::Num(-2.0), Val::Num(-1.0)];
        set_args(&mut state, &sub_args);
        let result_start = state.top;
        assert_eq!(str_sub(&mut state).expect("string.sub failed"), 1);
        assert_eq!(decode_string(&state, state.stack_get(result_start)), "ef");

        let empty_args = [abcdef, Val::Num(10.0), Val::Num(20.0)];
        set_args(&mut state, &empty_args);
        let result_start = state.top;
        assert_eq!(str_sub(&mut state).expect("string.sub failed"), 1);
        assert_eq!(decode_string(&state, state.stack_get(result_start)), "");

        let x = string_val(&mut state, "x");
        let rep_args = [x, Val::Num((MAX_STRING_SIZE as f64) + 1.0)];
        set_args(&mut state, &rep_args);
        let err = str_rep(&mut state).expect_err("string.rep should fail on overflow");
        assert_eq!(runtime_message(err), "string length overflow");
    }

    #[test]
    fn format_handles_q_escaping_and_raw_byte_precision() {
        let mut state = LuaState::new();

        let q_format = string_val(&mut state, "%q");
        let q_value = bytes_val(&mut state, b"a\0\r\n\"\\");
        let q_args = [q_format, q_value];
        set_args(&mut state, &q_args);
        let result_start = state.top;
        assert_eq!(str_format(&mut state).expect("string.format failed"), 1);
        assert_eq!(
            decode_bytes(&state, state.stack_get(result_start)),
            b"\"a\\000\\r\\\n\\\"\\\\\""
        );

        let s_format = string_val(&mut state, "%.2s");
        let s_value = bytes_val(&mut state, &[0xed, 0xa0, 0x80]);
        let s_args = [s_format, s_value];
        set_args(&mut state, &s_args);
        let result_start = state.top;
        assert_eq!(str_format(&mut state).expect("string.format failed"), 1);
        assert_eq!(
            decode_bytes(&state, state.stack_get(result_start)),
            vec![0xed, 0xa0]
        );
    }

    #[test]
    fn format_integer_precision_is_the_minimum_number_of_digits() {
        // Expected values: C printf.
        let cases = [
            ("%.2x", 0.0, "00"),
            ("%.2x", 10.0, "0a"),
            ("%.2X", 171.0, "AB"),
            ("%.2x", 4096.0, "1000"),
            ("%.3d", 7.0, "007"),
            ("%.3d", -7.0, "-007"),
            ("%.2i", 5.0, "05"),
            ("%.2u", 5.0, "05"),
            ("%.2o", 7.0, "07"),
            ("%5.3d", 7.0, "  007"),
            ("%-5.2x", 10.0, "0a   "),
            ("%05.3d", 7.0, "  007"),
            ("%05d", 7.0, "00007"),
            ("%+.3d", 7.0, "+007"),
            ("%-6.3d", -7.0, "-007  "),
            ("%.0d", 0.0, ""),
            ("%.d", 0.0, ""),
            ("%.0x", 0.0, ""),
            ("%3.0d", 0.0, "   "),
            ("%+.0d", 0.0, "+"),
            ("%.0d", 5.0, "5"),
            ("%#.4x", 10.0, "0x000a"),
            ("%#x", 0.0, "0"),
            ("%#.3o", 8.0, "010"),
            ("%#.0o", 0.0, "0"),
        ];
        for (format, value, expected) in cases {
            let mut state = LuaState::new();
            let args = [string_val(&mut state, format), Val::Num(value)];
            set_args(&mut state, &args);
            let result_start = state.top;
            assert_eq!(str_format(&mut state).expect("string.format failed"), 1);
            assert_eq!(
                decode_string(&state, state.stack_get(result_start)),
                expected,
                "{format} of {value}"
            );
        }
    }

    #[test]
    fn find_plain_empty_pattern_returns_empty_range_from_init() {
        let mut state = LuaState::new();

        let haystack = string_val(&mut state, "abc");
        let needle = string_val(&mut state, "");
        let args = [haystack, needle, Val::Num(3.0), Val::Bool(true)];
        set_args(&mut state, &args);
        let result_start = state.top;
        assert_eq!(str_find(&mut state).expect("string.find failed"), 2);
        assert_eq!(state.stack_get(result_start), Val::Num(3.0));
        assert_eq!(state.stack_get(result_start + 1), Val::Num(2.0));
    }

    #[test]
    fn match_supports_frontier_and_backreference_patterns() {
        let mut state = LuaState::new();

        let frontier_source = string_val(&mut state, "!foo bar");
        let frontier_pattern = string_val(&mut state, "%f[%a]foo");
        let frontier_args = [frontier_source, frontier_pattern];
        set_args(&mut state, &frontier_args);
        let result_start = state.top;
        assert_eq!(str_match(&mut state).expect("string.match failed"), 1);
        assert_eq!(decode_string(&state, state.stack_get(result_start)), "foo");

        let backref_source = string_val(&mut state, "one one");
        let backref_pattern = string_val(&mut state, "(%a+)%s+%1");
        let backref_args = [backref_source, backref_pattern];
        set_args(&mut state, &backref_args);
        let result_start = state.top;
        assert_eq!(str_match(&mut state).expect("string.match failed"), 1);
        assert_eq!(decode_string(&state, state.stack_get(result_start)), "one");
    }

    #[test]
    fn gsub_advances_through_empty_matches_with_position_captures() {
        let mut state = LuaState::new();

        let source = string_val(&mut state, "ab");
        let pattern = string_val(&mut state, "()");
        let replacement = string_val(&mut state, "<%1>");
        let args = [source, pattern, replacement];
        set_args(&mut state, &args);
        let result_start = state.top;
        assert_eq!(str_gsub(&mut state).expect("string.gsub failed"), 2);
        assert_eq!(
            decode_string(&state, state.stack_get(result_start)),
            "<1>a<2>b<3>"
        );
        assert_eq!(state.stack_get(result_start + 1), Val::Num(3.0));
    }

    #[test]
    fn gsub_table_replacement_uses_falsey_fallback_to_original_match() {
        let mut state = LuaState::new();
        let replacements = state.gc.alloc_table(Table::new());
        let cat = string_val(&mut state, "cat");
        let dog = string_val(&mut state, "dog");
        let wolf = string_val(&mut state, "wolf");
        {
            let table = state
                .gc
                .tables
                .get_mut(replacements)
                .expect("missing table");
            table
                .raw_set(cat, Val::Bool(false), &state.gc.string_arena)
                .expect("raw_set failed");
            table
                .raw_set(dog, wolf, &state.gc.string_arena)
                .expect("raw_set failed");
        }

        let source = string_val(&mut state, "cat dog");
        let pattern = string_val(&mut state, "(%a+)");
        let args = [source, pattern, Val::Table(replacements)];
        set_args(&mut state, &args);
        let result_start = state.top;
        assert_eq!(str_gsub(&mut state).expect("string.gsub failed"), 2);
        assert_eq!(
            decode_string(&state, state.stack_get(result_start)),
            "cat wolf"
        );
        assert_eq!(state.stack_get(result_start + 1), Val::Num(2.0));
    }

    #[test]
    fn gsub_rejects_invalid_capture_references() {
        let mut state = LuaState::new();

        let source = string_val(&mut state, "abc");
        let pattern = string_val(&mut state, "a");
        let replacement = string_val(&mut state, "%2");
        let args = [source, pattern, replacement];
        set_args(&mut state, &args);
        let err = str_gsub(&mut state).expect_err("string.gsub should reject %2");
        assert_eq!(runtime_message(err), "invalid capture index");
    }
}
