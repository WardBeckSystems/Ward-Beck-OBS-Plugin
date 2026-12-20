// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The part of the OBS (Open Broadcaster Software) plugin that needs no OBS.
//!
//! - pick.rs: what the source can play (the console's buses, then every Tap stream, in groups) and the setting text.
//! - follow.rs: follows the ring of a stream sample by sample.
//! - clock.rs: the time of each block on the clock of OBS.
//! - tap.rs: asks the Tap for a stream, and keeps the Tap awake while OBS listens.
//! - names.rs: the names of the OBS sources in the Tap.

pub mod clock;
pub mod follow;
pub mod meters;
pub mod names;
pub mod pick;
pub mod render;
pub mod tap;
