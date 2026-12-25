//! Channel times of spells, in milliseconds. See `docs/specs/spell-cast-times.md`.

/// Rows of `milliseconds<TAB>spell IDs`, from the client tables.
#[cfg(feature = "client-wrath")]
const TABLE: &str = include_str!("../data/channel_times/wrath.tsv");
#[cfg(feature = "client-mists")]
const TABLE: &str = include_str!("../data/channel_times/mists.tsv");
#[cfg(any(feature = "client-era", feature = "client-anniversary"))]
const TABLE: &str = include_str!("../data/channel_times/era.tsv");
/// PTR, Forever and Retail before 12.2 have no table: only `A_Admin` starts a channel there.
#[cfg(any(
    feature = "client-retail",
    feature = "client-ptr",
    feature = "client-wowforever"
))]
const TABLE: &str = "";

/// The channel time of `spell_id`, without haste; none for a spell without a table row.
pub fn channel_time_ms(spell_id: u32) -> Option<u32> {
    #[cfg(feature = "retail-12-2-0")]
    if let Some(times) = sim_data::client_catalog::spell_times(spell_id) {
        return (times.channel_ms > 0).then_some(times.channel_ms);
    }
    let id = spell_id.to_string();
    TABLE
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .find(|(_, spells)| spells.split(' ').any(|spell| spell == id))
        .map(|(time, _)| time.parse().expect("channel time in milliseconds"))
}
