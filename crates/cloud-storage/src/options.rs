macro_rules! storage_options {
    ($storage:ident, $collection:ty) => {
        impl $storage {
            pub fn client_uploads(mut self, uploads: impl Into<$crate::ClientUploads>) -> Self {
                self.client_uploads = uploads.into();
                self
            }

            pub fn collection(
                mut self,
                slug: impl Into<String>,
                options: impl Into<$collection>,
            ) -> Self {
                self.collections.insert(slug.into(), options.into());
                self
            }

            pub fn enabled(mut self, is_enabled: bool) -> Self {
                self.is_enabled = is_enabled;
                self
            }

            pub fn use_composite_prefixes(mut self, uses: bool) -> Self {
                self.uses_composite_prefixes = uses;
                self
            }
        }
    };
}
