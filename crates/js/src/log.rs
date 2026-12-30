use crate::{Js, View, stringify};

pub fn text(message: impl Js) -> String {
    match message.view() {
        View::Array(_) | View::Object(_) => stringify(message),
        _ => message.to_text(),
    }
}

pub fn error(message: impl Js) {
    tracing::error!("{}", text(message));
}

pub fn warn(message: impl Js) {
    tracing::warn!("{}", text(message));
}

pub fn info(message: impl Js) {
    tracing::info!("{}", text(message));
}

pub fn debug(message: impl Js) {
    tracing::debug!("{}", text(message));
}
