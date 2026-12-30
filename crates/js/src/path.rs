use cargohold_contracts::{Error, Result};

use crate::View;

pub(crate) fn text_of(value: impl crate::Js, name: &str) -> Result<String> {
    match value.view() {
        View::Text(text) => Ok(text.into()),
        _ => Err(Error::internal(format!(
            "The \"{name}\" argument must be of type string. Received {}",
            value.to_text()
        ))
        .with_name("TypeError")),
    }
}

pub fn basename(path: impl crate::Js, suffix: impl crate::Js) -> Result<String> {
    let path = text_of(path, "path")?;
    let own = path.trim_end_matches('/');
    let name = own.rsplit('/').next().unwrap_or_default();
    if suffix.is_undefined() {
        return Ok(name.into());
    }
    let suffix = text_of(suffix, "suffix")?;
    Ok(match name.strip_suffix(&*suffix) {
        Some(start) if !start.is_empty() => start.into(),
        Some(_) if path.ends_with('/') || path.contains('/') => name.into(),
        Some(_) => String::new(),
        None => name.into(),
    })
}

pub fn dirname(path: impl crate::Js) -> Result<String> {
    let path = text_of(path, "path")?;
    let own = path.trim_end_matches('/');
    Ok(match own.rfind('/') {
        _ if path.is_empty() => ".".into(),
        _ if own.is_empty() => "/".into(),
        Some(0) => "/".into(),
        Some(1) if own.starts_with("//") => "//".into(),
        Some(at) => own[..at].into(),
        None => ".".into(),
    })
}

pub fn extname(path: impl crate::Js) -> Result<String> {
    let name = basename(path, None::<String>)?;
    Ok(match name.rfind('.') {
        None | Some(0) => String::new(),
        Some(_) if name == ".." => String::new(),
        Some(at) => name[at..].into(),
    })
}

pub fn join_paths<const N: usize>(paths: [Option<String>; N]) -> Result<String> {
    let mut joined = Vec::new();
    for path in paths {
        let path = text_of(path, "path")?;
        if !path.is_empty() {
            joined.push(path);
        }
    }
    let joined = joined.join("/");
    if joined.is_empty() {
        return Ok(".".into());
    }
    let is_absolute = joined.starts_with('/');
    let mut parts = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            ".." if is_absolute => {}
            part => parts.push(part),
        }
    }
    let mut path = parts.join("/");
    if path.is_empty() && !is_absolute {
        path.push('.');
    }
    if joined.ends_with('/') && !path.is_empty() {
        path.push('/');
    }
    Ok(match is_absolute {
        true => format!("/{path}"),
        false => path,
    })
}

pub fn is_absolute(path: impl crate::Js) -> Result<bool> {
    Ok(text_of(path, "path")?.starts_with('/'))
}

pub fn working_folder() -> String {
    let folder = std::env::current_dir();
    folder.map_or_else(
        |_| "/".into(),
        |folder| folder.to_string_lossy().into_owned(),
    )
}

pub fn resolved_path<const N: usize>(paths: [Option<String>; N]) -> Result<String> {
    let mut resolved = working_folder();
    for path in paths {
        let path = text_of(path, "paths")?;
        match path.starts_with('/') {
            true => resolved = path,
            false => {
                resolved.push('/');
                resolved.push_str(&path);
            }
        }
    }
    let path = join_paths([Some(resolved)])?;
    Ok(match path.trim_end_matches('/') {
        "" => "/".into(),
        path => path.into(),
    })
}

pub fn app_path(path: &str) -> String {
    resolved_path([Some(path.into())]).unwrap_or_else(|_| path.into())
}

pub fn relative_path(from: impl crate::Js, to: impl crate::Js) -> Result<String> {
    let from = resolved_path([Some(text_of(from, "from")?)])?;
    let to = resolved_path([Some(text_of(to, "to")?)])?;
    let parts = |path: &str| -> Vec<String> {
        let parts = path.split('/').filter(|part| !part.is_empty());
        parts.map(String::from).collect()
    };
    let (from, to) = (parts(&from), parts(&to));
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut steps = vec![String::from(".."); from.len() - shared];
    steps.extend(to.into_iter().skip(shared));
    Ok(steps.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_taken_apart_like_in_node() {
        for (path, name, short, directory, extension) in [
            ("", "", "", ".", ""),
            ("/", "", "", "/", ""),
            ("//a", "a", "a", "//", ""),
            ("a//b//", "b", "b", "a/", ""),
            ("/a/b/index.html", "index.html", "index", "/a/b", ".html"),
            ("/x/.html", ".html", ".html", "/x", ""),
            (".html", ".html", "", ".", ""),
            ("a.html.html/", "a.html.html", "a.html", ".", ".html"),
            ("..", "..", "..", ".", ""),
            ("...", "...", "...", ".", "."),
        ] {
            assert_eq!(basename(path, None::<String>).unwrap(), name, "{path}");
            assert_eq!(basename(path, ".html").unwrap(), short, "{path}");
            assert_eq!(dirname(path).unwrap(), directory, "{path}");
            assert_eq!(extname(path).unwrap(), extension, "{path}");
        }
        assert!(basename(1, None::<String>).is_err());
    }

    #[test]
    fn paths_are_joined_like_in_node() {
        for (one, two, joined) in [
            ("", "", "."),
            ("a", "..", "."),
            ("/a", "../../b/", "/b/"),
            ("a/./b", "../../../c", "../c"),
            ("a/", "", "a/"),
            ("/", "..", "/"),
        ] {
            let paths = [one, two].map(|path| Some(path.to_string()));
            assert_eq!(join_paths(paths).unwrap(), joined, "{one} {two}");
        }
    }

    #[test]
    fn paths_are_resolved_like_in_node() {
        let resolved = |paths: [&str; 3]| resolved_path(paths.map(|path| Some(path.into())));
        assert_eq!(resolved(["/a", "b/", "../c"]).unwrap(), "/a/c");
        assert_eq!(resolved(["/a", "/b", ""]).unwrap(), "/b");
        assert_eq!(resolved(["/", "..", ""]).unwrap(), "/");
        let here = working_folder();
        assert_eq!(app_path("a/./b"), format!("{here}/a/b"));
        assert_eq!(app_path("."), here);
        assert!(is_absolute("/a").unwrap() && !is_absolute("a/b").unwrap());
        for (from, to, between) in [
            ("/a/b/c", "/a/d", "../../d"),
            ("/a", "/a", ""),
            ("/a", "/a/b/c/", "b/c"),
            ("a/b", "a", ".."),
        ] {
            assert_eq!(relative_path(from, to).unwrap(), between);
        }
    }
}
