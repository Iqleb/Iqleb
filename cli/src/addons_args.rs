use std::path::PathBuf;

use clap::Subcommand;

#[derive(Subcommand)]
pub enum AddonsCommand {
    /// Let Iqleb use the add-ons that you enable
    On,
    /// Use no add-on at all; Iqleb then reads no add-on file
    Off,
    /// List the add-ons in the add-ons folder
    List {
        /// Print the list as JSON
        #[arg(long)]
        json: bool,
    },
    /// Show everything an add-on says about itself
    Show {
        /// The name of the add-on's folder
        id: String,
        /// Print it as JSON
        #[arg(long)]
        json: bool,
    },
    /// Show an add-on, ask for confirmation and enable it
    Enable {
        /// The name of the add-on's folder
        id: String,
        /// The full path of the program the add-on uses, if it uses one
        #[arg(long)]
        program: Option<PathBuf>,
    },
    /// Test an add-on you are writing, on your own sample files
    Check {
        /// The folder of the add-on, named like its id
        folder: PathBuf,
        /// A folder with at least one input file for every conversion it declares
        #[arg(long)]
        samples: PathBuf,
        /// The full path of the program the add-on uses, if it uses one
        #[arg(long)]
        program: Option<PathBuf>,
        /// Print the results as JSON
        #[arg(long)]
        json: bool,
    },
    /// Stop using an add-on and keep its files
    Disable {
        /// The name of the add-on's folder
        id: String,
    },
    /// Ask for confirmation, then disable an add-on and delete its folder
    Remove {
        /// The name of the add-on's folder
        id: String,
    },
    /// Choose the add-on for a conversion that several enabled add-ons can do
    Prefer {
        /// The name of the add-on's folder
        id: String,
        /// The conversion, such as heic:png
        route: String,
    },
}
