// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! What the source `WBS TAP` can play: the buses of the console first, then every stream of the Tap, in groups.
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
    pub fn parse(pick_text: &str) -> Option<Pick> {
        let mut parts = pick_text.split('|');
        let flow = parts.next()?.to_string();
        let first = parts.next().unwrap_or("0").parse().ok()?;
        let count = parts.next().unwrap_or("0").parse().ok()?;
        (crate::names::safe_id(&flow) && first < 64 && count <= 8).then_some(Pick { flow, first, count })
    }
    pub fn text(&self) -> String {
        format!("{}|{}|{}", self.flow, self.first, self.count)
    }
    /// The channels that OBS (Open Broadcaster Software) gets from a stream of `channels`: at most 8, and a layout that OBS has (7 becomes 8).
    pub fn width(&self, channels: usize) -> usize {
        let left = channels.saturating_sub(self.first).max(1);
        let width = if self.count == 0 { left } else { self.count }.min(8);
        if width == 7 { 8 } else { width }
    }
}

/// One line of a list: its name and its pick.
pub type Line = (String, String);

fn line(name: String, flow: &str, first: usize, count: usize) -> Line {
    (name, Pick { flow: flow.into(), first, count }.text())
}

/// The buses of the console: `MASTER`, each `SUB` and `AUX` alone, then the pairs.
///
/// Why: they are there also when no Tap runs, so a scene can be made before the console is on.
pub fn console() -> Vec<Line> {
    let mut lines = vec![line("MASTER".into(), "wbs-faders-master", 0, 2)];
    for (name, flow, bus_count) in [("SUB", "wbs-faders-sub", 8), ("AUX", "wbs-faders-aux", 4)] {
        lines.extend((0..bus_count).map(|bus_index| line(format!("{name} {}", bus_index + 1), flow, bus_index, 1)));
        lines.extend((0..bus_count).step_by(2).map(|bus_index| line(format!("{name} {}-{}", bus_index + 1, bus_index + 2), flow, bus_index, 2)));
    }
    lines
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stream {
    pub id: String,
    pub label: String,
    pub channels: usize,
    pub group: String,
}

/// Gives the number of `key`, also as {numerator}. Why: both kinds of flow_definition.json.
fn number_field(flow_definition: &Value, key: &str) -> Option<usize> {
    flow_definition.get(key).and_then(|field| field.as_u64()).map(|number| number as usize)
}

/// Lists every stream under `base`, also those with no ring yet, without the streams that OBS itself sends.
///
/// Why not the list of `wbs-mxl`: it lists only the streams that have a ring, and the Tap makes a ring at its first
/// want. Why not OBS's own: a source that plays what OBS sends is a feedback loop.
pub fn streams(base: &Path) -> Vec<Stream> {
    collect_streams(base, false)
}

/// Lists every audio stream under `base`, including OBS's own streams (`OBS PROGRAM`, `OBS TRACK 1` …, `OBS <name>`).
///
/// Why: a video-only meter source outputs no audio, so metering an OBS stream cannot create a feedback loop.
pub fn all_streams(base: &Path) -> Vec<Stream> {
    collect_streams(base, true)
}

fn collect_streams(base: &Path, include_obs: bool) -> Vec<Stream> {
    let mut stream_list: Vec<Stream> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut domains: Vec<_> = fs::read_dir(base).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|path| path.is_dir()).collect();
    domains.sort();
    for domain in domains {
        // a domain can be a link to another one
        if !fs::canonicalize(&domain).is_ok_and(|canonical| seen.insert(canonical)) {
            continue;
        }
        for flow_folder in fs::read_dir(&domain).into_iter().flatten().flatten().map(|entry| entry.path()) {
            let Some(flow_definition) = fs::read(flow_folder.join("flow_definition.json")).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok()) else { continue };
            let field_text = |key: &str| flow_definition.get(key).and_then(|value| value.as_str()).unwrap_or("").to_string();
            let id = if field_text("flow_id").is_empty() { field_text("id") } else { field_text("flow_id") };
            let label = if field_text("label").is_empty() { id.clone() } else { field_text("label") };
            let video = field_text("format").contains("video") || field_text("media_type").starts_with("video");
            if !crate::names::safe_id(&id) || video || (!include_obs && label.starts_with("OBS ")) || stream_list.iter().any(|existing| existing.id == id) {
                continue;
            }
            stream_list.push(Stream { id, label, channels: number_field(&flow_definition, "channel_count").unwrap_or(2).max(1), group: String::new() });
        }
    }
    // The group: the first word of the label, when two or more streams have it.
    let word = |label: &str| label.split([' ', '·', '-']).next().unwrap_or("").to_uppercase();
    let words: Vec<String> = stream_list.iter().map(|stream| word(&stream.label)).collect();
    for (stream, group_word) in stream_list.iter_mut().zip(&words) {
        stream.group = if !group_word.is_empty() && words.iter().filter(|other_word| *other_word == group_word).count() > 1 { group_word.clone() } else { OTHER.into() };
    }
    stream_list.sort_by(|first, second| natural(&first.label).cmp(&natural(&second.label)));
    stream_list
}

/// A sort key with each number as a number. Why: "LINE 10" comes after "LINE 2".
fn natural(text: &str) -> Vec<(u64, String)> {
    let mut out: Vec<(u64, String)> = Vec::new();
    for character in text.to_uppercase().chars() {
        if let Some(digit) = character.to_digit(10) {
            match out.last_mut() {
                Some((number, word)) if word.is_empty() => *number = number.saturating_mul(10).saturating_add(digit as u64),
                _ => out.push((digit as u64, String::new())),
            }
        } else {
            match out.last_mut() {
                Some((_, word)) if !word.is_empty() => word.push(character),
                _ => out.push((u64::MAX, character.to_string())),
            }
        }
    }
    out
}

/// The groups: the console, then each group of the streams, OTHER last.
pub fn groups(stream_list: &[Stream]) -> Vec<String> {
    let mut group_list: Vec<String> = stream_list.iter().map(|stream| stream.group.clone()).filter(|group| group != OTHER && group != CONSOLE).collect();
    group_list.sort();
    group_list.dedup();
    group_list.insert(0, CONSOLE.into());
    if stream_list.iter().any(|stream| stream.group == OTHER) {
        group_list.push(OTHER.into());
    }
    group_list
}

/// The lines of one group. The name leaves out the group's own word; a stream of 3 or more channels also gives its pairs.
pub fn lines(stream_list: &[Stream], group: &str) -> Vec<Line> {
    if group == CONSOLE {
        return console();
    }
    let mut out = Vec::new();
    for stream in stream_list.iter().filter(|stream| stream.group == group) {
        let name = if group != OTHER && stream.label.len() > group.len() { stream.label.get(group.len()..).unwrap_or(&stream.label).trim_matches([' ', '·', '-']) } else { &stream.label };
        let name = if name.is_empty() { &stream.label } else { name };
        out.push(line(name.to_string(), &stream.id, 0, 0));
        if stream.channels > 2 {
            out.extend((0..stream.channels.min(64)).step_by(2).map(|channel_index| {
                let pair_width = (stream.channels - channel_index).min(2);
                line(if pair_width == 2 { format!("{name}: {}-{}", channel_index + 1, channel_index + 2) } else { format!("{name}: {}", channel_index + 1) }, &stream.id, channel_index, pair_width)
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
        let console_lines = console();
        assert_eq!(console_lines[0], ("MASTER".into(), "wbs-faders-master|0|2".into()));
        assert!(console_lines.contains(&("AUX 3".into(), "wbs-faders-aux|2|1".into())));
        assert!(console_lines.contains(&("SUB 7-8".into(), "wbs-faders-sub|6|2".into())));
        assert_eq!(console_lines.len(), 1 + 8 + 4 + 4 + 2);
        assert!(console_lines.iter().all(|(_, pick_text)| Pick::parse(pick_text).unwrap().text() == *pick_text));
    }

    #[test]
    fn picks_are_checked() {
        assert_eq!(Pick::parse("a"), Some(Pick { flow: "a".into(), first: 0, count: 0 }));
        for bad in ["", "../x|0|1", "a|x|1", "a|0|9", "a|99|1"] {
            assert_eq!(Pick::parse(bad), None, "{bad}");
        }
        let all = Pick::parse("a|0|0").unwrap();
        assert_eq!([1, 2, 6, 7, 8, 13].map(|channel_count| all.width(channel_count)), [1, 2, 6, 8, 8, 8]);
    }

    #[test]
    fn streams_are_grouped_short_and_without_obs() {
        let base_folder = std::env::temp_dir().join(format!("wbs-obs-pick-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base_folder);
        for (id, label, channel_count) in [("l10", "COMS Line 10", 1), ("l2", "COMS Line 2", 1), ("m", "M477 HOCKEY MASTER", 6), ("o", "OBS Mic", 2)] {
            let flow_folder = base_folder.join("dom").join(id);
            fs::create_dir_all(&flow_folder).unwrap();
            fs::write(flow_folder.join("flow_definition.json"), format!(r#"{{"flow_id":"{id}","label":"{label}","channel_count":{channel_count}}}"#)).unwrap();
        }
        let stream_list = streams(&base_folder);
        assert_eq!(groups(&stream_list), ["CONSOLE", "COMS", "OTHER"]);
        assert_eq!(lines(&stream_list, "COMS").iter().map(|line| line.0.as_str()).collect::<Vec<_>>(), ["Line 2", "Line 10"]);
        assert_eq!(lines(&stream_list, "OTHER")[1], ("M477 HOCKEY MASTER: 1-2".into(), "m|0|2".into()));
        let _ = fs::remove_dir_all(&base_folder);
    }
}
