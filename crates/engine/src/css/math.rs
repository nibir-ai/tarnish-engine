//! Evaluate expressions independent of the containing block. Percentages
//! that still need layout information stay unresolved.
use super::Units;
use cssparser::{ParseError, Parser, Token};

type Value = Result<f32, ParseError<()>>;

pub(super) fn pixels(units: Units, value: &str) -> Option<f32> {
    if value.len() > 2048 {
        return None;
    }
    let mut p = Parser::new(value);
    let result = atom(&mut p, units, 0).ok()?;
    p.expect_exhausted().ok()?;
    Some(result.clamp(-100_000., 100_000.))
}

fn atom(p: &mut Parser, u: Units, depth: u8) -> Value {
    if depth >= 12 {
        return Err(ParseError::unexpected_token());
    }
    let value = match p.next()?.clone() {
        Token::Number { value, .. } => value,
        Token::Dimension { value, unit, .. } => {
            value * u.factor(&unit).ok_or_else(ParseError::unexpected_token)?
        }
        Token::ParenthesisBlock => p.parse_nested_block(|p| sum(p, u, depth + 1))?,
        Token::Function(name) => p.parse_nested_block(|p| {
            let first = sum(p, u, depth + 1)?;
            match &*name {
                "calc" => Ok(first),
                "min" | "max" => {
                    let mut result = first;
                    while !p.is_exhausted() {
                        p.expect_comma()?;
                        let next = sum(p, u, depth + 1)?;
                        result = if &*name == "min" {
                            result.min(next)
                        } else {
                            result.max(next)
                        };
                    }
                    Ok(result)
                }
                "clamp" => {
                    p.expect_comma()?;
                    let preferred = sum(p, u, depth + 1)?;
                    p.expect_comma()?;
                    let upper = sum(p, u, depth + 1)?;
                    Ok(first.max(preferred.min(upper)))
                }
                _ => Err(ParseError::unexpected_token()),
            }
        })?,
        _ => return Err(ParseError::unexpected_token()),
    };
    if value.is_finite() {
        Ok(value)
    } else {
        Err(ParseError::unexpected_token())
    }
}

fn sum(p: &mut Parser, u: Units, depth: u8) -> Value {
    let mut result = 0.;
    let mut term = atom(p, u, depth)?;
    while let Ok(op) = p.try_parse(|p| match *p.next()? {
        Token::Delim(c @ ('+' | '-' | '*' | '/')) => Ok(c),
        _ => Err(ParseError::<()>::unexpected_token()),
    }) {
        let rhs = atom(p, u, depth)?;
        match op {
            '*' => term *= rhs,
            '/' if rhs != 0. => term /= rhs,
            '+' | '-' => {
                result += term;
                term = if op == '-' { -rhs } else { rhs };
            }
            _ => return Err(ParseError::unexpected_token()),
        }
    }
    Ok(result + term)
}
