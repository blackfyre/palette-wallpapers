//! Output discovery and persistent identity (spec `output-identity`, handover FR-03, §4.4).
//!
//! Discovery reads DRM connectors from sysfs. On cosmic-comp the Wayland output name equals the
//! DRM connector name (`DP-1`, `eDP-1`, `HDMI-A-1`), which is also the key cosmic-bg uses.
//! A Wayland-based discovery replaces this once the renderer owner exists (G1).

use std::path::Path;

use crate::state::{MAX_RETAINED_OUTPUTS, OutputRec, OverridesRec, State};

/// Bound on metadata strings, in code points (handover §4.4).
const MAX_META_CHARS: usize = 120;

/// One connected display as discovered.
#[derive(Clone, PartialEq, Eq)]
pub struct Detected {
    /// Connector name, such as `DP-1`.
    pub connector: String,
    /// Make (EDID manufacturer ID).
    pub make: Option<String>,
    /// Model (EDID monitor name).
    pub model: Option<String>,
    /// Serial (EDID serial string or number). Never logged.
    pub serial: Option<String>,
}

impl std::fmt::Debug for Detected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Detected")
            .field("connector", &self.connector)
            .field("make", &self.make)
            .field("model", &self.model)
            .field("serial", &self.serial.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

/// A connected output with its resolved identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connected {
    /// Output ID.
    pub id: String,
    /// Discovered metadata.
    pub detected: Detected,
    /// False when persistence capacity was exhausted: the ID lives for this session only.
    pub persistent: bool,
}

/// Reads connected DRM connectors from `drm_dir` (normally `/sys/class/drm`).
#[must_use]
pub fn discover(drm_dir: &Path) -> Vec<Detected> {
    let Ok(dir) = std::fs::read_dir(drm_dir) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for item in dir.flatten() {
        let name = item.file_name();
        let Some(name) = name.to_str() else { continue };
        // `card1-DP-1` → `DP-1`. Render nodes and bare cards have no dash after `card<N>`.
        let Some(rest) = name.strip_prefix("card") else {
            continue;
        };
        let Some((index, connector)) = rest.split_once('-') else {
            continue;
        };
        if index.is_empty() || !index.bytes().all(|b| b.is_ascii_digit()) || connector.is_empty() {
            continue;
        }
        let path = item.path();
        let status = std::fs::read_to_string(path.join("status")).unwrap_or_default();
        if status.trim() != "connected" {
            continue;
        }
        let edid = read_bounded(&path.join("edid"), 32 * 1024).unwrap_or_default();
        let (make, model, serial) = parse_edid(&edid);
        found.push(Detected {
            connector: bound(connector).unwrap_or_default(),
            make,
            model,
            serial,
        });
    }
    found.retain(|d| !d.connector.is_empty());
    found.sort_by(|a, b| a.connector.cmp(&b.connector));
    found.dedup_by(|a, b| a.connector == b.connector);
    found
}

fn read_bounded(path: &Path, max: u64) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut out = Vec::new();
    std::fs::File::open(path)?.take(max).read_to_end(&mut out)?;
    Ok(out)
}

/// Normalises a metadata string: controls become spaces, trimmed, at most 120 code points.
fn bound(value: &str) -> Option<String> {
    let cleaned: String = value
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let trimmed: String = cleaned.trim().chars().take(MAX_META_CHARS).collect();
    let trimmed = trimmed.trim_end().to_owned();
    (!trimmed.is_empty()).then_some(trimmed)
}

/// Extracts make, model and serial from an EDID base block. Invalid data yields `None`s.
#[must_use]
pub fn parse_edid(edid: &[u8]) -> (Option<String>, Option<String>, Option<String>) {
    const HEADER: [u8; 8] = [0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0];
    let Some(block) = edid.get(..128) else {
        return (None, None, None);
    };
    if block[..8] != HEADER || block.iter().fold(0u8, |a, b| a.wrapping_add(*b)) != 0 {
        return (None, None, None);
    }
    let id = u16::from_be_bytes([block[8], block[9]]);
    let letter = |shift: u16| {
        let v = ((id >> shift) & 0x1f) as u8;
        (1..=26).contains(&v).then(|| char::from(b'A' + v - 1))
    };
    let make = match (letter(10), letter(5), letter(0)) {
        (Some(a), Some(b), Some(c)) => Some(format!("{a}{b}{c}")),
        _ => None,
    };
    let mut model = None;
    let mut serial = None;
    for offset in [54usize, 72, 90, 108] {
        let d = &block[offset..offset + 18];
        if d[0] != 0 || d[1] != 0 {
            continue;
        }
        let text = || {
            let raw = &d[5..18];
            let end = raw.iter().position(|b| *b == b'\n').unwrap_or(raw.len());
            let s: String = raw[..end]
                .iter()
                .map(|b| if b.is_ascii() { char::from(*b) } else { ' ' })
                .collect();
            bound(&s)
        };
        match d[3] {
            0xfc => model = text(),
            0xff => serial = text(),
            _ => {}
        }
    }
    if serial.is_none() {
        let number = u32::from_le_bytes([block[12], block[13], block[14], block[15]]);
        if number != 0 {
            serial = Some(number.to_string());
        }
    }
    (make, model, serial)
}

fn compatible(a: &Option<String>, b: &Option<String>) -> bool {
    match (a, b) {
        (Some(x), Some(y)) => x == y,
        _ => true,
    }
}

fn meta_compatible(rec: &OutputRec, d: &Detected) -> bool {
    compatible(&rec.make, &d.make) && compatible(&rec.model, &d.model)
}

/// Result of matching discovered outputs against retained records.
#[derive(Debug, PartialEq, Eq)]
pub struct Matched {
    /// Connected outputs in connector order.
    pub connected: Vec<Connected>,
    /// Whether `state.outputs` changed.
    pub changed: bool,
}

/// Matches discovered outputs to retained records, updates their metadata, creates records for
/// new outputs and applies the retention rules. `new_id` makes fresh output IDs.
pub fn reconcile(
    state: &mut State,
    detected: &[Detected],
    mut new_id: impl FnMut() -> String,
) -> Matched {
    let before = state.outputs.clone();
    let mut taken = vec![false; state.outputs.len()];
    let mut assigned: Vec<Option<usize>> = vec![None; detected.len()];

    // 1. Unique nonempty serial with compatible make and model.
    for (i, d) in detected.iter().enumerate() {
        let Some(serial) = &d.serial else { continue };
        if detected
            .iter()
            .filter(|o| o.serial.as_ref() == Some(serial))
            .count()
            != 1
        {
            continue;
        }
        let candidates: Vec<usize> = (0..state.outputs.len())
            .filter(|&r| !taken[r])
            .filter(|&r| {
                state.outputs[r].serial.as_ref() == Some(serial)
                    && meta_compatible(&state.outputs[r], d)
            })
            .collect();
        if let [r] = candidates[..] {
            taken[r] = true;
            assigned[i] = Some(r);
        }
    }
    // 2. Connector plus compatible metadata, exactly one candidate, and not ambiguous: an output
    //    without a serial whose make and model another connected output shares cannot be told
    //    apart, so it is new.
    for (i, d) in detected.iter().enumerate() {
        if assigned[i].is_some() {
            continue;
        }
        if d.serial.is_none()
            && detected.iter().enumerate().any(|(j, o)| {
                j != i && o.serial.is_none() && o.make == d.make && o.model == d.model
            })
        {
            continue;
        }
        let candidates: Vec<usize> = (0..state.outputs.len())
            .filter(|&r| !taken[r])
            .filter(|&r| {
                let rec = &state.outputs[r];
                rec.connector == d.connector && meta_compatible(rec, d) && rec.serial == d.serial
            })
            .collect();
        if let [r] = candidates[..] {
            taken[r] = true;
            assigned[i] = Some(r);
        }
    }

    for (i, d) in detected.iter().enumerate() {
        if let Some(r) = assigned[i] {
            let rec = &mut state.outputs[r];
            rec.connector.clone_from(&d.connector);
            rec.make.clone_from(&d.make);
            rec.model.clone_from(&d.model);
            rec.serial.clone_from(&d.serial);
        }
    }

    // Clean inactive empty records before adding new ones.
    let active: Vec<String> = assigned
        .iter()
        .flatten()
        .map(|&r| state.outputs[r].id.clone())
        .collect();
    state
        .outputs
        .retain(|o| active.contains(&o.id) || o.overrides != OverridesRec::default());

    let mut connected = Vec::with_capacity(detected.len());
    for (i, d) in detected.iter().enumerate() {
        if let Some(r) = assigned[i] {
            connected.push(Connected {
                id: before_id(&before, r),
                detected: d.clone(),
                persistent: true,
            });
            continue;
        }
        let id = new_id();
        let persistent = state.outputs.len() < MAX_RETAINED_OUTPUTS;
        if persistent {
            state.outputs.push(OutputRec {
                id: id.clone(),
                connector: d.connector.clone(),
                make: d.make.clone(),
                model: d.model.clone(),
                serial: d.serial.clone(),
                overrides: OverridesRec::default(),
            });
        }
        connected.push(Connected {
            id,
            detected: d.clone(),
            persistent,
        });
    }
    let changed = state.outputs != before;
    Matched { connected, changed }
}

fn before_id(before: &[OutputRec], r: usize) -> String {
    before[r].id.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn det(c: &str, make: &str, model: &str, serial: Option<&str>) -> Detected {
        Detected {
            connector: c.into(),
            make: Some(make.into()),
            model: Some(model.into()),
            serial: serial.map(Into::into),
        }
    }

    fn ids() -> impl FnMut() -> String {
        let mut n = 0u32;
        move || {
            n += 1;
            format!("00000000-0000-4000-8000-{n:012}")
        }
    }

    fn with_override(state: &mut State, id: &str) {
        let rec = state.outputs.iter_mut().find(|o| o.id == id).unwrap();
        rec.overrides.fps = Some(5);
    }

    #[test]
    fn same_monitor_different_port_keeps_id() {
        let mut s = State::default();
        let mut next_id = ids();
        let first = reconcile(
            &mut s,
            &[det("DP-1", "DEL", "U2720Q", Some("ABC"))],
            &mut next_id,
        );
        let id = first.connected[0].id.clone();
        with_override(&mut s, &id);
        let second = reconcile(
            &mut s,
            &[det("DP-2", "DEL", "U2720Q", Some("ABC"))],
            &mut next_id,
        );
        assert_eq!(second.connected[0].id, id);
        assert_eq!(s.outputs[0].connector, "DP-2");
        assert_eq!(s.outputs[0].overrides.fps, Some(5));
    }

    #[test]
    fn no_serial_same_connector_keeps_id() {
        let mut s = State::default();
        let mut next_id = ids();
        let id = reconcile(&mut s, &[det("HDMI-A-1", "GSM", "LG", None)], &mut next_id).connected
            [0]
        .id
        .clone();
        with_override(&mut s, &id);
        let again = reconcile(&mut s, &[det("HDMI-A-1", "GSM", "LG", None)], &mut next_id);
        assert_eq!(again.connected[0].id, id);
        assert!(!again.changed);
    }

    #[test]
    fn two_identical_serialless_monitors_are_new_and_old_profiles_stay() {
        let mut s = State::default();
        let mut next_id = ids();
        let a = reconcile(&mut s, &[det("DP-1", "DEL", "P24", None)], &mut next_id).connected[0]
            .id
            .clone();
        with_override(&mut s, &a);
        let pair = [
            det("DP-1", "DEL", "P24", None),
            det("DP-2", "DEL", "P24", None),
        ];
        let m = reconcile(&mut s, &pair, &mut next_id);
        assert!(
            m.connected.iter().all(|c| c.id != a),
            "overrides are not transferred"
        );
        assert!(
            s.outputs
                .iter()
                .any(|o| o.id == a && o.overrides.fps == Some(5)),
            "old profile kept"
        );
    }

    #[test]
    fn conflicting_metadata_is_new() {
        let mut s = State::default();
        let mut next_id = ids();
        let a = reconcile(&mut s, &[det("DP-1", "DEL", "P24", None)], &mut next_id).connected[0]
            .id
            .clone();
        with_override(&mut s, &a);
        let m = reconcile(&mut s, &[det("DP-1", "GSM", "LG", None)], &mut next_id);
        assert_ne!(m.connected[0].id, a);
    }

    #[test]
    fn empty_disconnected_records_are_cleaned() {
        let mut s = State::default();
        let mut next_id = ids();
        reconcile(
            &mut s,
            &[det("DP-1", "DEL", "P24", Some("1"))],
            &mut next_id,
        );
        reconcile(&mut s, &[], &mut next_id);
        assert!(s.outputs.is_empty());
    }

    #[test]
    fn sixty_fifth_profile_is_ephemeral() {
        let mut s = State::default();
        let mut next_id = ids();
        for n in 0..64 {
            let d = det(&format!("DP-{n}"), "DEL", "P24", Some(&n.to_string()));
            let id = reconcile(&mut s, &[d], &mut next_id).connected[0]
                .id
                .clone();
            with_override(&mut s, &id);
        }
        assert_eq!(s.outputs.len(), 64);
        let m = reconcile(
            &mut s,
            &[det("DP-99", "DEL", "P24", Some("new"))],
            &mut next_id,
        );
        assert!(!m.connected[0].persistent);
        assert_eq!(s.outputs.len(), 64, "nonempty overrides are not evicted");
    }

    fn edid(name: &str, serial: Option<&str>, number: u32) -> Vec<u8> {
        let mut b = vec![0u8; 128];
        b[..8].copy_from_slice(&[0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0]);
        // "DEL": D=4, E=5, L=12.
        let id: u16 = (4 << 10) | (5 << 5) | 12;
        b[8..10].copy_from_slice(&id.to_be_bytes());
        b[12..16].copy_from_slice(&number.to_le_bytes());
        let mut put = |offset: usize, tag: u8, text: &str| {
            b[offset + 3] = tag;
            let mut t = text.as_bytes().to_vec();
            t.push(b'\n');
            t.resize(13, b' ');
            b[offset + 5..offset + 18].copy_from_slice(&t);
        };
        put(54, 0xfc, name);
        if let Some(s) = serial {
            put(72, 0xff, s);
        }
        let sum = b[..127].iter().fold(0u8, |a, x| a.wrapping_add(*x));
        b[127] = 0u8.wrapping_sub(sum);
        b
    }

    #[test]
    fn edid_fields() {
        let (make, model, serial) = parse_edid(&edid("DELL U2720Q", Some("XYZ123"), 7));
        assert_eq!(make.as_deref(), Some("DEL"));
        assert_eq!(model.as_deref(), Some("DELL U2720Q"));
        assert_eq!(serial.as_deref(), Some("XYZ123"));
        let (_, _, numeric) = parse_edid(&edid("X", None, 42));
        assert_eq!(numeric.as_deref(), Some("42"));
        let mut bad = edid("X", None, 1);
        bad[20] ^= 1;
        assert_eq!(parse_edid(&bad), (None, None, None), "checksum");
        assert_eq!(parse_edid(&[1, 2, 3]), (None, None, None));
    }

    #[test]
    fn discover_reads_connected_connectors_only() {
        let dir = std::env::temp_dir().join(format!("pw-drm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (name, status) in [
            ("card1-DP-1", "connected\n"),
            ("card1-HDMI-A-1", "disconnected\n"),
            ("renderD128", ""),
        ] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
            std::fs::write(dir.join(name).join("status"), status).unwrap();
        }
        std::fs::write(
            dir.join("card1-DP-1").join("edid"),
            edid("P24", Some("S1"), 0),
        )
        .unwrap();
        let found = discover(&dir);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].connector, "DP-1");
        assert_eq!(found[0].serial.as_deref(), Some("S1"));
        assert!(!format!("{:?}", found[0]).contains("S1"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
