use std::{backtrace::Backtrace, panic};

use cargohold_contracts::PRINTED;
use tracing::error;

pub(crate) fn report() {
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        previous(info);
        let message = info.payload_as_str().unwrap_or("panicked");
        let place = info.location().map(ToString::to_string).unwrap_or_default();
        error!(
            target: PRINTED,
            {
                "code.location" = place,
                "exception.message" = message,
                "exception.stacktrace" = %Backtrace::force_capture(),
                "exception.type" = "panic",
            },
            "panicked at {place}: {message}",
        );
    }));
}
