const WIDTH: isize = 120;

#[derive(Debug)]
pub(super) enum Doc {
    Text(String),
    Line,
    Soft,
    Hard,
    Concat(Vec<Doc>),
    Indent(Box<Doc>),
    Group(Box<Doc>, bool),
    IfBreak(&'static str, &'static str),
    AfterOperator(Box<Doc>),
}

pub(super) fn text(value: impl Into<String>) -> Doc {
    Doc::Text(value.into())
}

pub(super) fn indent(docs: Vec<Doc>) -> Doc {
    Doc::Indent(Box::new(Doc::Concat(docs)))
}

pub(super) fn group(docs: Vec<Doc>) -> Doc {
    Doc::Group(Box::new(Doc::Concat(docs)), false)
}

pub(super) fn join(docs: Vec<Doc>, separator: impl Fn() -> Vec<Doc>) -> Doc {
    let mut joined = Vec::new();
    for doc in docs {
        if !joined.is_empty() {
            joined.extend(separator());
        }
        joined.push(doc);
    }
    Doc::Concat(joined)
}

fn break_groups(doc: &mut Doc) -> bool {
    match doc {
        Doc::Hard => true,
        Doc::Concat(docs) => {
            let mut breaks = false;
            for doc in docs {
                breaks |= break_groups(doc);
            }
            breaks
        }
        Doc::Indent(doc) | Doc::AfterOperator(doc) => break_groups(doc),
        Doc::Group(doc, breaks) => {
            *breaks |= break_groups(doc);
            *breaks
        }
        Doc::Text(_) | Doc::Line | Doc::Soft | Doc::IfBreak(..) => false,
    }
}

fn width(text: &str) -> isize {
    text.chars()
        .map(|char| match u32::from(char) {
            0x300..=0x36f | 0x200b..=0x200d | 0xfe00..=0xfe0f => 0,
            0x1100..=0x115f
            | 0x2e80..=0x303e
            | 0x3041..=0xa4cf
            | 0xac00..=0xd7a3
            | 0xf900..=0xfaff
            | 0xfe30..=0xfe6f
            | 0xff00..=0xff60
            | 0xffe0..=0xffe6
            | 0x1f300..=0x1f64f
            | 0x1f680..=0x1f6ff
            | 0x1f900..=0x1f9ff
            | 0x20000..=0x3fffd => 2,
            _ => 1,
        })
        .sum()
}

#[derive(Clone, Copy)]
struct Command<'a> {
    indent: usize,
    breaks: bool,
    doc: &'a Doc,
}

fn fits(next: Command<'_>, rest: &[Command<'_>], mut remaining: isize) -> bool {
    let mut rest = rest.iter().rev();
    let mut commands = vec![next];
    while remaining >= 0 {
        let Some(command) = commands.pop().or_else(|| rest.next().copied()) else {
            return true;
        };
        let with = |doc, breaks| Command {
            doc,
            breaks,
            ..command
        };
        match command.doc {
            Doc::Text(text) => remaining -= width(text),
            Doc::Hard => return true,
            Doc::Line | Doc::Soft if command.breaks => return true,
            Doc::Line => remaining -= 1,
            Doc::Soft => {}
            Doc::Concat(docs) => {
                commands.extend(docs.iter().rev().map(|doc| with(doc, command.breaks)));
            }
            Doc::Indent(doc) => commands.push(with(doc, command.breaks)),
            Doc::Group(doc, breaks) => commands.push(with(doc, *breaks || command.breaks)),
            Doc::IfBreak(broken, flat) => {
                remaining -= width(if command.breaks { broken } else { flat });
            }
            Doc::AfterOperator(doc) => {
                if command.breaks {
                    return true;
                }
                remaining -= 1;
                commands.push(with(doc, command.breaks));
            }
        }
    }
    false
}

pub(super) fn print(mut doc: Doc) -> String {
    break_groups(&mut doc);
    let mut output = String::new();
    let mut position = 0;
    let mut commands = vec![Command {
        indent: 0,
        breaks: true,
        doc: &doc,
    }];
    while let Some(command) = commands.pop() {
        let Command {
            indent,
            breaks,
            doc,
        } = command;
        let mut write = |text: &str| {
            output.push_str(text);
            position += width(text);
        };
        match doc {
            Doc::Text(text) => write(text),
            Doc::IfBreak(broken, flat) => write(if breaks { broken } else { flat }),
            Doc::Line if !breaks => write(" "),
            Doc::Soft if !breaks => {}
            Doc::Line | Doc::Soft | Doc::Hard => {
                output.truncate(output.trim_end_matches([' ', '\t']).len());
                output.push('\n');
                output.extend(std::iter::repeat_n(' ', indent));
                position = isize::try_from(indent).unwrap_or(WIDTH);
            }
            Doc::Concat(docs) => {
                commands.extend(docs.iter().rev().map(|doc| Command { doc, ..command }));
            }
            Doc::Indent(doc) => commands.push(Command {
                indent: indent + 2,
                breaks,
                doc,
            }),
            Doc::Group(doc, is_broken) => {
                let flat = Command {
                    indent,
                    breaks: false,
                    doc,
                };
                let is_flat = !is_broken && (!breaks || fits(flat, &commands, WIDTH - position));
                commands.push(Command {
                    breaks: !is_flat,
                    ..flat
                });
            }
            Doc::AfterOperator(doc) => {
                let flat = Command {
                    indent,
                    breaks,
                    doc,
                };
                let is_flat = !breaks || {
                    commands.push(flat);
                    let is_flat = fits(
                        Command {
                            indent,
                            breaks: false,
                            doc: &Doc::Line,
                        },
                        &commands,
                        WIDTH - position,
                    );
                    commands.pop();
                    is_flat
                };
                if is_flat {
                    output.push(' ');
                    position += 1;
                    commands.push(flat);
                } else {
                    let indent = indent + 2;
                    output.push('\n');
                    output.extend(std::iter::repeat_n(' ', indent));
                    position = isize::try_from(indent).unwrap_or(WIDTH);
                    commands.push(Command { indent, ..flat });
                }
            }
        }
    }
    output
}
