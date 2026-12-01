//! Display names for the weather identifiers exposed by the game.
fn hash_name(name: &str) -> u32 {
    let mut hash = 0u32;
    for byte in name.bytes() {
        hash = hash.wrapping_add(u32::from(byte.to_ascii_lowercase()));
        hash = hash.wrapping_add(hash << 10);
        hash ^= hash >> 6;
    }
    hash = hash.wrapping_add(hash << 3);
    hash ^= hash >> 11;
    hash.wrapping_add(hash << 15)
}

pub fn name(hash: u32) -> String {
    const PRESETS: &[(&str, &str)] = &[
        ("sunny", "Sunny"),
        ("clear", "Clear"),
        ("extrasunny", "Extra sunny"),
        ("clouds", "Clouds"),
        ("cloudy", "Cloudy"),
        ("overcast", "Overcast"),
        ("rain", "Rain"),
        ("drizzle", "Drizzle"),
        ("thunder", "Thunder"),
        ("thunderstorm", "Thunderstorm"),
        ("fog", "Fog"),
        ("foggy", "Foggy"),
        ("misty", "Misty"),
        ("snow", "Snow"),
        ("snowlight", "Light snow"),
        ("blizzard", "Blizzard"),
        ("xmas", "Snowy holiday"),
        ("hurricane", "Hurricane"),
        ("clearing", "Clearing"),
        ("smog", "Smog"),
        ("neutral", "Neutral"),
    ];
    PRESETS
        .iter()
        .find(|(key, _)| hash_name(key) == hash)
        .map(|(_, label)| (*label).to_owned())
        .unwrap_or_else(|| format!("Other preset ({hash:08X})"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_weather_names_and_unknown_identifiers_remain_distinct() {
        assert_eq!(name(0x97aa0a79), "Extra sunny");
        assert_eq!(name(hash_name("rain")), "Rain");
        assert_eq!(name(1), "Other preset (00000001)");
    }
}
