mod account;
mod adapter;
mod container;
mod copy;
mod segments;
mod storage;
#[cfg(test)]
mod tests;

pub use storage::AzureStorage;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContainerAccess {
    Blob,
    Container,
    #[default]
    Private,
}
