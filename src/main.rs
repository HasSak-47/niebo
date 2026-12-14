use std::{
    env::current_dir,
    fs,
    path::{Path, PathBuf},
};

use clang::Clang;
use clap::{Parser, ValueEnum};
use inkwell::context::Context;

use crate::{
    ast::project::Project,
    validation::{Validator, clib::CCache},
};
use pretty_env_logger::init_custom_env;

mod ast;
mod compile_unit;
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

    let project_name = project.name.clone();
    if cli.out.extension().is_none() {
        fs::create_dir_all(&cli.out)?;
    }
    let v = Validator::new();
    let clang = Clang::new().unwrap();
    let mut c_cache = CCache::new(&clang)?;

    let compile_unit = v.process_project(project, &mut c_cache)?;
    let generator = compile_unit.compiler_pass()?;

    let ir_path = output_path(&cli.out, &project_name, "proc.nb");
    fs::write(&ir_path, generator.project.root_module.to_string())?;

    let ir = generator.generate()?;
    let ir_path = output_path(&cli.out, &project_name, "ir");
    fs::write(&ir_path, ir.to_string())?;

    let context = Context::create();
    let lowerer = crate::ir::lowerer::Lowerer::new(&context, &generator.ty_registry);
    let module = lowerer.lower_module(&ir)?;

    let text = module.print_to_string().to_string();
    let ll_path = output_path(&cli.out, &project_name, "ll");
    fs::write(&ll_path, &text)?;
    Ok(())
}

fn output_path(out: &Path, project_name: &str, extension: &str) -> PathBuf {
    if out.extension().is_some() {
        out.to_path_buf()
    } else {
        out.join(format!("{project_name}.{extension}"))
    }
}
