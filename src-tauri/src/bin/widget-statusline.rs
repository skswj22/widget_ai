// Stays a console program: a windowless one would open a console for the command it forwards to.
use std::io::{self, Read};
use widget_ai_lib::{claude_link, statusline};

fn main() -> io::Result<()> {
    let mut input = Vec::new();
    io::stdin().read_to_end(&mut input)?;
    if let Some(path) = statusline::location() {
        let _ = statusline::save_limits(&path, &input, chrono::Utc::now().timestamp());
    }
    let mut args = std::env::args_os().skip(1);
    if let Some(command) = args.next() {
        if command == "--managed" {
            let paths = claude_link::LinkPaths::current()?;
            let previous = claude_link::previous_command(&paths)?;
            let shell = args.next().unwrap_or_default();
            let code = statusline::forward_managed(
                previous.as_deref(),
                &shell,
                &input,
                &mut io::stdout(),
            )?;
            std::process::exit(code);
        }
        let code = statusline::forward(
            &command,
            &args.collect::<Vec<_>>(),
            &input,
            &mut io::stdout(),
        )?;
        std::process::exit(code)
    }
    Ok(())
}
