//! Local diagnostics (spec `local-diagnostics`). Lines go to standard error, which the user
//! systemd unit sends to the journal. Callers pass only event names, contract codes and
//! counts: the API takes `&str` pairs, and no call site passes a path, serial or manifest text.

/// Writes one structured line: `palette-wallpapers event=<name> key=value …`.
pub fn log(event: &str, fields: &[(&str, &str)]) {
    eprintln!("{}", line(event, fields));
}

fn line(event: &str, fields: &[(&str, &str)]) -> String {
    let mut out = format!("palette-wallpapers event={}", clean(event));
    for (k, v) in fields {
        out.push(' ');
        out.push_str(&clean(k));
        out.push('=');
        out.push_str(&clean(v));
    }
    out
}

/// Keeps only a conservative character set and bounds the length, so that even a mistaken
/// caller cannot write a full path or multi-line text.
fn clean(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        .take(64)
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn values_are_restricted() {
        let l = super::line(
            "import.failed",
            &[("code", "InvalidPath /home/u/secret.png\nX")],
        );
        assert_eq!(
            l,
            "palette-wallpapers event=import.failed code=InvalidPathhomeusecret.pngX"
        );
        assert!(!l.contains('/'));
        assert!(!l.contains('\n'));
    }
}
