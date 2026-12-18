use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use ebookify::{check_file, load_book, write_epub, BuildOptions};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "ebookify", version, about = "Markdown to EPUB in one command", after_help = "Shortcut: `ebookify book.md` is the same as `ebookify build book.md`.")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Build an EPUB from a Markdown file or a folder of chapter files
    Build {
        /// Markdown file, or folder of .md files (optionally with book.toml)
        input: PathBuf,
        /// Output file (default: <input name>.epub next to the input)
        #[arg(short, long)]
        output: Option<PathBuf>,
        #[arg(long)]
        title: Option<String>,
        /// Author(s), separated by commas
        #[arg(long)]
        author: Option<String>,
        /// Language tag such as en, ko, ja, zh-CN (default: auto-detect)
        #[arg(long)]
        lang: Option<String>,
        /// Cover image (png, jpg, gif, svg, webp); default: generated cover
        #[arg(long)]
        cover: Option<PathBuf>,
        /// Do not add a cover
        #[arg(long)]
        no_cover: bool,
        /// Heading levels to include in the table of contents
        #[arg(long, default_value_t = 2)]
        toc_depth: u8,
        /// Extra CSS appended to the built-in style sheet
        #[arg(long)]
        css: Option<PathBuf>,
    },
    /// Check an EPUB's structure (container, package, manifest, spine, XHTML)
    Check {
        epub: PathBuf,
        /// Only print errors
        #[arg(short, long)]
        quiet: bool,
    },
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().collect();
    let known = ["build", "check", "help", "-h", "--help", "-V", "--version"];
    if args.len() > 1 && !known.contains(&args[1].as_str()) {
        args.insert(1, "build".into());
    }
    let cli = Cli::parse_from(args);
    match run(cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(2)
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode> {
    match cli.cmd {
        Cmd::Build { input, output, title, author, lang, cover, no_cover, toc_depth, css } => {
            let css = match css {
                Some(p) => Some(std::fs::read_to_string(&p).with_context(|| format!("cannot read {}", p.display()))?),
                None => None,
            };
            let opts = BuildOptions { title, author, language: lang, cover, no_cover, toc_depth, css };
            let book = load_book(&input, &opts)?;
            let out = match output {
                Some(o) => o,
                None => {
                    let abs = input.canonicalize()?;
                    let stem = if input.is_dir() { abs.file_name() } else { abs.file_stem() };
                    let stem = stem.map(|s| s.to_owned()).unwrap_or_else(|| "book".into());
                    abs.parent().map(|p| p.to_path_buf()).unwrap_or_default().join(stem).with_extension("epub")
                }
            };
            let file = std::fs::File::create(&out).with_context(|| format!("cannot create {}", out.display()))?;
            let pkg = write_epub(&book, &opts, std::io::BufWriter::new(file))?;
            for w in &pkg.warnings {
                eprintln!("warning: {w}");
            }
            let size = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
            println!(
                "Wrote {} — \"{}\" by {} [{}], {} chapter(s), {} image(s), {:.1} KB",
                out.display(),
                book.meta.title,
                book.meta.authors.join(", "),
                book.meta.language,
                pkg.chapters,
                pkg.images,
                size as f64 / 1024.0
            );
            let rep = check_file(&out)?;
            if rep.ok() {
                println!("check: OK ({} files, {} spine items)", rep.files, rep.spine_items);
                Ok(ExitCode::SUCCESS)
            } else {
                for e in &rep.errors {
                    eprintln!("check error: {e}");
                }
                Ok(ExitCode::from(1))
            }
        }
        Cmd::Check { epub, quiet } => {
            let rep = check_file(&epub)?;
            for e in &rep.errors {
                println!("ERROR   {e}");
            }
            if !quiet {
                for w in &rep.warnings {
                    println!("WARNING {w}");
                }
            }
            println!(
                "{}: {} — {} error(s), {} warning(s), {} files, {} spine items",
                epub.display(),
                if rep.ok() { "valid structure" } else { "INVALID" },
                rep.errors.len(),
                rep.warnings.len(),
                rep.files,
                rep.spine_items
            );
            Ok(if rep.ok() { ExitCode::SUCCESS } else { ExitCode::from(1) })
        }
    }
}
