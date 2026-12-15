use std::{
    any::{Any, TypeId},
    collections::HashMap,
    fmt::Debug,
    hash::Hash,
    ops::{Deref, DerefMut},
    str::FromStr,
};

use faststr::FastStr;

#[derive(Default, Debug)]
pub struct TypeMap(HashMap<TypeId, Box<dyn Any + Sync + Send>>);

impl TypeMap {
    pub fn insert<T: 'static + Sync + Send>(&mut self, v: T) {
        self.0.insert(TypeId::of::<T>(), Box::new(v));
    }

    pub fn get<T: 'static>(&self) -> Option<&T> {
        self.0
            .get(&TypeId::of::<T>())
            .map(|v| v.downcast_ref().unwrap())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn contains<T: 'static>(&self) -> bool {
        self.0.contains_key(&TypeId::of::<T>())
    }

    pub fn remove<T: 'static>(&mut self) {
        self.0.remove(&TypeId::of::<T>());
    }
}

crate::newtype_index!(pub struct TagId { .. });

#[derive(Default, Debug)]
pub struct Tags(TypeMap);

impl Deref for Tags {
    type Target = TypeMap;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for Tags {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

#[macro_export]
macro_rules! tags {
    {
        $($value: expr_2021),*
    } => {
        {
            let mut tags = $crate::tags::Tags::default();
            $(
                tags.insert($value);
            )*
            tags
        }
    };
}

#[macro_export]
macro_rules! new_type {

    {$(#[$attr:meta])* $v:vis struct $name:ident;$($rest:tt)*} => {
        $(#[$attr])*
        $v struct $name;

        $crate::new_type!($($rest)*);
    };

    {$(#[$attr:meta])* $v:vis struct $name:ident(pub $inner:ty);$($rest:tt)*} => {
        $(#[$attr])*
        $v struct $name(pub $inner);

        impl ::std::ops::Deref for $name {
            type Target = $inner;

            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }

        impl ::std::ops::DerefMut for $name {
            fn deref_mut(&mut self) -> &mut Self::Target {
                &mut self.0
            }
        }

        $crate::new_type!($($rest)*);
    };

    {} => {};
}

pub mod thrift {
    pub struct EntryMessage;
}

#[derive(Clone)]
pub struct PilotaName(pub FastStr);

pub trait Annotation: FromStr {
    const KEY: &'static str;
}

impl FromStr for PilotaName {
    type Err = std::convert::Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self(FastStr::new(s)))
    }
}

impl Annotation for PilotaName {
    const KEY: &'static str = "pilota.name";
}

#[derive(Debug)]
pub struct RustType(pub FastStr);

impl PartialEq<str> for RustType {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl FromStr for RustType {
    type Err = std::convert::Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self(FastStr::new(s)))
    }
}

impl Annotation for RustType {
    const KEY: &'static str = "pilota.rust_type";
}

#[derive(Debug)]
pub struct RustWrapperArc(pub bool);

impl FromStr for RustWrapperArc {
    type Err = std::convert::Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self(s == "true"))
    }
}

impl Annotation for RustWrapperArc {
    const KEY: &'static str = "pilota.rust_wrapper_arc";
}

#[derive(Clone)]
pub struct SerdeAttribute(pub FastStr);

impl FromStr for SerdeAttribute {
    type Err = std::convert::Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self(FastStr::new(s)))
    }
}

impl Annotation for SerdeAttribute {
    const KEY: &'static str = "pilota.serde_attribute";
}

/// IDL annotations carried as `(key, value)` pairs in IDL order, for custom
/// plugins to interpret.
///
/// Only the keys configured with `Builder::pass_through_annotations` are
/// kept and any annotations pilota does not recognise is dropped.
#[derive(Clone, Debug, Default)]
pub struct PassthroughAnnotations(pub Vec<(FastStr, FastStr)>);

impl PassthroughAnnotations {
    /// The first value of `key`, the way most tag readers resolve duplicates.
    pub fn get(&self, key: &str) -> Option<&FastStr> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
}

#[derive(Debug)]
pub struct KeepUnknownFields(pub bool);

impl FromStr for KeepUnknownFields {
    type Err = std::convert::Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self(s == "true"))
    }
}

pub mod protobuf {
    #[derive(Copy, Clone, PartialEq, Eq)]
    pub enum ProstType {
        SInt32,
        SInt64,
        Fixed32,
        Fixed64,
        SFixed32,
        SFixed64,
    }

    new_type! {
        #[derive(Debug)]
        pub struct OneOf;

        pub struct Repeated;

        pub struct ClientStreaming;
        pub struct ServerStreaming;
        pub struct Deprecated(pub bool);

        pub struct OptionalRepeated(pub bool);
    }
}
