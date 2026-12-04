use clap::Parser;
use fs_err as fs;
use nlprule::compile::{compile, Error};
use std::io::BufWriter;
use std::path::PathBuf;

#[derive(Parser)]
#[clap(
    version = env!("CARGO_PKG_VERSION"),
    author = "Benjamin Minixhofer <bminixhofer@gmail.com>"
)]
pub struct BuildOptions {
    #[clap(long)]
    pub build_dir: PathBuf,
    #[clap(long)]
    pub tokenizer_out: PathBuf,
    #[clap(long)]
    pub rules_out: PathBuf,
}

fn main() -> Result<(), Error> {
    env_logger::init();
    let opts = BuildOptions::parse();

    let tokenizer_sink = BufWriter::new(fs::File::create(&opts.tokenizer_out)?);
    let rules_sink = BufWriter::new(fs::File::create(&opts.rules_out)?);

    compile(opts.build_dir, rules_sink, tokenizer_sink)
}
