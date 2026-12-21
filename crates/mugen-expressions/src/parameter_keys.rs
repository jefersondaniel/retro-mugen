//! [`is_expression_parameter`] and [`without_resource_prefix`]: what a controller's keys hold.

/// Whether a controller's key holds expressions. The others hold letters, words or text.
pub fn is_expression_parameter(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    !matches!(
        key.as_str(),
        "type"
            | "persistent"
            | "ignorehitpause"
            | "attr"
            | "hitflag"
            | "guardflag"
            | "flag"
            | "flag2"
            | "flag3"
            | "flag4"
            | "flag5"
            | "flag6"
            | "flag7"
            | "flag8"
            | "trans"
            | "space"
            | "postype"
            | "animtype"
            | "ground.type"
            | "air.type"
            | "air.animtype"
            | "fall.animtype"
            | "statetype"
            | "movetype"
            | "physics"
            | "text"
            | "priority"
            | "affectteam"
            | "helpertype"
            | "name"
            | "guard.type"
            | "reversal.attr"
            | "waveform"
            | "afterimage.trans"
    ) && !key.starts_with("trigger")
}

/// A value that names a sprite or a sound may start with the letter saying where it comes
/// from: `anim = F60`, `sparkno = S7000`. This gives what follows such a leading letter, for
/// whoever only needs to try reading a value without it. Whether the letter is a prefix or
/// begins the expression (`anim = floor(x)`, `fvar(3)`) is decided by the controllers' readers,
/// with [`is_trigger_name`](crate::is_trigger_name).
pub fn without_resource_prefix(text: &str) -> Option<&str> {
    let trimmed = text.trim_start();
    let first = trimmed.as_bytes().first()?;
    if matches!(first, b'f' | b'F' | b's' | b'S') {
        Some(&trimmed[1..])
    } else {
        None
    }
}
