// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The names and ids of the OBS (Open Broadcaster Software) sources in the Tap.

/// The flow label of an OBS source. Why: the Tap's pickers group streams by the first word, so all of OBS is one group.
pub fn label(name: &str) -> String {
    let clean_name: String = name.chars().filter(|character| !character.is_control()).collect();
    format!("OBS {}", clean_name.trim())
}

/// The flow label of an OBS track (0 … 5). Why: track 1 is what OBS streams by default, thus the program.
pub fn track_label(track_index: usize) -> String {
    if track_index == 0 { "OBS PROGRAM".into() } else { format!("OBS TRACK {}", track_index + 1) }
}

/// The flow id of an OBS track. Why: it is always the same, so a route to it in the console holds after a restart.
pub fn track_id(track_index: usize) -> String {
    format!("0b500000-9000-4000-8000-{:012x}", track_index + 1)
}

/// Tells if `id` can name a folder. Why: the id of a source comes from a scene file; it must not name a path.
pub fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn labels_and_ids() {
        assert_eq!(label(" Mic/Aux\n"), "OBS Mic/Aux");
        assert_eq!((track_label(0).as_str(), track_label(1).as_str()), ("OBS PROGRAM", "OBS TRACK 2"));
        assert!(safe_id(&track_id(5)) && track_id(0) != track_id(1));
        assert!(!safe_id("../x") && !safe_id(""));
    }
}
