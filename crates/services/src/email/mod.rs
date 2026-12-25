mod console;
mod resend;
mod smtp;

use cargohold_contracts::EmailMessage;

pub use console::{ConsoleEmail, console_email};
pub use resend::{ResendEmail, resend_email};
pub use smtp::{SmtpEmail, smtp_email};

fn redirect(message: &mut EmailMessage, recipient: Option<&String>) {
    if let Some(recipient) = recipient {
        message.to = vec![recipient.clone()];
        message.cc.clear();
        message.bcc.clear();
    }
}
