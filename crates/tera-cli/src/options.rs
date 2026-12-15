//! The options of the subcommands of the command line.
//!
//! The options are read by hand, so that the command line holds no dependency on a parser
//! and that every subcommand names the flags it knows.

use std::collections::BTreeMap;

/// The flags that hold no value.
///
/// A flag of this list is never followed by its value, so that the argument that comes after it
/// stays an argument of the subcommand. The list holds the flags of every subcommand, and a
/// subcommand that does not know one of them refuses it as an unknown flag.
const BOOLEAN_FLAGS: [&str; 2] = ["dry-run", "fake"];

/// The options of one subcommand.
#[derive(Debug, Default)]
pub struct Options {
    /// The value of every flag, by name.
    flags: BTreeMap<String, String>,
    /// The arguments that are not flags.
    positional: Vec<String>,
}

impl Options {
    /// Read the options of one subcommand, after its name.
    ///
    /// A flag is written `--name value` or `--name=value`. A flag without a value, such as
    /// `--dry-run`, holds an empty value.
    #[must_use]
    pub fn parse(args: &[String]) -> Self {
        let mut options = Self::default();
        let mut index = 0;
        while index < args.len() {
            let arg = &args[index];
            if let Some(flag) = arg.strip_prefix("--") {
                let (name, value) = if let Some((name, value)) = flag.split_once('=') {
                    (name.to_string(), value.to_string())
                } else {
                    let name = flag.to_string();
                    if BOOLEAN_FLAGS.contains(&name.as_str()) {
                        (name, String::new())
                    } else {
                        let value = args
                            .get(index + 1)
                            .filter(|next| !next.starts_with("--"))
                            .cloned()
                            .unwrap_or_default();
                        index += 1;
                        (name, value)
                    }
                };
                options.flags.insert(name, value);
            } else {
                options.positional.push(arg.clone());
            }
            index += 1;
        }
        options
    }

    /// The value of a flag, if the subcommand holds it.
    #[must_use]
    pub fn value(&self, name: &str) -> Option<&str> {
        self.flags.get(name).map(String::as_str)
    }

    /// Whether the subcommand holds a flag.
    #[must_use]
    pub fn has(&self, name: &str) -> bool {
        self.flags.contains_key(name)
    }

    /// The arguments that are not flags.
    #[must_use]
    pub fn positional(&self) -> &[String] {
        &self.positional
    }

    /// The name of a flag that the subcommand does not know.
    ///
    /// A flag that the subcommand does not know is a mistake of the caller, and the command
    /// line says so instead of ignoring it.
    #[must_use]
    pub fn unknown(&self, known: &[&str]) -> Option<&str> {
        self.flags
            .keys()
            .find(|name| !known.contains(&name.as_str()))
            .map(String::as_str)
    }
}

/// Whether the caller asks for the help of the subcommand.
#[must_use]
pub fn wants_help(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "--help" || arg == "-h")
}
