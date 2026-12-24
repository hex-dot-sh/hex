//! `@deriving(Http.Contract)` (D143, D330, T425): a record type as the
//! contract of the routes of a variant with `@deriving(Http.Route)`, which
//! `@routes(...)` names. Each field is named after a constructor of the
//! routes, with its first letter in lower case, and its type is what the
//! route answers; a function type `body => answer` means the route takes a
//! body.
//!
//! Here are its attributes and the names it adds beside the type; the
//! checker (`check/contract.rs`) checks the table against the routes and
//! gives the type of its handlers, whose fields are functions and which
//! is generic in the handlers' error, more than [`NewType`] can say.

use super::{
    ArgKind, Attr, AttrSchema, Capability, Cx, Derived, Deriver, NewKind, NewName, Place, Shape,
};

pub const ATTRIBUTES: &[AttrSchema] = &[AttrSchema {
    name: "routes",
    place: Place::Type,
    args: Some(&[ArgKind::Type]),
    optional: 0,
    meaning: "the type of the routes",
    example: "(Routes.t)",
}];

pub struct ContractDerive;

/// The name of the type of the handlers of the contract `type_name`:
/// `handlers` for `t`, as `Api.handlers`, else `apiHandlers` for `api`.
/// The name of the client type beside the contract type `type_name`.
pub fn client_name(type_name: &str) -> String {
    if type_name == "t" {
        "client".to_string()
    } else {
        format!("{type_name}Client")
    }
}

pub fn handlers_name(type_name: &str) -> String {
    if type_name == "t" {
        "handlers".to_string()
    } else {
        format!("{type_name}Handlers")
    }
}

impl Deriver for ContractDerive {
    fn name(&self) -> &'static str {
        "Http.Contract"
    }

    fn capabilities(&self) -> &'static [Capability] {
        &[Capability::NewTypes]
    }

    fn attributes(&self) -> &'static [AttrSchema] {
        ATTRIBUTES
    }

    /// The checker derives it itself (`check/contract.rs`).
    fn derive(&self, _shape: &Shape, _cx: &mut Cx) -> Option<Derived> {
        None
    }

    fn new_names(&self, type_name: &str, _attrs: &[Attr]) -> Vec<NewName> {
        vec![
            NewName {
                kind: NewKind::Type,
                role: "handlers",
                name: handlers_name(type_name),
            },
            NewName {
                kind: NewKind::Type,
                role: "client",
                name: client_name(type_name),
            },
        ]
    }
}
