use std::sync::Arc;

use protobuf::{UnknownFields, UnknownValueRef};

use crate::{ir, parser::protobuf::WellKnownFileName, rir::Path, symbol::Ident, ty::Ty};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExtendeeIndex {
    pub extendee_kind: ExtendeeKind,
    pub tag_id: u32,
}

impl From<ir::ext::pb::ExtendeeIndex> for ExtendeeIndex {
    fn from(index: ir::ext::pb::ExtendeeIndex) -> Self {
        ExtendeeIndex {
            extendee_kind: index.extendee_kind.into(),
            tag_id: index.tag_id,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Extendee {
    pub name: Ident,
    pub index: ExtendeeIndex,
    pub extendee_ty: ExtendeeType,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExtendeeType {
    pub field_ty: FieldType,
    pub item_ty: Ty,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Copy)]
pub enum ExtendeeKind {
    File,
    Message,
    Field,
    Enum,
    EnumValue,
    Service,
    Method,
    Oneof,
}

impl From<ir::ext::pb::ExtendeeKind> for ExtendeeKind {
    fn from(kind: ir::ext::pb::ExtendeeKind) -> Self {
        match kind {
            ir::ext::pb::ExtendeeKind::File => ExtendeeKind::File,
            ir::ext::pb::ExtendeeKind::Message => ExtendeeKind::Message,
            ir::ext::pb::ExtendeeKind::Field => ExtendeeKind::Field,
            ir::ext::pb::ExtendeeKind::Enum => ExtendeeKind::Enum,
            ir::ext::pb::ExtendeeKind::EnumValue => ExtendeeKind::EnumValue,
            ir::ext::pb::ExtendeeKind::Service => ExtendeeKind::Service,
            ir::ext::pb::ExtendeeKind::Method => ExtendeeKind::Method,
            ir::ext::pb::ExtendeeKind::Oneof => ExtendeeKind::Oneof,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FieldType {
    Bool,
    Int32,
    Int64,
    UInt32,
    UInt64,
    Float,
    Double,
    String,
    Bytes,
    Message,
    Enum,
}

impl From<ir::ext::pb::FieldType> for FieldType {
    fn from(field_ty: ir::ext::pb::FieldType) -> Self {
        match field_ty {
            ir::ext::pb::FieldType::Bool => FieldType::Bool,
            ir::ext::pb::FieldType::Int32 => FieldType::Int32,
            ir::ext::pb::FieldType::Int64 => FieldType::Int64,
            ir::ext::pb::FieldType::UInt32 => FieldType::UInt32,
            ir::ext::pb::FieldType::UInt64 => FieldType::UInt64,
            ir::ext::pb::FieldType::Float => FieldType::Float,
            ir::ext::pb::FieldType::Double => FieldType::Double,
            ir::ext::pb::FieldType::String => FieldType::String,
            ir::ext::pb::FieldType::Bytes => FieldType::Bytes,
            ir::ext::pb::FieldType::Message => FieldType::Message,
            ir::ext::pb::FieldType::Enum => FieldType::Enum,
        }
    }
}

/// The options used by a file or an item
/// - the index of each used option, once per value, so a repeated option can
///   appear several times
/// - the unknown fields that hold the values of the used options
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct UsedOptions(pub Vec<ExtendeeIndex>, pub(crate) UnknownFields);

impl UsedOptions {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Returns the value of an option, or the last one if it has several.
    ///
    /// If the option is a message whose fields are set one by one, this is only
    /// the last part of the message, see [`get_all`](Self::get_all).
    ///
    /// The value can be decoded with the extractors in `pilota::pb::extension`:
    ///
    /// ```
    /// use pilota::pb::extension::{OptionValueExtractor, UInt32OptionValueExtractor};
    /// use pilota_build::middle::ext::pb::{ExtendeeIndex, ExtendeeKind, UsedOptions};
    ///
    /// fn service_id(options: &UsedOptions) -> Option<u32> {
    ///     let index = ExtendeeIndex {
    ///         extendee_kind: ExtendeeKind::Service,
    ///         tag_id: 10001,
    ///     };
    ///     UInt32OptionValueExtractor::get_from_unknown(options.get(&index)?).ok()
    /// }
    ///
    /// assert_eq!(service_id(&UsedOptions::default()), None);
    /// ```
    pub fn get(&self, index: &ExtendeeIndex) -> Option<UnknownValueRef<'_>> {
        self.get_all(index).pop()
    }

    /// Returns all the values of an option. There are several if the option is
    /// repeated, or if it is a message whose fields are set one by one, in
    /// which case each value holds a part of the message.
    pub fn get_all(&self, index: &ExtendeeIndex) -> Vec<UnknownValueRef<'_>> {
        if !self.0.contains(index) {
            return Vec::new();
        }
        self.1
            .iter()
            .filter(|(tag_id, _)| *tag_id == index.tag_id)
            .map(|(_, value)| value)
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Extendees(pub Vec<Arc<Extendee>>);

impl Extendees {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FileExts {
    pub well_known_file_name: WellKnownFileName,
    pub extendees: Extendees,
    pub used_options: UsedOptions,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ModExts {
    pub extendees: Extendees,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ItemExts {
    pub used_options: UsedOptions,
    pub parent: Option<Path>,
}
