use clap::Parser;
use indicatif::{ProgressBar, ProgressStyle};
use memmap2::Mmap;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::PathBuf;
use std::{fs, io};

#[derive(Parser)]
#[command(version, about, long_about = None)]
struct Cli {
    path: PathBuf,

    #[arg(short = 'n', long = "dry-run")]
    dry_run: bool,
}

fn main() -> io::Result<()> {
    let args = Cli::parse();

    println!("Path: {:?}", args.path);

    let duplicates = duplicate_check(list_files(args.path))?;
    if args.dry_run {
        println!("Files to be deleted:");
        for path in duplicates {
            println!("{:?}", path);
        }

        Ok(())
    } else {
        delete_files(duplicates)
    }
}

fn list_files(path: PathBuf) -> Vec<PathBuf> {
    fs::read_dir(path)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect()
}

fn duplicate_check(files: Vec<PathBuf>) -> std::io::Result<Vec<PathBuf>> {
    let pb = ProgressBar::new((files.len() * 2) as u64);
    let stlye = ProgressStyle::with_template(
        "[{elapsed_precise}] {bar:40.cyan/blue} {pos:>7}/{len:7} {msg}",
    )
    .unwrap();
    pb.set_style(stlye);

    let mut grouped_files: HashMap<u64, Vec<PathBuf>> = HashMap::new();

    pb.set_message("Group by filelength");
    for file in files {
        grouped_files
            .entry(file.metadata()?.len())
            .or_insert(vec![])
            .push(file);
        pb.inc(1);
    }

    let mut duplicates = Vec::new();

    pb.set_message("Calculate Hashes");

    for (_, files) in &grouped_files {
        if files.len() >= 2 {
            let mut hashes = Vec::new();
            for file in files {
                hashes.push(hash_file_mmap(file)?);
            }

            if hashes.iter().all(|h| h == &hashes[0]) {
                duplicates.extend_from_slice(&files[1..]);
            }
        }

        pb.inc(files.len() as u64);
    }

    pb.finish();

    Ok(duplicates)
}

fn delete_files(files: Vec<PathBuf>) -> io::Result<()> {
    files.iter().try_for_each(|path| fs::remove_file(path))
}

fn hash_file_mmap(path: &PathBuf) -> io::Result<String> {
    let file = fs::File::open(path)?;

    let mut hasher = Sha256::new();

    let mmap = unsafe { Mmap::map(&file)? };

    hasher.update(&mmap);

    Ok(hex::encode(hasher.finalize()))
}
