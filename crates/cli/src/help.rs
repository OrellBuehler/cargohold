use cargohold_contracts::Command;

use crate::options::{Input, Inputs, Parse};

const SMALLEST_WRAP: usize = 40;

fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

fn wrap(text: &str, width: usize) -> String {
    if width < SMALLEST_WRAP {
        return text.into();
    }
    let mut lines = Vec::new();
    for line in text.lines() {
        let mut current = String::new();
        let mut rest = line.trim_end();
        while !rest.is_empty() {
            let word = rest.len() - rest.trim_start().len();
            let end = rest[word..].find(char::is_whitespace);
            let end = end.map_or(rest.len(), |end| word + end);
            let chunk = &rest[..end];
            if !current.is_empty() && length(&current) + length(chunk) > width {
                lines.push(std::mem::take(&mut current));
                current.push_str(chunk.trim_start());
            } else {
                current.push_str(chunk);
            }
            rest = &rest[end..];
        }
        lines.push(current);
    }
    lines.join("\n")
}

fn describe(input: &Input) -> String {
    let Parse::Choices(choices) = &input.parse else {
        return input.description.clone();
    };
    let choices: Vec<_> = choices
        .iter()
        .map(|choice| format!("\"{choice}\""))
        .collect();
    let choices = format!("(choices: {})", choices.join(", "));
    match input.description.is_empty() {
        true => choices,
        false => format!("{} {choices}", input.description),
    }
}

fn argument_name(input: &Input) -> String {
    match input.is_list {
        true => format!("[{}...]", input.field),
        false => format!("[{}]", input.field),
    }
}

struct Section {
    title: String,
    items: Vec<(String, String)>,
}

fn format(usage: &str, description: &str, sections: &[Section], width: usize) -> String {
    let items = sections.iter().flat_map(|section| &section.items);
    let longest = items
        .map(|(term, _)| length(term))
        .max()
        .unwrap_or_default();
    let mut output = format!("Usage: {usage}\n\n");
    if !description.is_empty() {
        output += &format!("{}\n\n", wrap(description, width));
    }
    for section in sections.iter().filter(|section| !section.items.is_empty()) {
        output += &format!("{}\n", section.title);
        for (term, description) in &section.items {
            if description.is_empty() {
                output += &format!("  {term}\n");
                continue;
            }
            let remaining = width.saturating_sub(longest + 4);
            let indent = format!("\n{}", " ".repeat(longest + 4));
            let description = wrap(description, remaining).replace('\n', &indent);
            let padding = " ".repeat(longest - length(term) + 2);
            output += &format!("  {term}{padding}{description}\n");
        }
        output += "\n";
    }
    output.pop();
    output
}

fn options(inputs: &[Input]) -> Section {
    let help = Input::option("help", "-h, --help", "display help for command");
    Section {
        title: "Options:".into(),
        items: inputs
            .iter()
            .chain([&help])
            .filter(|input| !input.is_hidden)
            .map(|input| (input.flags.clone(), describe(input)))
            .collect(),
    }
}

fn term(name: &str, command: &Command) -> String {
    let alias = command.aliases.first();
    alias.map_or_else(|| name.into(), |alias| format!("{name}|{alias}"))
}

pub(crate) fn command_help(
    program: &str,
    name: &str,
    command: &Command,
    inputs: &Inputs,
    width: usize,
) -> String {
    let arguments: String = inputs
        .arguments
        .iter()
        .map(|argument| format!(" {}", argument_name(argument)))
        .collect();
    let usage = format!("{program} {} [options]{arguments}", term(name, command));
    let has_description = inputs
        .arguments
        .iter()
        .any(|argument| !argument.description.is_empty());
    let items = inputs
        .arguments
        .iter()
        .filter(|_| has_description)
        .map(|argument| (argument.field.clone(), describe(argument)));
    let sections = [
        Section {
            title: "Arguments:".into(),
            items: items.collect(),
        },
        options(&inputs.options),
    ];
    let mut help = format(&usage, &command.description, &sections, width);
    if !command.examples.is_empty() {
        help += "\nExamples:\n";
        for example in &command.examples {
            help += &format!("  {example}\n");
        }
    }
    help
}

pub(crate) fn program_help<'a>(
    program: &str,
    description: &str,
    globals: &[Input],
    commands: impl Iterator<Item = (&'a str, &'a Command, &'a Inputs)>,
    width: usize,
) -> String {
    let mut sections = vec![options(globals)];
    for (name, command, inputs) in commands {
        let title = command.help_group.as_deref().unwrap_or("Commands:");
        let arguments: String = inputs
            .arguments
            .iter()
            .map(|argument| format!(" {}", argument_name(argument)))
            .collect();
        let item = (
            format!("{} [options]{arguments}", term(name, command)),
            command.description.clone(),
        );
        match sections[1..]
            .iter_mut()
            .find(|section| section.title == title)
        {
            Some(section) => section.items.push(item),
            None => sections.push(Section {
                title: title.into(),
                items: vec![item],
            }),
        }
    }
    let usage = format!("{program} [options] [command]");
    format(&usage, description, &sections, width)
}
