use clap::parser::ValueSource;
use clap::{CommandFactory, FromArgMatches};
use std::process::ExitCode;

use iqleb_cli::{Cli, Command, Target};

use crate::output::diagnostic;

pub(crate) fn main() -> ExitCode {
    if crate::structure::requested() {
        return crate::structure::run();
    }
    std::panic::set_hook(Box::new(|_| {
        if !iqleb_core::in_recovered_region() {
            diagnostic(format_args!(
                "iqleb hit an unexpected internal error. Please report this at https://github.com/Iqleb/Iqleb/issues"
            ));
        }
    }));
    match std::panic::catch_unwind(run) {
        Ok(Ok(())) => ExitCode::SUCCESS,
        Ok(Err(message)) => {
            diagnostic(format_args!("{}", crate::output::display_text(&message)));
            ExitCode::from(crate::convert::failure_exit_code())
        }
        Err(_) => ExitCode::FAILURE,
    }
}

fn run() -> Result<(), String> {
    #[cfg(debug_assertions)]
    if std::env::var_os("IQLEB_CLI_TEST_PANIC").is_some() {
        panic!("IQLEB_CLI_TEST_PANIC is set");
    }
    let matches = Cli::command().get_matches();
    if let Some(convert) = matches.subcommand_matches("convert") {
        if convert.contains_id("source_root") && !convert.contains_id("output_dir") {
            let mut root = Cli::command();
            root.build();
            root.find_subcommand_mut("convert")
                .expect("convert subcommand")
                .error(
                    clap::error::ErrorKind::MissingRequiredArgument,
                    "the following required arguments were not provided:\n  --output-dir <OUTPUT_DIR>",
                )
                .exit();
        }
    }
    let cli = Cli::from_arg_matches(&matches).unwrap_or_else(|error| error.exit());
    if matches!(
        cli.command,
        Command::Convert { .. } | Command::Inspect { .. }
    ) {
        iqleb_core::share_arena_under_address_space_limit();
        if let Some(message) = iqleb_core::invalid_tuning_environment() {
            Cli::command()
                .error(clap::error::ErrorKind::InvalidValue, message)
                .exit();
        }
    }
    let column_types = match &cli.command {
        Command::Convert {
            column_type,
            schema_file,
            ..
        }
        | Command::Inspect {
            column_type,
            schema_file,
            ..
        } => iqleb_cli::column_types::resolve(column_type.clone(), schema_file.as_deref())
            .unwrap_or_else(|message| {
                Cli::command()
                    .error(clap::error::ErrorKind::InvalidValue, message)
                    .exit()
            }),
        Command::Formats { .. } | Command::Addons { .. } => Vec::new(),
    };
    if let Some((name, options)) = matches.subcommand() {
        if let Some(command) = Cli::command().find_subcommand(name) {
            crate::addon::note_options(command, options);
        }
    }
    if let Command::Convert {
        inputs,
        output,
        to,
        dry_run,
        json,
        output_no_header,
        line_ending,
        output_delimiter,
        combine,
        ..
    } = &cli.command
    {
        let explicit = |id: &str| {
            matches
                .subcommand_matches("convert")
                .and_then(|convert| convert.value_source(id))
                == Some(ValueSource::CommandLine)
        };
        crate::inputs::reject_inapplicable_output_flags(
            to.and_then(Target::built_in)
                .map(iqleb_core::OutputFormat::from)
                .or(combine.then(|| crate::combine::combine_target(None, output.as_deref()))),
            output.as_deref(),
            explicit("codec"),
            explicit("row_group_size"),
            *output_no_header,
            line_ending.is_some(),
            output_delimiter.is_some(),
        )
        .map_err(|error| {
            crate::inputs::refuse_options(error, inputs, output.as_deref(), *json && !dry_run)
        })?;
    }
    if let Command::Convert {
        verify,
        dpi,
        keep_partial,
        schema_file,
        ..
    } = &cli.command
    {
        if let Some(path) = schema_file {
            crate::inputs::protect_schema_file(path.clone());
        }
        crate::verify_level::set(*verify);
        crate::convert::set_slide_dpi(*dpi);
        crate::convert::set_keep_partial(*keep_partial);
    }
    match cli.command {
        Command::Convert {
            inputs,
            output,
            output_compression,
            output_dir,
            source_root,
            to,
            codec,
            row_group_size,
            jobs,
            sheet,
            verify,
            fail_on_loss,
            overwrite,
            skip_existing,
            dry_run,
            json,
            delimiter,
            quote,
            escape,
            comment,
            no_header,
            all_strings,
            input_encoding,
            fixed_widths,
            output_delimiter,
            output_no_header,
            line_ending,
            quality,
            lossless,
            strip_metadata,
            png_preset,
            max_size,
            svg_size,
            flac_level,
            archive_level,
            sample_rate,
            channels,
            audio_quality,
            bitrate,
            au_encoding,
            video_stream,
            audio_stream,
            frame_rate,
            page_size,
            margin,
            orientation,
            no_repeat_header,
            split_sheets,
            split_rows,
            split_by,
            svg_pdf,
            combine,
            from,
            ..
        } => {
            if let Some(Target::Addon(format)) = to {
                crate::addon::set_target(format);
            }
            crate::convert::run(crate::convert::ConvertArgs {
                inputs,
                output,
                output_compression,
                output_dir,
                source_root,
                to: to.and_then(Target::built_in),
                codec,
                row_group_size,
                jobs,
                sheet,
                verify: verify.is_some(),
                fail_on_loss,
                overwrite,
                skip_existing,
                json,
                delimiter,
                quote,
                escape,
                comment,
                no_header,
                all_strings,
                input_encoding,
                fixed_widths,
                output_delimiter,
                output_no_header,
                line_ending,
                quality,
                lossless,
                strip_metadata,
                png_preset,
                max_size,
                svg_size,
                audio: crate::options::audio_options(
                    flac_level,
                    sample_rate,
                    channels,
                    audio_quality,
                    bitrate,
                    au_encoding,
                ),
                video_stream,
                audio_stream,
                frame_rate,
                archive_level,
                page_size,
                margin,
                orientation,
                no_repeat_header,
                split_sheets,
                split_rows,
                split_by,
                svg_pdf,
                combine,
                from,
                dry_run,
                column_types,
            })
            .and_then(|()| stdout_writable())
        }
        Command::Inspect {
            input,
            sheet,
            list_sheets,
            json,
            delimiter,
            quote,
            escape,
            comment,
            no_header,
            all_strings,
            input_encoding,
            fixed_widths,
            split_rows,
            split_by,
            ..
        } => crate::inspect::run(
            input,
            crate::inspect::InspectArgs {
                sheet,
                list_sheets,
                json,
                delimiter,
                quote,
                escape,
                comment,
                no_header,
                all_strings,
                input_encoding,
                fixed_widths,
                column_types,
                split: split_rows
                    .map(iqleb_core::TableSplit::Rows)
                    .or(split_by.map(iqleb_core::TableSplit::Column)),
            },
        )
        .and_then(|()| stdout_writable()),
        Command::Formats { json } => crate::formats::run(json).and_then(|()| stdout_writable()),
        Command::Addons { command } => crate::addons::run(command).and_then(|()| stdout_writable()),
    }
}

fn stdout_writable() -> Result<(), String> {
    if crate::output::stdout_write_failed_non_epipe() {
        Err(crate::output::STDOUT_LOST.to_string())
    } else {
        Ok(())
    }
}
