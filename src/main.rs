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

    #[arg(short)]
    recursive: bool,
}

fn main() -> io::Result<()> {
    let args = Cli::parse();

    println!("Target Path: {:?}", args.path);

    if args.recursive {}

    let duplicates = duplicate_check(list_files(&args.path), args.full)?;

    if args.dry_run {
        print!("Files to be deleted: ");
        if duplicates.is_empty() {
            println!("None")
        } else {
            for path in &duplicates {
                println!("{:?}", path);
            }

            println!(
                "\nFound {} dublicate files in {}",
                &duplicates.len(),
                &args.path.display()
            );
        }

        Ok(())
    } else {
        delete_files(&duplicates)?;
        println!("Deleted {} files.", duplicates.len());
        Ok(())
    }
}

#[allow(unused)]
fn list_dirs(path: &PathBuf) -> Vec<PathBuf> {
    fs::read_dir(path)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect()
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

    let mut grouped_by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();

    for file in files {
        grouped_by_size
            .entry(file.metadata()?.len())
            .or_default()
            .push(file);
    }

    pb.set_message("Calculate Hashes");

    // This is a mess
    let duplicates = grouped_by_size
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
                // Single duplicate group
                Some(files[1..].to_vec())
            } else {
                // Multiple groups of duplicates of same file size
                let mut grouped_by_hash: HashMap<&str, Vec<&PathBuf>> = HashMap::new();
                for (i, file) in files.iter().enumerate() {
                    grouped_by_hash.entry(&hashes[i]).or_default().push(file);
                }
                let dups: Vec<PathBuf> = grouped_by_hash
                    .into_values()
                    .filter(|group| group.len() >= 2)
                    .flat_map(|group| group.into_iter().skip(1))
                    .cloned()
                    .collect();
                Some(dups)
            }
        })
        .flatten()
        .collect();

    pb.finish_with_message("Done");

    Ok(duplicates)
}

fn delete_files(files: &Vec<PathBuf>) -> io::Result<()> {
    files.iter().try_for_each(fs::remove_file)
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

    // Full hash for files less then 4 KiB
    if file.metadata()?.len() < 4096 {
        return hash_file(path);
    }

    let mut buffer = [0; 4096];
    file.read_exact(&mut buffer)?;

    let mut hasher = Sha256::new();
    hasher.update(buffer);

    Ok(hex::encode(hasher.finalize()))
}
