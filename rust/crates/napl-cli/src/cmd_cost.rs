use std::path::Path;

use crate::error::{CliError, CliResult};

pub struct CostArgs<'a> {
    pub format: &'a str,
    pub top: usize,
    pub pin_rot: bool,
}

pub fn run(root: &Path, args: &CostArgs) -> CliResult<i32> {
    let format = match args.format {
        "text" => cmd_cost_io::OutputFormat::Text,
        "json" => cmd_cost_io::OutputFormat::Json,
        other => {
            return Err(CliError::new(format!(
                "unknown --format \"{other}\"; expected \"text\" or \"json\""
            )));
        }
    };
    cmd_cost_io::run(root, format, args.top, args.pin_rot).map_err(CliError::new)
}
