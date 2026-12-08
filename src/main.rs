use std::{env::current_dir, path::PathBuf};

use clang::Clang;
use clap::{Parser, ValueEnum};

use crate::{
    ast::project::Project,
    validation::{Validator, clib::CCache},
};
use pretty_env_logger::init_custom_env;

mod ast;
mod general;
mod ir;
mod parser;
mod validation;

#[derive(Parser, Debug)]
#[command(name = "niebo")]
#[command(about = "Compile a Niebo project directory or a single .nb script")]
struct Cli {
    /// Path to a Niebo project directory or a single script file
    #[arg(value_name = "PATH")]
    path: PathBuf,

    /// Output file path
    #[arg(long, value_name = "OUT", default_value_os_t = current_dir().unwrap())]
    out: PathBuf,

    /// Treat PATH as a project directory or a standalone script
    #[arg(long, value_enum, default_value_t = Mode::Project)]
    mode: Mode,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
enum Mode {
    Script,
    Project,
}

fn main() -> anyhow::Result<()> {
    init_custom_env("NIEBOC_LOG");
    let cli = Cli::parse();
    let mut project = match cli.mode {
        Mode::Script => Project::load_script(&cli.path)?,
        Mode::Project => Project::load(&cli.path)?,
    };
    crate::ast::desugar::project(&mut project);

    let v = Validator::new();
    let clang = Clang::new().unwrap();
    let mut c_cache = CCache::new(&clang)?;
    let generator = v.process_project(project, &mut c_cache)?;
    // println!("{}", generator.project.root_module);
    let ir = generator.generate()?;
    println!("{}", ir);

    // compile(project, cli.out)?;

    return Ok(());
}
