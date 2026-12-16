// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! What the source "WBS TAP" can play: the buses of the console first, then every stream of the Tap, in groups.
//!
//! A pick is one text in the scene file: `<stream>|<first channel>|<channels>` (0 channels: all of them).

use std::fs;
use std::path::Path;

use serde_json::Value;

/// The group of the console's buses. Why: it is the first one, and the default.
pub const CONSOLE: &str = "CONSOLE";
/// The group of the streams that are alone with their first word. Why: a group of one is no help.
pub const OTHER: &str = "OTHER";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    pub flow: String,
    pub first: usize,
    /// 0: all the channels of the stream.
    pub count: usize,
}

impl Pick {
    pub fn parse(s: &str) -> Option<Pick> {
        let mut p = s.split('|');
        let flow = p.next()?.to_string();
        let first = p.next().unwrap_or("0").parse().ok()?;
        let count = p.next().unwrap_or("0").parse().ok()?;
        (crate::names::safe_id(&flow) && first < 64 && count <= 8).then_some(Pick { flow, first, count })
    }
    pub fn text(&self) -> String {
        format!("{}|{}|{}", self.flow, self.first, self.count)
    }
    /// The channels that OBS gets from a stream of `channels`: at most 8, and a layout that OBS has (7 becomes 8).
    pub fn width(&self, channels: usize) -> usize {
        let left = channels.saturating_sub(self.first).max(1);
        let n = if self.count == 0 { left } else { self.count }.min(8);
        if n == 7 { 8 } else { n }
    }
}

/// One line of a list: its name and its pick.
pub type Line = (String, String);

fn line(name: String, flow: &str, first: usize, count: usize) -> Line {
    (name, Pick { flow: flow.into(), first, count }.text())
}

/// The buses of the console: MASTER, each SUB and AUX alone, then the pairs.
///
/// Why: they are there also when no Tap runs, so a scene can be made before the console is on.
pub fn console() -> Vec<Line> {
    let mut v = vec![line("MASTER".into(), "wbs-faders-master", 0, 2)];
    for (name, flow, n) in [("SUB", "wbs-faders-sub", 8), ("AUX", "wbs-faders-aux", 4)] {
        v.extend((0..n).map(|i| line(format!("{name} {}", i + 1), flow, i, 1)));
        v.extend((0..n).step_by(2).map(|i| line(format!("{name} {}-{}", i + 1, i + 2), flow, i, 2)));
    }
    v
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stream {
    pub id: String,
    pub label: String,
    pub channels: usize,
    pub group: String,
}

/// Gives the number of `k`, also as {numerator}. Why: both kinds of flow_def.json.
fn num(v: &Value, k: &str) -> Option<usize> {
    v.get(k).and_then(|x| x.as_u64()).map(|n| n as usize)
}

/// Lists every stream under `base`, also those with no ring yet, without the streams that OBS itself sends.
///
/// Why not the list of `wbs-mxl`: it lists only the streams that have a ring, and the Tap makes a ring at its first
/// want. Why not OBS's own: a source that plays what OBS sends is a feedback loop.
pub fn streams(base: &Path) -> Vec<Stream> {
    let mut v: Vec<Stream> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut doms: Vec<_> = fs::read_dir(base).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    doms.sort();
    for d in doms {
        // a domain can be a link to another one
        if !fs::canonicalize(&d).is_ok_and(|r| seen.insert(r)) {
            continue;
        }
        for p in fs::read_dir(&d).into_iter().flatten().flatten().map(|e| e.path()) {
            let Some(def) = fs::read(p.join("flow_def.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { continue };
            let s = |k: &str| def.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
            let id = if s("flow_id").is_empty() { s("id") } else { s("flow_id") };
            let label = if s("label").is_empty() { id.clone() } else { s("label") };
            let video = s("format").contains("video") || s("media_type").starts_with("video");
            if !crate::names::safe_id(&id) || video || label.starts_with("OBS ") || v.iter().any(|x| x.id == id) {
                continue;
            }
            v.push(Stream { id, label, channels: num(&def, "channel_count").unwrap_or(2).max(1), group: String::new() });
        }
    }
    // The group: the first word of the label, when two or more streams have it.
    let word = |l: &str| l.split([' ', '·', '-']).next().unwrap_or("").to_uppercase();
    let words: Vec<String> = v.iter().map(|s| word(&s.label)).collect();
    for (s, w) in v.iter_mut().zip(&words) {
        s.group = if !w.is_empty() && words.iter().filter(|x| *x == w).count() > 1 { w.clone() } else { OTHER.into() };
    }
    v.sort_by(|a, b| natural(&a.label).cmp(&natural(&b.label)));
    v
}

/// A sort key with each number as a number. Why: "LINE 10" comes after "LINE 2".
fn natural(s: &str) -> Vec<(u64, String)> {
    let mut out: Vec<(u64, String)> = Vec::new();
    for c in s.to_uppercase().chars() {
        if let Some(d) = c.to_digit(10) {
            match out.last_mut() {
                Some((n, t)) if t.is_empty() => *n = n.saturating_mul(10).saturating_add(d as u64),
                _ => out.push((d as u64, String::new())),
            }
        } else {
            match out.last_mut() {
                Some((_, t)) if !t.is_empty() => t.push(c),
                _ => out.push((u64::MAX, c.to_string())),
            }
        }
    }
    out
}

/// The groups: the console, then each group of the streams, OTHER last.
pub fn groups(v: &[Stream]) -> Vec<String> {
    let mut g: Vec<String> = v.iter().map(|s| s.group.clone()).filter(|g| g != OTHER && g != CONSOLE).collect();
    g.sort();
    g.dedup();
    g.insert(0, CONSOLE.into());
    if v.iter().any(|s| s.group == OTHER) {
        g.push(OTHER.into());
    }
    g
}

/// The lines of one group. The name leaves out the group's own word; a stream of 3 or more channels also gives its pairs.
pub fn lines(v: &[Stream], group: &str) -> Vec<Line> {
    if group == CONSOLE {
        return console();
    }
    let mut out = Vec::new();
    for s in v.iter().filter(|s| s.group == group) {
        let name = if group != OTHER && s.label.len() > group.len() { s.label.get(group.len()..).unwrap_or(&s.label).trim_matches([' ', '·', '-']) } else { &s.label };
        let name = if name.is_empty() { &s.label } else { name };
        out.push(line(name.to_string(), &s.id, 0, 0));
        if s.channels > 2 {
            out.extend((0..s.channels.min(64)).step_by(2).map(|i| {
                let n = (s.channels - i).min(2);
                line(if n == 2 { format!("{name}: {}-{}", i + 1, i + 2) } else { format!("{name}: {}", i + 1) }, &s.id, i, n)
            }));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_console_has_its_auxes_and_subs() {
        let c = console();
        assert_eq!(c[0], ("MASTER".into(), "wbs-faders-master|0|2".into()));
        assert!(c.contains(&("AUX 3".into(), "wbs-faders-aux|2|1".into())));
        assert!(c.contains(&("SUB 7-8".into(), "wbs-faders-sub|6|2".into())));
        assert_eq!(c.len(), 1 + 8 + 4 + 4 + 2);
        assert!(c.iter().all(|(_, p)| Pick::parse(p).unwrap().text() == *p));
    }

    #[test]
    fn picks_are_checked() {
        assert_eq!(Pick::parse("a"), Some(Pick { flow: "a".into(), first: 0, count: 0 }));
        for bad in ["", "../x|0|1", "a|x|1", "a|0|9", "a|99|1"] {
            assert_eq!(Pick::parse(bad), None, "{bad}");
        }
        let all = Pick::parse("a|0|0").unwrap();
        assert_eq!([1, 2, 6, 7, 8, 13].map(|n| all.width(n)), [1, 2, 6, 8, 8, 8]);
    }

    #[test]
    fn streams_are_grouped_short_and_without_obs() {
        let b = std::env::temp_dir().join(format!("wbs-obs-pick-{}", std::process::id()));
        let _ = fs::remove_dir_all(&b);
        for (id, l, n) in [("l10", "COMS Line 10", 1), ("l2", "COMS Line 2", 1), ("m", "M477 HOCKEY MASTER", 6), ("o", "OBS Mic", 2)] {
            let d = b.join("dom").join(id);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("flow_def.json"), format!(r#"{{"flow_id":"{id}","label":"{l}","channel_count":{n}}}"#)).unwrap();
        }
        let v = streams(&b);
        assert_eq!(groups(&v), ["CONSOLE", "COMS", "OTHER"]);
        assert_eq!(lines(&v, "COMS").iter().map(|l| l.0.as_str()).collect::<Vec<_>>(), ["Line 2", "Line 10"]);
        assert_eq!(lines(&v, "OTHER")[1], ("M477 HOCKEY MASTER: 1-2".into(), "m|0|2".into()));
        let _ = fs::remove_dir_all(&b);
    }
}
