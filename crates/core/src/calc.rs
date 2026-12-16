//! Small calculator, same rules as `tryCalc` in the 1.x JavaScript: digits, spaces and `+ - * / ( ) . , % ^ x × ÷` only,
//! at least one operator, `,` is a decimal point, `x` and `×` multiply, `÷` divides, `^` is a power, `5%` is 0.05.

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tok {
    Num(f64),
    Plus,
    Minus,
    Mul,
    Div,
    Pow,
    LP,
    RP,
}

fn allowed(c: char) -> bool {
    c.is_ascii_digit() || c.is_whitespace() || "+-*/().,%^x×÷".contains(c)
}

fn lex(q: &str) -> Option<Vec<Tok>> {
    let cs: Vec<char> = q.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        match c {
            ' ' | '\t' | '\n' | '\r' => i += 1,
            '0'..='9' | '.' | ',' => {
                let s = i;
                while i < cs.len() && (cs[i].is_ascii_digit() || cs[i] == '.' || cs[i] == ',') {
                    i += 1;
                }
                let txt: String = cs[s..i].iter().map(|&c| if c == ',' { '.' } else { c }).collect();
                let mut v: f64 = txt.parse().ok()?;
                if i < cs.len() && cs[i] == '%' {
                    v /= 100.0;
                    i += 1;
                }
                out.push(Tok::Num(v));
            }
            '+' => {
                // `++` is the increment operator in JavaScript: never valid here
                if i + 1 < cs.len() && cs[i + 1] == '+' {
                    return None;
                }
                out.push(Tok::Plus);
                i += 1;
            }
            '-' => {
                if i + 1 < cs.len() && cs[i + 1] == '-' {
                    return None;
                }
                out.push(Tok::Minus);
                i += 1;
            }
            'x' | '×' => {
                out.push(Tok::Mul);
                i += 1;
            }
            '/' | '÷' => {
                out.push(Tok::Div);
                i += 1;
            }
            '*' => {
                if i + 1 < cs.len() && cs[i + 1] == '*' {
                    out.push(Tok::Pow);
                    i += 2;
                } else {
                    out.push(Tok::Mul);
                    i += 1;
                }
            }
            '^' => {
                out.push(Tok::Pow);
                i += 1;
            }
            '(' => {
                out.push(Tok::LP);
                i += 1;
            }
            ')' => {
                out.push(Tok::RP);
                i += 1;
            }
            _ => return None, // a lone % or anything else is a syntax error, like in JavaScript
        }
    }
    Some(out)
}

struct P {
    t: Vec<Tok>,
    i: usize,
}

impl P {
    fn peek(&self) -> Option<Tok> {
        self.t.get(self.i).copied()
    }
    fn next(&mut self) -> Option<Tok> {
        let t = self.peek();
        self.i += 1;
        t
    }
    fn sum(&mut self) -> Option<f64> {
        let mut v = self.prod()?;
        while let Some(t) = self.peek() {
            match t {
                Tok::Plus => {
                    self.i += 1;
                    v += self.prod()?;
                }
                Tok::Minus => {
                    self.i += 1;
                    v -= self.prod()?;
                }
                _ => break,
            }
        }
        Some(v)
    }
    fn prod(&mut self) -> Option<f64> {
        let mut v = self.unary()?;
        while let Some(t) = self.peek() {
            match t {
                Tok::Mul => {
                    self.i += 1;
                    v *= self.unary()?;
                }
                Tok::Div => {
                    self.i += 1;
                    v /= self.unary()?;
                }
                _ => break,
            }
        }
        Some(v)
    }
    fn unary(&mut self) -> Option<f64> {
        match self.peek()? {
            Tok::Minus | Tok::Plus => {
                let neg = self.next()? == Tok::Minus;
                // the operand of a sign is a plain value; JavaScript: `-2 ** 2` is a syntax error
                let v = match self.peek()? {
                    Tok::Minus | Tok::Plus => self.unary()?,
                    _ => self.atom()?,
                };
                if self.peek() == Some(Tok::Pow) {
                    return None;
                }
                Some(if neg { -v } else { v })
            }
            _ => self.power(),
        }
    }
    fn power(&mut self) -> Option<f64> {
        let base = self.atom()?;
        if self.peek() == Some(Tok::Pow) {
            self.i += 1;
            // right associative; the exponent may carry a sign (2 ** -1)
            let e = match self.peek()? {
                Tok::Minus | Tok::Plus => {
                    let neg = self.next()? == Tok::Minus;
                    let v = self.power_operand()?;
                    if neg { -v } else { v }
                }
                _ => self.power_operand()?,
            };
            return Some(base.powf(e));
        }
        Some(base)
    }
    fn power_operand(&mut self) -> Option<f64> {
        self.power()
    }
    fn atom(&mut self) -> Option<f64> {
        match self.next()? {
            Tok::Num(v) => Some(v),
            Tok::LP => {
                let v = self.sum()?;
                if self.next()? != Tok::RP {
                    return None;
                }
                Some(v)
            }
            _ => None,
        }
    }
}

/// `Some(value)` when `q` is a calculation (rounded to 12 significant digits), `None` otherwise.
pub fn try_calc(q: &str) -> Option<f64> {
    if q.is_empty() || !q.chars().all(allowed) {
        return None;
    }
    // needs an operator (a leading minus does not count)
    let rest = q.trim_start();
    let rest = rest.strip_prefix('-').unwrap_or(q);
    if !rest.chars().any(|c| "+-*/^x×÷%".contains(c)) {
        return None;
    }
    let t = lex(q)?;
    let mut p = P { t, i: 0 };
    let v = p.sum()?;
    if p.i != p.t.len() || !v.is_finite() {
        return None;
    }
    // toPrecision(12)
    let s = format!("{:.11e}", v);
    s.parse::<f64>().ok()
}

/// Text the way JavaScript prints the number (what 1.x copied to the clipboard).
pub fn show(v: f64) -> String {
    let a = v.abs();
    if a != 0.0 && (a >= 1e21 || a < 1e-6) {
        // JavaScript switches to exponent form here: 9.99e+23, 1e-7
        let e = format!("{:e}", v);
        return match e.split_once('e') {
            Some((m, x)) if !x.starts_with('-') => format!("{}e+{}", m, x),
            _ => e,
        };
    }
    if v == v.trunc() {
        format!("{}", v as i128)
    } else {
        format!("{}", v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basics() {
        assert_eq!(try_calc("12*8+4"), Some(100.0));
        assert_eq!(try_calc("2^10"), Some(1024.0));
        assert_eq!(try_calc("(1+2)*3"), Some(9.0));
        assert_eq!(try_calc("1,5+1"), Some(2.5));
        assert_eq!(try_calc("50%"), Some(0.5));
        assert_eq!(try_calc("10 x 3"), Some(30.0));
        assert_eq!(try_calc("12"), None);
        assert_eq!(try_calc("-5"), None);
        assert_eq!(try_calc("abc+1"), None);
        assert_eq!(try_calc("1+"), None);
        assert_eq!(try_calc("-2^2"), None);
        assert_eq!(try_calc("0.1+0.2"), Some(0.3));
        assert_eq!(show(100.0), "100");
        assert_eq!(show(2.5), "2.5");
    }
}
