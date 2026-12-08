use std::fmt;

use futures::future::BoxFuture;
use kameo::Reply;

use super::{OutgoingMessage, Role};

pub struct Confirmation(Box<dyn FnOnce(Role) -> BoxFuture<'static, OutgoingMessage> + Send + Sync>);

impl Confirmation {
    pub fn new<F, R>(confirm: F) -> Self
    where
        F: FnOnce(Role) -> R + Send + Sync + 'static,
        R: Future<Output = OutgoingMessage> + Send + 'static,
    {
        Self(Box::new(move |role| Box::pin(confirm(role))))
    }

    pub async fn confirm(self, role: Role) -> OutgoingMessage {
        (self.0)(role).await
    }
}

impl fmt::Debug for Confirmation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Confirmation")
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Reply)]
pub struct CommandReply {
    pub message: OutgoingMessage,
    pub confirmations: Vec<Confirmation>,
}

impl CommandReply {
    #[must_use]
    pub fn markdown(&self) -> &str {
        self.message.markdown()
    }
}
