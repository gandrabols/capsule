//! The calculator in Tools: + − × ÷, ^, %, parentheses; comma or dot for decimals.
//! "200 + 15%" is 230 and "200 − 15%" is 170, as on any pocket calculator; elsewhere "15%" is 0.15.

pub fn eval(s: &str) -> Option<f64> {
    let t: Vec<char> = s.chars().filter(|c| !c.is_whitespace() && *c != '\u{a0}' && *c != '\u{202f}').map(|c| match c { '×' | 'x' | 'х' | '·' | '*' => '*', '÷' | ':' | '/' => '/', '−' | '–' => '-', ',' => '.', c => c }).collect();
    if t.is_empty() { return None }
    let mut p = P { t, i: 0 };
    let v = p.sum()?;
    if p.i != p.t.len() || !v.is_finite() { return None }
    // a bare number is not a sum to show
    if !p.t.iter().any(|c| "+-*/^%()".contains(*c)) { return None }
    Some(v)
}

struct P { t: Vec<char>, i: usize }
impl P {
    fn peek(&self) -> Option<char> { self.t.get(self.i).copied() }
    fn sum(&mut self) -> Option<f64> {
        let mut v = self.prod()?;
        while let Some(c) = self.peek() {
            if c != '+' && c != '-' { break }
            self.i += 1;
            let (r, pct) = self.term_pct()?;
            // a percent added to or taken from something is a percent of it
            let r = if pct { v * r / 100. } else { r };
            v = if c == '+' { v + r } else { v - r };
        }
        Some(v)
    }
    /// A product that may end in %: the number before the sign, and whether it was a percent.
    fn term_pct(&mut self) -> Option<(f64, bool)> {
        let start = self.i;
        let v = self.prod()?;
        let pct = self.t.get(self.i.wrapping_sub(1)) == Some(&'%') && self.i > start && !self.t[start..self.i - 1].iter().any(|c| "*/^(".contains(*c));
        Some(if pct { (v * 100., true) } else { (v, false) })
    }
    fn prod(&mut self) -> Option<f64> {
        let mut v = self.unary()?;
        loop {
            match self.peek() {
                Some('*') => { self.i += 1; v *= self.unary()?; }
                Some('/') => { self.i += 1; let d = self.unary()?; if d == 0. { return None } v /= d; }
                // 2(3+4) and (1+2)(3+4)
                Some('(') => { v *= self.unary()?; }
                _ => return Some(v),
            }
        }
    }
    fn pow(&mut self) -> Option<f64> {
        let b = self.post()?;
        if self.peek() == Some('^') { self.i += 1; let e = self.unary()?; return Some(b.powf(e)) }
        Some(b)
    }
    fn unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some('-') => { self.i += 1; Some(-self.unary()?) }
            Some('+') => { self.i += 1; self.unary() }
            Some('√') => { self.i += 1; let v = self.unary()?; if v < 0. { None } else { Some(v.sqrt()) } }
            _ => self.pow(),
        }
    }
    fn post(&mut self) -> Option<f64> {
        let mut v = self.atom()?;
        while self.peek() == Some('%') { self.i += 1; v /= 100.; }
        Some(v)
    }
    fn atom(&mut self) -> Option<f64> {
        if self.peek() == Some('(') {
            self.i += 1;
            let v = self.sum()?;
            // a missing ")" at the very end is forgiven while typing
            if self.peek() == Some(')') { self.i += 1; } else if self.i != self.t.len() { return None }
            return Some(v)
        }
        let s = self.i;
        while self.peek().map(|c| c.is_ascii_digit() || c == '.').unwrap_or(false) { self.i += 1; }
        if s == self.i { return None }
        self.t[s..self.i].iter().collect::<String>().parse().ok()
    }
}

/// For the eye: "1 234 567,89".
pub fn show(v: f64) -> String {
    let s = plain(v);
    let (int, frac) = match s.split_once(',') { Some((a, b)) => (a.to_string(), Some(b.to_string())), None => (s.clone(), None) };
    let (neg, digits) = match int.strip_prefix('-') { Some(d) => (true, d.to_string()), None => (false, int) };
    if digits.contains('e') { return s }
    let mut g = String::new();
    for (k, c) in digits.chars().enumerate() { if k > 0 && (digits.len() - k) % 3 == 0 { g.push('\u{202f}'); } g.push(c); }
    format!("{}{}{}", if neg { "−" } else { "" }, g, frac.map(|f| format!(",{f}")).unwrap_or_default())
}
/// For the clipboard and to go on with: "1234567,89", no trailing zeros.
pub fn plain(v: f64) -> String {
    if v.abs() >= 1e15 || (v != 0. && v.abs() < 1e-9) { return format!("{v:e}").replace('.', ",") }
    // twelve significant digits at most: 0.1 + 0.2 is 0.3, and float dust never shows
    let mag = if v == 0. { 1 } else { v.abs().log10().floor() as i32 + 1 };
    let s = format!("{:.*}", (12 - mag).clamp(0, 10) as usize, v);
    let s = if s.contains('.') { s } else { format!("{s}.") };
    let s = s.trim_end_matches('0').trim_end_matches('.');
    let s = if s == "-0" { "0" } else { s };
    s.replace('.', ",")
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn sums() {
        for (q, a) in [("2+2*2", 6.), ("(2+3)^2/5", 5.), ("200+15%", 230.), ("200-15%", 170.), ("15%", 0.15), ("50*10%", 5.), ("1,5×4", 6.), ("2(3+4)", 14.), ("-3^2", -9.), ("√16+1", 5.), ("10÷4", 2.5), ("(1+2", 3.), ("100/3*3", 100.)] {
            let v = eval(q).unwrap(); assert!((v - a).abs() < 1e-9, "{q} = {v}, not {a}");
        }
        for q in ["", "12", "1/0", "2+", "abc", "(", "2**3"] { assert!(eval(q).is_none(), "{q} should be nothing"); }
        assert_eq!(show(1234567.891), "1\u{202f}234\u{202f}567,891");
        assert_eq!(plain(0.1 + 0.2), "0,3");
        assert_eq!(show(-1000.), "−1\u{202f}000");
    }
}
