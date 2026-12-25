macro_rules! model {
    ($(#[$meta:meta])* pub struct $name:ident { $($body:tt)* }) => {
        $crate::macros::model! { @field [$(#[$meta])*] $name [$name] [] [] [] [] [] $($body)* }
    };
    ($(#[$meta:meta])* pub struct $name:ident($($(#[$req_attr:meta])* $req:ident: $req_ty:ty),* $(,)?) { $($body:tt)* }) => {
        $crate::macros::model! {
            @field [$(#[$meta])*] $name [$name] [] [$($(#[$req_attr])* $req: $req_ty),*] [] [] [] $($body)*
        }
    };
    ($(#[$meta:meta])* pub struct $name:ident on $builder:ident.$on:ident { $($body:tt)* }) => {
        $crate::macros::model! {
            @field [$(#[$meta])*] $name [$builder] [$on .] [] [] [] [] $($body)*
        }
    };
    ($(#[$meta:meta])* pub struct $name:ident via $builder:ident.$via:ident { $($body:tt)* }) => {
        $crate::macros::model! {
            @field [$(#[$meta])*] $name [$builder<$name>] [$via .] [] [] [] [] $($body)*
        }
    };

    (@field [$($meta:tt)*] $name:ident [$target:ty] [$($via:tt)*] [$($req:tt)*]
        [$($fields:tt)*] [$($defaults:tt)*] [$($setters:tt)*]
        $(#[$attr:meta])* $field:ident: async fn($args:ty) -> $out:ty, $($rest:tt)*
    ) => {
        $crate::macros::model! { @field [$($meta)*] $name [$target] [$($via)*] [$($req)*]
            [$($fields)*
                $(#[$attr])*
                #[serde(skip_serializing_if = "Option::is_none")]
                pub $field: Option<$crate::Function<$args, $out>>,]
            [$($defaults)* $field: None,]
            [$($setters)*
                pub fn $field<M>(mut self, $field: impl $crate::IntoFunction<$args, $out, M>) -> Self {
                    self.$($via)*$field = Some($field.into_function());
                    self
                }]
            $($rest)*
        }
    };
    (@field [$($meta:tt)*] $name:ident [$target:ty] [$($via:tt)*] [$($req:tt)*]
        [$($fields:tt)*] [$($defaults:tt)*] [$($setters:tt)*]
        $(#[$attr:meta])* $field:ident: fn($args:ty) -> $out:ty, $($rest:tt)*
    ) => {
        $crate::macros::model! { @field [$($meta)*] $name [$target] [$($via)*] [$($req)*]
            [$($fields)*
                $(#[$attr])*
                #[serde(skip_serializing_if = "Option::is_none")]
                pub $field: Option<$crate::SyncFunction<$args, $out>>,]
            [$($defaults)* $field: None,]
            [$($setters)*
                pub fn $field(mut self, $field: impl Fn($args) -> $out + Send + Sync + 'static) -> Self {
                    self.$($via)*$field = Some($crate::SyncFunction::new($field));
                    self
                }]
            $($rest)*
        }
    };
    (@field [$($meta:tt)*] $name:ident [$target:ty] [$($via:tt)*] [$($req:tt)*]
        [$($fields:tt)*] [$($defaults:tt)*] [$($setters:tt)*]
        $(#[$attr:meta])* $field:ident: Option<$ty:ty>, $($rest:tt)*
    ) => {
        $crate::macros::model! { @field [$($meta)*] $name [$target] [$($via)*] [$($req)*]
            [$($fields)*
                $(#[$attr])*
                #[serde(skip_serializing_if = "Option::is_none")]
                pub $field: Option<$ty>,]
            [$($defaults)* $field: None,]
            [$($setters)*
                pub fn $field(mut self, $field: impl Into<$ty>) -> Self {
                    self.$($via)*$field = Some($field.into());
                    self
                }]
            $($rest)*
        }
    };
    (@field [$($meta:tt)*] $name:ident [$target:ty] [$($via:tt)*] [$($req:tt)*]
        [$($fields:tt)*] [$($defaults:tt)*] [$($setters:tt)*]
        $(#[$attr:meta])* $field:ident: Toggle<$ty:ty>, $($rest:tt)*
    ) => {
        $crate::macros::model! { @field [$($meta)*] $name [$target] [$($via)*] [$($req)*]
            [$($fields)*
                $(#[$attr])*
                #[serde(skip_serializing_if = "Toggle::is_unset")]
                pub $field: Toggle<$ty>,]
            [$($defaults)* $field: Toggle::Unset,]
            [$($setters)*
                pub fn $field(mut self, $field: impl Into<Toggle<$ty>>) -> Self {
                    self.$($via)*$field = $field.into();
                    self
                }]
            $($rest)*
        }
    };
    (@field [$($meta:tt)*] $name:ident [$target:ty] [$($via:tt)*] [$($req:tt)*]
        [$($fields:tt)*] [$($defaults:tt)*] [$($setters:tt)*]
        $(#[$attr:meta])* $field:ident: Vec<$ty:ty>, $($rest:tt)*
    ) => {
        $crate::macros::model! { @field [$($meta)*] $name [$target] [$($via)*] [$($req)*]
            [$($fields)*
                $(#[$attr])*
                #[serde(skip_serializing_if = "Vec::is_empty")]
                pub $field: Vec<$ty>,]
            [$($defaults)* $field: Vec::new(),]
            [$($setters)*
                pub fn $field(mut self, $field: impl IntoIterator<Item = impl Into<$ty>>) -> Self {
                    self.$($via)*$field = $field.into_iter().map(Into::into).collect();
                    self
                }]
            $($rest)*
        }
    };
    (@field [$($meta:tt)*] $name:ident [$target:ty] [$($via:tt)*] [$($req:tt)*]
        [$($fields:tt)*] [$($defaults:tt)*] [$($setters:tt)*]
        $(#[$attr:meta])* $field:ident: bool, $($rest:tt)*
    ) => {
        $crate::macros::model! { @field [$($meta)*] $name [$target] [$($via)*] [$($req)*]
            [$($fields)*
                $(#[$attr])*
                #[serde(skip_serializing_if = "std::ops::Not::not")]
                pub $field: bool,]
            [$($defaults)* $field: false,]
            [$($setters)*
                pub fn $field(mut self, $field: bool) -> Self {
                    self.$($via)*$field = $field;
                    self
                }]
            $($rest)*
        }
    };
    (@field [$($meta:tt)*] $name:ident [$target:ty] [$($via:tt)*] [$($req:tt)*]
        [$($fields:tt)*] [$($defaults:tt)*] [$($setters:tt)*]
        $(#[$attr:meta])* $field:ident: $ty:ty = $default:expr, $($rest:tt)*
    ) => {
        $crate::macros::model! { @field [$($meta)*] $name [$target] [$($via)*] [$($req)*]
            [$($fields)* $(#[$attr])* pub $field: $ty,]
            [$($defaults)* $field: $default,]
            [$($setters)*
                pub fn $field(mut self, $field: impl Into<$ty>) -> Self {
                    self.$($via)*$field = $field.into();
                    self
                }]
            $($rest)*
        }
    };
    (@field [$($meta:tt)*] $name:ident [$target:ty] [$($via:tt)*] [$($req:tt)*]
        [$($fields:tt)*] [$($defaults:tt)*] [$($setters:tt)*]
        $(#[$attr:meta])* $field:ident: $ty:ty, $($rest:tt)*
    ) => {
        $crate::macros::model! { @field [$($meta)*] $name [$target] [$($via)*] [$($req)*]
            [$($fields)*] [$($defaults)*] [$($setters)*]
            $(#[$attr])* $field: $ty = Default::default(), $($rest)*
        }
    };

    (@field [$($meta:tt)*] $name:ident [$target:ty] [$($via:tt)*]
        [$($(#[$req_attr:meta])* $req:ident: $req_ty:ty),*]
        [$($fields:tt)*] [$($defaults:tt)*] [$($setters:tt)*]
    ) => {
        $($meta)*
        #[serde(rename_all = "camelCase", default)]
        pub struct $name {
            $($(#[$req_attr])* pub $req: $req_ty,)*
            $($fields)*
        }

        impl Default for $name {
            fn default() -> Self {
                Self { $($req: Default::default(),)* $($defaults)* }
            }
        }

        impl $name {
            pub fn new($($req: impl Into<$req_ty>),*) -> Self {
                Self { $($req: $req.into(),)* $($defaults)* }
            }
        }

        impl $target {
            $($setters)*
        }
    };
}

pub(crate) use model;
