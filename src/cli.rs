//! Command line arguments.

use crate::install::Step;
use crate::model::View;
use crate::render;

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Command {
    /// No arguments: start resident if needed, and open the panel.
    Open,
    /// Start resident without showing anything.
    Background,
    Quit,
    /// A step of the installer or uninstaller.
    Setup(Step),
}

pub enum Parsed {
    Run {
        command: Command,
        /// Test mode: a separate instance name and settings directory.
        instance: Option<String>,
        settings_dir: Option<String>,
    },
    Render(render::Options),
}

pub fn parse(args: &[String]) -> Result<Parsed, String> {
    let mut command = Command::Open;
    let (mut instance, mut settings_dir) = (None, None);
    let mut out = None;
    let (mut view, mut dark, mut query) = (View::Symbols, None, String::new());
    let mut card = false;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .cloned()
                .ok_or_else(|| format!("{arg} needs a value"))
        };
        match arg.as_str() {
            "--background" => command = Command::Background,
            "--setup-check" => command = Command::Setup(Step::Check),
            "--setup-stop" => command = Command::Setup(Step::Stop),
            "--setup-run" => command = Command::Setup(Step::Run),
            "--setup-finish" => {
                let at_logon = match value()?.as_str() {
                    "on" => true,
                    "off" => false,
                    other => return Err(format!("unknown choice {other}")),
                };
                command = Command::Setup(Step::Finish { at_logon });
            }
            "--setup-remove" => command = Command::Setup(Step::Remove { data: false }),
            "--delete-data" => match command {
                Command::Setup(Step::Remove { .. }) => {
                    command = Command::Setup(Step::Remove { data: true });
                }
                _ => return Err("--delete-data goes after --setup-remove".into()),
            },
            "--quit" => command = Command::Quit,
            "--instance" => {
                let name = value()?;
                if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric()) {
                    return Err("an instance name is letters and digits".into());
                }
                instance = Some(name);
            }
            "--settings-dir" => settings_dir = Some(value()?),
            "--render" => out = Some(value()?),
            "--view" => {
                view = match value()?.as_str() {
                    "emoji" => View::Emoji,
                    "symbols" => View::Symbols,
                    // The Symbols view with its drawing card up.
                    "draw" => {
                        card = true;
                        View::Symbols
                    }
                    other => return Err(format!("unknown view {other}")),
                }
            }
            "--theme" => {
                dark = Some(match value()?.as_str() {
                    "light" => false,
                    "dark" => true,
                    other => return Err(format!("unknown theme {other}")),
                })
            }
            "--query" => query = value()?,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(match out {
        Some(out) => Parsed::Render(render::Options {
            out,
            view,
            card,
            dark,
            query,
        }),
        None => Parsed::Run {
            command,
            instance,
            settings_dir,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> Result<Parsed, String> {
        parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn commands() {
        let command = |args: &[&str]| match run(args) {
            Ok(Parsed::Run { command, .. }) => command,
            _ => panic!("{args:?}"),
        };
        assert_eq!(command(&[]), Command::Open);
        assert_eq!(command(&["--background"]), Command::Background);
        assert_eq!(command(&["--quit"]), Command::Quit);
        let finish = |at_logon| Command::Setup(Step::Finish { at_logon });
        assert_eq!(command(&["--setup-finish", "on"]), finish(true));
        assert_eq!(command(&["--setup-finish", "off"]), finish(false));
        assert_eq!(
            command(&["--setup-remove", "--delete-data"]),
            Command::Setup(Step::Remove { data: true })
        );
        assert_eq!(command(&["--setup-check"]), Command::Setup(Step::Check));
    }

    #[test]
    fn render_options() {
        let args = [
            "--render", "a.png", "--view", "draw", "--theme", "dark", "--query", "pi",
        ];
        let Ok(Parsed::Render(o)) = run(&args) else {
            panic!("not a render");
        };
        assert_eq!(
            (o.view, o.card, o.dark, o.query.as_str()),
            (View::Symbols, true, Some(true), "pi")
        );
    }

    #[test]
    fn bad_arguments() {
        for args in [
            &["--nope"][..],
            &["--render"],
            &["--instance", "a b"],
            &["--view", "x"],
            &["--install"],
            &["--delete-data"],
            &["--setup-finish", "maybe"],
        ] {
            assert!(run(args).is_err(), "{args:?}");
        }
    }
}
