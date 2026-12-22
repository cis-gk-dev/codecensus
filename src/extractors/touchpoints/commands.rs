//! Services that a program reaches through their own command line tool, and the
//! addresses and credentials a Dockerfile names.

use crate::report::ProviderKind;

use super::names::Hit;
use super::vendors::COMMANDS;
use super::Seen;

/// The provider of a program, by its name or path.
pub(super) fn named(program: &str) -> Option<ProviderKind> {
    let name = program.rsplit('/').next().unwrap_or(program);
    COMMANDS
        .iter()
        .find(|(command, _, _)| *command == name)
        .map(|(_, provider, _)| *provider)
}

/// Words that run the command after them.
const RUNNERS: &[&str] = &[
    "sudo", "exec", "time", "npx", "bunx", "pnpx", "if", "then", "!",
];

/// The providers of the commands in a shell line. A command is a known program
/// at the start of a part, and a word that belongs to it.
pub(super) fn in_line(line: &str) -> impl Iterator<Item = ProviderKind> + '_ {
    line.split(['|', '&', ';', '(', ')', '`', '"', '\'', '!', '\n'])
        .filter_map(|part| {
            let mut words = part
                .split_whitespace()
                .skip_while(|word| RUNNERS.contains(word) || word.contains('='));
            let provider = named(words.next()?)?;
            let next = words.next()?;
            COMMANDS
                .iter()
                .any(|(_, of, after)| *of == provider && after.contains(&next))
                .then_some(provider)
        })
}

fn is_comment(line: &str) -> bool {
    line.trim_start().starts_with('#')
}

fn hits(line: &str, number: usize, seen: &mut Seen) {
    for provider in in_line(line) {
        seen.line = number as u64 + 1;
        seen.use_of(Hit::Provider(provider));
    }
}

/// A shell script, Makefile or the like: its commands. Printed text is none.
pub(super) fn of_script(text: &str, seen: &mut Seen) {
    for (number, line) in text.lines().enumerate() {
        let start = line.trim_start().trim_start_matches(['@', '-']);
        if !is_comment(line) && !start.starts_with("echo ") && !start.starts_with("printf ") {
            hits(line, number, seen);
        }
    }
}

/// Words a Dockerfile puts in front of a command.
const INSTRUCTIONS: &[&str] = &["RUN ", "CMD ", "ENTRYPOINT "];

/// A Dockerfile: its commands, the hosts of its URLs and the credentials it
/// names.
pub(super) fn of_dockerfile(text: &str, seen: &mut Seen) {
    for (number, line) in text.lines().enumerate() {
        if is_comment(line) {
            continue;
        }
        let line = line.trim_start();
        let command = INSTRUCTIONS.iter().find_map(|i| line.strip_prefix(i));
        hits(command.unwrap_or(line), number, seen);
        seen.line = number as u64 + 1;
        // A word is one address, whatever other address its path holds.
        for word in line.split(|c: char| c.is_whitespace() || "\"';,)|".contains(c)) {
            if let Some(at) = ["https://", "http://"]
                .iter()
                .filter_map(|s| word.find(s))
                .min()
            {
                // `credential.<url>.helper` is a setting of git.
                let url = word[at..].strip_suffix(".helper").unwrap_or(&word[at..]);
                seen.url(url);
            }
        }
        tokens(line, seen);
    }
}

/// The names of credentials among the words of a text.
pub(super) fn tokens(text: &str, seen: &mut Seen) {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|word| word.len() <= 60 && word.contains('_'))
        .for_each(|word| seen.token(word));
}

#[cfg(test)]
mod tests {
    use super::in_line;
    use crate::report::ProviderKind as E;

    #[test]
    fn a_command_needs_its_place_and_its_word() {
        for line in [
            "gh pr create",
            "cd x && gh api /user",
            "GH_TOKEN=a sudo /usr/bin/gh auth status",
            "git config a.helper '!gh auth git-credential'",
        ] {
            assert_eq!(in_line(line).collect::<Vec<_>>(), [E::Github], "{line}");
        }
        for line in [
            "gh",
            "install gh pr",
            "gh is missing",
            "weigh pr",
            "apt-get install gh",
        ] {
            assert_eq!(in_line(line).count(), 0, "{line}");
        }
    }
}
