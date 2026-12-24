//! Generator for traits.rs from WoW CSV exports.
//!
//! Reads the Trait* CSV files of `--csv-dir`, else data/db2/xptr-12.2.0.71601 (see
//! traits-provenance.json there), and generates crates/sim-data/data/traits.rs
//! with PHF maps for the talent tree system (Dragonflight+).
//! tools/gen_trait_rules.py generates the costs, spec sets and starter builds.
//!
//! Generates: crates/sim-data/data/traits.rs
//!
//! Split across modules:
//!   - gen_traits_load: CSV parsing and raw data structures
//!   - gen_traits_emit: Code generation and PHF map writing

use std::fs::File;
use std::path::{Path, PathBuf};

use super::gen_traits_emit;
use super::gen_traits_load;

const DEFAULT_CSV_DIR: &str = "data/db2/xptr-12.2.0.71601";

#[derive(clap::Args)]
pub struct Options {
    /// Directory with the Trait* CSV exports of one client build.
    #[arg(long, default_value = DEFAULT_CSV_DIR)]
    csv_dir: PathBuf,
}

pub fn run(options: Options) -> Result<(), Box<dyn std::error::Error>> {
    let data = gen_traits_load::load_all(&options.csv_dir)?;
    let (tree_infos, node_infos) = gen_traits_emit::denormalize(&data);

    std::fs::create_dir_all("data")?;
    let output_path = Path::new("crates/sim-data/data/traits.rs");
    let mut out = File::create(output_path)?;

    gen_traits_emit::write_header(&mut out)?;
    gen_traits_emit::write_struct_defs(&mut out)?;
    gen_traits_emit::write_tree_db(&mut out, &tree_infos)?;
    gen_traits_emit::write_node_db(&mut out, &node_infos)?;
    gen_traits_emit::write_entry_db(&mut out, &data.entries)?;
    gen_traits_emit::write_definition_db(&mut out, &data.definitions)?;
    gen_traits_emit::write_cond_db(&mut out, &data.conds)?;
    gen_traits_emit::write_sub_tree_db(&mut out, &data.sub_trees)?;
    gen_traits_emit::write_currency_db(&mut out, &data.currencies)?;
    gen_traits_emit::write_tests(&mut out)?;

    println!("Output: {}", output_path.display());
    Ok(())
}
