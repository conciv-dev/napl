use std::env;
use std::path::PathBuf;
use std::process::exit;

fn main() {
    let argv: Vec<String> = env::args().collect();
    let invoked = argv
        .first()
        .map(PathBuf::from)
        .and_then(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().to_string())
        })
        .unwrap_or_default();
    let mut rest: Vec<String> = argv.iter().skip(1).cloned().collect();
    let agent_alias = invoked == "napl-agent";
    let verb = match rest.first().cloned() {
        Some(first) if first == "agent" || first == "serve" => {
            rest.remove(0);
            first
        }
        _ if agent_alias => "agent".to_string(),
        _ => String::new(),
    };
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let code = match verb.as_str() {
        "agent" => napl_usage_proxy::agent::run(&cwd, &rest),
        "serve" => napl_usage_proxy::proxy::serve(&rest),
        _ => {
            eprintln!("usage: napl agent [--upstream <url>] -- <command> [args]");
            eprintln!("       napl agent --stop");
            2
        }
    };
    exit(code);
}
