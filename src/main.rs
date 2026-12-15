use clap::Parser;
use indicatif::{ProgressBar, ProgressStyle};
use memmap2::Mmap;
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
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
    partial: bool,

    #[arg(short, long)]
    recursive: bool,
}

fn main() -> io::Result<()> {
    let args = Cli::parse();

    println!("Target Path: {:?}", args.path);

    let files = list_files(&args.path, args.recursive)?;
    let duplicates = duplicate_check(files, args.partial)?;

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

fn list_files(path: &PathBuf, recursive: bool) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();

    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let file_type = entry.file_type()?;

        if file_type.is_file() {
            files.push(entry.path());
        } else if recursive && file_type.is_dir() {
            files.extend(list_files(&entry.path(), true)?);
        }
    }

    Ok(files)
}

fn duplicate_check(files: Vec<PathBuf>, partial: bool) -> io::Result<Vec<PathBuf>> {
    let pb = ProgressBar::new(files.len() as u64);
    let style = ProgressStyle::with_template(
        "[{elapsed_precise}] {bar:40.cyan/blue} {pos:>7}/{len:7} {msg}",
    )
    .unwrap();
    pb.set_style(style);
    pb.set_message("Check duplicates");

    // Only files of the same size can be duplicates
    let mut grouped_by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for file in files {
        grouped_by_size
            .entry(file.metadata()?.len())
            .or_default()
            .push(file);
    }

    let groups: io::Result<Vec<Vec<PathBuf>>> = grouped_by_size
        .into_par_iter()
        .map(|(_, mut files)| -> io::Result<Vec<PathBuf>> {
            // Only care about groups with more then one file
            if files.len() < 2 {
                pb.inc(files.len() as u64);
                return Ok(Vec::new());
            }

            // Keep file with shortest name
            files.sort_by_cached_key(|path| {
                (path.file_name().unwrap_or_default().len(), path.clone())
            });

            // Group by their hash
            let mut seen = HashSet::new();
            let mut duplicates = Vec::new();
            for file in files {
                let hash = if partial {
                    partial_hash(&file)?
                } else {
                    hash_file(&file)?
                };

                if !seen.insert(hash) {
                    duplicates.push(file);
                }

                pb.inc(1);
            }

            Ok(duplicates)
        })
        .collect();

    match groups {
        Ok(groups) => {
            pb.finish_with_message("Done");
            Ok(groups.into_iter().flatten().collect())
        }
        Err(error) => {
            pb.abandon_with_message("Hashing failed");
            Err(error)
        }
    }
}

fn delete_files(files: &Vec<PathBuf>) -> io::Result<()> {
    files.iter().try_for_each(fs::remove_file)
}

// Hash full file
fn hash_file(path: &PathBuf) -> io::Result<String> {
    let file = fs::File::open(path)?;

    let mut hasher = Sha256::new();

    if file.metadata()?.len() > 0 {
        let mmap = unsafe { Mmap::map(&file)? };
        hasher.update(&mmap);
    }

    Ok(hex::encode(hasher.finalize()))
}

// Hash the first 4 KiB, falling back to the full hash for smaller files.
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
