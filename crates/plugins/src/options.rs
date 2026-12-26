macro_rules! options {
    ($(#[$meta:meta])* pub struct $name:ident { $($body:tt)* }) => {
        $crate::options::options! { @field [$(#[$meta])*] $name [] [] $($body)* }
    };

    (@field [$($meta:tt)*] $name:ident [$($fields:tt)*] [$($setters:tt)*]
        $field:ident: async fn($args:ty) -> $out:ty, $($rest:tt)*
    ) => {
        $crate::options::options! { @field [$($meta)*] $name
            [$($fields)* pub $field: Option<::cargohold_contracts::Function<$args, $out>>,]
            [$($setters)*
                pub fn $field<M>(
                    mut self,
                    $field: impl ::cargohold_contracts::IntoFunction<$args, $out, M>,
                ) -> Self {
                    self.$field = Some($field.into_function());
                    self
                }]
            $($rest)*
        }
    };
    (@field [$($meta:tt)*] $name:ident [$($fields:tt)*] [$($setters:tt)*]
        $field:ident: [async fn($args:ty) -> $out:ty], $($rest:tt)*
    ) => {
        $crate::options::options! { @field [$($meta)*] $name
            [$($fields)* pub $field: Vec<::cargohold_contracts::Function<$args, $out>>,]
            [$($setters)*
                pub fn $field<M>(
                    mut self,
                    $field: impl ::cargohold_contracts::IntoFunction<$args, $out, M>,
                ) -> Self {
                    self.$field.push($field.into_function());
                    self
                }]
            $($rest)*
        }
    };
    (@field [$($meta:tt)*] $name:ident [$($fields:tt)*] [$($setters:tt)*]
        $field:ident: fn($args:ty) -> $out:ty, $($rest:tt)*
    ) => {
        $crate::options::options! { @field [$($meta)*] $name
            [$($fields)* pub $field: Option<::cargohold_contracts::SyncFunction<$args, $out>>,]
            [$($setters)*
                pub fn $field<R: Into<$out>>(
                    mut self,
                    $field: impl Fn($args) -> R + Send + Sync + 'static,
                ) -> Self {
                    let function = move |args: $args| $field(args).into();
                    self.$field = Some(::cargohold_contracts::SyncFunction::new(function));
                    self
                }]
            $($rest)*
        }
    };
    (@field [$($meta:tt)*] $name:ident [$($fields:tt)*] [$($setters:tt)*]
        $field:ident: Option<$ty:ty>, $($rest:tt)*
    ) => {
        $crate::options::options! { @field [$($meta)*] $name
            [$($fields)* pub $field: Option<$ty>,]
            [$($setters)*
                pub fn $field(mut self, $field: impl Into<$ty>) -> Self {
                    self.$field = Some($field.into());
                    self
                }]
            $($rest)*
        }
    };
    (@field [$($meta:tt)*] $name:ident [$($fields:tt)*] [$($setters:tt)*]
        $field:ident: Vec<$ty:ty>, $($rest:tt)*
    ) => {
        $crate::options::options! { @field [$($meta)*] $name
            [$($fields)* pub $field: Vec<$ty>,]
            [$($setters)*
                pub fn $field(mut self, $field: impl IntoIterator<Item = impl Into<$ty>>) -> Self {
                    self.$field = $field.into_iter().map(Into::into).collect();
                    self
                }]
            $($rest)*
        }
    };
    (@field [$($meta:tt)*] $name:ident [$($fields:tt)*] [$($setters:tt)*]
        $field:ident: $ty:ty, $($rest:tt)*
    ) => {
        $crate::options::options! { @field [$($meta)*] $name
            [$($fields)* pub $field: $ty,]
            [$($setters)*
                pub fn $field(mut self, $field: impl Into<$ty>) -> Self {
                    self.$field = $field.into();
                    self
                }]
            $($rest)*
        }
    };

    (@field [$($meta:tt)*] $name:ident [$($fields:tt)*] [$($setters:tt)*]) => {
        $($meta)*
        #[derive(Clone, Debug, Default)]
        pub struct $name {
            $($fields)*
        }

        impl $name {
            pub fn new() -> Self {
                Self::default()
            }

            $($setters)*
        }
    };
}

pub(crate) use options;
