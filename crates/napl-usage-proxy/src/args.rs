pub fn flag_value(args: &[String], name: &str) -> Option<String> {
    let prefix = format!("{name}=");
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if arg == name {
            return args.get(index + 1).cloned();
        }
        if let Some(value) = arg.strip_prefix(&prefix) {
            return Some(value.to_string());
        }
        index += 1;
    }
    None
}

pub fn has_switch(args: &[String], name: &str) -> bool {
    args.iter().any(|arg| arg == name)
}

pub fn command_after_separator(args: &[String]) -> Option<Vec<String>> {
    let position = args.iter().position(|arg| arg == "--")?;
    let command: Vec<String> = args[position + 1..].to_vec();
    if command.is_empty() || command[0].is_empty() {
        return None;
    }
    Some(command)
}
