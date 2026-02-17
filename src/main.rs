use clap::Parser;
use indicatif::{ProgressBar, ProgressStyle};
use memmap2::Mmap;
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::{fs, io};

#[derive(Parser)]
#[command(version, about, long_about = None)]
struct Cli {
    path: PathBuf,

    #[arg(short = 'n', long = "dry-run")]
    dry_run: bool,

    #[arg(short, long)]
    full: bool,
}

fn main() -> io::Result<()> {
    let args = Cli::parse();

    println!("Path: {:?}", args.path);

    let duplicates = if args.full {
        duplicate_check(list_files(&args.path), hash_file)?
    } else {
        duplicate_check(list_files(&args.path), partial_hash)?
    };

    if args.dry_run {
        println!("Files to be deleted:");
        for path in &duplicates {
            println!("{:?}", path);
        }

        println!(
            "\nFound {} dublicate files in {}",
            &duplicates.len(),
            &args.path.display()
        );
        Ok(())
    } else {
        delete_files(duplicates)
    }
}

fn list_files(path: &PathBuf) -> Vec<PathBuf> {
    fs::read_dir(path)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect()
}

fn duplicate_check<F>(files: Vec<PathBuf>, hash_function: F) -> std::io::Result<Vec<PathBuf>>
where
    F: Fn(&PathBuf) -> io::Result<String> + std::marker::Sync,
{
    let pb = ProgressBar::new(files.len() as u64);
    let stlye = ProgressStyle::with_template(
        "[{elapsed_precise}] {bar:40.cyan/blue} {pos:>7}/{len:7} {msg}",
    )
    .unwrap();
    pb.set_style(stlye);

    let mut grouped_files: HashMap<u64, Vec<PathBuf>> = HashMap::new();

    for file in files {
        grouped_files
            .entry(file.metadata()?.len())
            .or_insert(vec![])
            .push(file);
    }

    let duplicates = grouped_files
        .par_iter()
        .filter(|(_, files)| files.len() >= 2)
        .filter_map(|(_, files)| {
            let hashes = files
                .iter()
                .map(|file| {
                    pb.inc(1);
                    hash_function(file).ok()
                })
                .collect::<Option<Vec<_>>>()?;

            if hashes.iter().all(|hash| hash == &hashes[0]) {
                Some(files[1..].to_vec())
            } else {
                None
            }
        })
        .flatten()
        .collect();

    pb.set_message("Calculate Hashes");

    pb.finish();

    Ok(duplicates)
}

fn delete_files(files: Vec<PathBuf>) -> io::Result<()> {
    files.iter().try_for_each(|path| fs::remove_file(path))
}

// hash full file
fn hash_file(path: &PathBuf) -> io::Result<String> {
    let file = fs::File::open(path)?;

    let mut hasher = Sha256::new();

    let mmap = unsafe { Mmap::map(&file)? };

    hasher.update(&mmap);

    Ok(hex::encode(hasher.finalize()))
}

// Calculate hash for the first 4KiB of a file
fn partial_hash(path: &PathBuf) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut buffer = [0; 4096];
    file.read(&mut buffer)?;

    let mut hasher = Sha256::new();
    hasher.update(buffer);

    Ok(hex::encode(hasher.finalize()))
}
