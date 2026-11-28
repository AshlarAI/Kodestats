#[macro_use]
extern crate log;

mod cli;
mod cli_utils;
mod consts;
mod input;

use std::{error::Error, io, process};

use kodestats::{Config, Languages, Sort};

use crate::{
    cli::Cli,
    cli_utils::{aggregate_by_dir, Printer},
    consts::{
        BLANKS_COLUMN_WIDTH, CODE_COLUMN_WIDTH, COMMENTS_COLUMN_WIDTH, FALLBACK_ROW_LEN,
        LANGUAGE_COLUMN_WIDTH, LINES_COLUMN_WIDTH, PATH_COLUMN_WIDTH,
    },
    input::{add_input, Format},
};

fn main() -> Result<(), Box<dyn Error>> {
    let mut cli = Cli::from_args();

    if cli.print_languages {
        Cli::print_supported_languages()?;
        process::exit(0);
    }
    let mut config = cli.override_config(Config::from_config_files());
    let needs_reports = cli.files
        || cli.top.is_some()
        || cli.dirs.is_some()
        || config.for_each_fn.is_some()
        || matches!(
            cli.output,
            Some(ref fmt) if !matches!(fmt, Format::Csv | Format::Markdown)
        );
    if !needs_reports {
        config.summary_only = Some(true);
    }

    let mut languages = Languages::new();

    if let Some(input) = cli.file_input() {
        if !add_input(input, &mut languages) {
            Cli::print_input_parse_failure(input);
            process::exit(1);
        }
    }

    let input = cli.input();

    for path in &input {
        if ::std::fs::metadata(path).is_err() {
            eprintln!("Error: '{}' not found.", path);
            process::exit(1);
        }
    }

    let columns = cli
        .columns
        .or(config.columns)
        .or_else(|| {
            if cli.files || cli.top.is_some() || cli.dirs.is_some() {
                term_size::dimensions().map(|(w, _)| w)
            } else {
                None
            }
        })
        .unwrap_or(FALLBACK_ROW_LEN)
        .max(FALLBACK_ROW_LEN);

    if cli.streaming == Some(crate::cli::Streaming::Simple) {
        println!(
            "#{:^LANGUAGE_COLUMN_WIDTH$} {:^PATH_COLUMN_WIDTH$} {:^LINES_COLUMN_WIDTH$} {:^CODE_COLUMN_WIDTH$} {:^COMMENTS_COLUMN_WIDTH$} {:^BLANKS_COLUMN_WIDTH$}",
            "language", "path", "lines", "code", "comments", "blanks"
        );
        println!(
            "{:>LANGUAGE_COLUMN_WIDTH$} {:<PATH_COLUMN_WIDTH$} {:>LINES_COLUMN_WIDTH$} {:>CODE_COLUMN_WIDTH$} {:>COMMENTS_COLUMN_WIDTH$} {:>BLANKS_COLUMN_WIDTH$}",
            (0..10).map(|_| "#").collect::<String>(),
            (0..80).map(|_| "#").collect::<String>(),
            (0..12).map(|_| "#").collect::<String>(),
            (0..12).map(|_| "#").collect::<String>(),
            (0..12).map(|_| "#").collect::<String>(),
            (0..12).map(|_| "#").collect::<String>()
        );
    }

    if cli.tracked_only || cli.changed.is_some() {
        let changed_ref = cli.changed.as_ref().map(|opt| opt.as_deref());
        if let Err(err) = languages.get_git_statistics(
            &input,
            &cli.ignored_directories(),
            &config,
            cli.tracked_only,
            changed_ref,
        ) {
            eprintln!("Error: {}", err);
            process::exit(1);
        }
    } else {
        languages.get_statistics(&input, &cli.ignored_directories(), &config);
    }

    if config.for_each_fn.is_some() {
        process::exit(0);
    }

    if cli.total_only {
        println!("{}", languages.total().code);
        process::exit(0);
    }

    let sort_category = cli.sort.or(config.sort);

    if let Some(depth) = cli.dirs {
        let dirs = aggregate_by_dir(&languages, &input, depth, sort_category, cli.sort_reverse);

        if let Some(format) = cli.output {
            print!("{}", format.print_dirs(&dirs, &languages).unwrap());
            process::exit(0);
        }

        let total_code = languages.total().code;
        let mut printer = Printer::new(
            columns,
            cli.files,
            io::BufWriter::new(io::stdout()),
            cli.number_format,
            total_code,
        );

        if languages.iter().any(|(_, lang)| lang.inaccurate) {
            printer.print_inaccuracy_warning()?;
        }

        printer.print_dirs(&dirs, &languages)?;

        if let Some(top_n) = cli.top {
            printer.print_top(
                &languages,
                top_n,
                sort_category.unwrap_or(Sort::Code),
                cli.sort_reverse,
            )?;
        }

        return Ok(());
    }

    if let Some(format) = cli.output {
        print!("{}", format.print(&languages).unwrap());
        process::exit(0);
    }

    let total_code = languages.total().code;
    let mut printer = Printer::new(
        columns,
        cli.files,
        io::BufWriter::new(io::stdout()),
        cli.number_format,
        total_code,
    );

    if languages.iter().any(|(_, lang)| lang.inaccurate) {
        printer.print_inaccuracy_warning()?;
    }

    printer.print_header()?;

    let mut is_sorted = false;
    if let Some(sort_category) = sort_category {
        for (_, ref mut language) in &mut languages {
            language.sort_by(sort_category);
        }

        let mut languages: Vec<_> = languages.iter().collect();
        match sort_category {
            Sort::Blanks => languages.sort_by(|a, b| b.1.blanks.cmp(&a.1.blanks)),
            Sort::Comments => languages.sort_by(|a, b| b.1.comments.cmp(&a.1.comments)),
            Sort::Code => languages.sort_by(|a, b| b.1.code.cmp(&a.1.code)),
            Sort::Files => languages.sort_by(|a, b| b.1.reports.len().cmp(&a.1.reports.len())),
            Sort::Lines => languages.sort_by(|a, b| b.1.lines().cmp(&a.1.lines())),
        }
        is_sorted = true;
        if cli.sort_reverse {
            printer.print_results(languages.into_iter().rev(), cli.compact, is_sorted)?;
        } else {
            printer.print_results(languages.into_iter(), cli.compact, is_sorted)?;
        }
    } else {
        printer.print_results(languages.iter(), cli.compact, is_sorted)?;
    }

    printer.print_total(&languages)?;

    if let Some(top_n) = cli.top {
        printer.print_top(
            &languages,
            top_n,
            sort_category.unwrap_or(Sort::Code),
            cli.sort_reverse,
        )?;
    }

    Ok(())
}
