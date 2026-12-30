//! The errors of the copy rules (`copy_rules`): each reason a copy is not of
//! the type TypeScript gives it, as a spread's, a rest's and an
//! `Object.assign`'s message, with its row and its repair. It decides
//! nothing.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use super::built_ins::GivenBuiltIn;
use super::given::GivenMember;
use super::instances::InstanceMember;
use super::{Lost, Rules, assign};
use crate::ast::Ast;
use crate::diagnostic::Stc;
use crate::prelude::{Node, TypeId};
use crate::quoting::quoted_source;

/// An error of a copy.
pub(super) struct Finding {
    pub(super) code: Stc,
    pub(super) row: &'static str,
    pub(super) message: String,
    pub(super) help: String,
}

impl Finding {
    /// An error of the family of a class's instance.
    pub(super) fn class_form(row: &'static str, message: String, help: &str) -> Self {
        Self {
            code: Stc::ClassForm,
            row,
            message,
            help: help.to_string(),
        }
    }
}

/// The row of a spread and of an object rest of a value of a type made from a
/// built-in's.
const BUILT_IN_INTERFACE: &str = "built-in-interface-copy";

/// The row of an `Object.assign` of such a value, and of a function or a
/// primitive that a call gives a type parameter.
const ASSIGN_OF_BUILT_IN: &str = "object-assign-of-built-in-interface";

/// The repair of a copy of `this`.
const FIELDS_BY_INTERFACE: &str =
    "copy the fields by name, or spread a value typed by an interface of the fields";

/// The repair of a copy of a value of a wider type.
const FIELDS_BY_TYPE: &str =
    "copy the fields by name, or spread a value of an object type of the fields alone";

/// The repair of a copy of a value the runtime makes.
const PROPERTIES_BY_NAME: &str = "copy the needed properties explicitly, by name";

/// The repair of a rest of a value of a wider type.
const REST_BY_TYPE: &str =
    "read the fields by name, or take the rest of a value of an object type of the fields alone";

/// The repair of a source of `Object.assign` of a wider type.
const ASSIGN_BY_TYPE: &str =
    "copy the fields by name, or assign a value of an object type of the fields alone";

/// The repair of a source of a type parameter, for which a call gives a value
/// the runtime makes.
const ASSIGN_BY_NAME: &str = "give the call an object of the needed properties, each by name (`{ size: value.size }`), or assign them by name";

/// The repair of a source of a type parameter, for which a call gives a
/// class's instance.
const ASSIGN_BY_CALL: &str = "give the call a value typed by its fields alone (`const fields: { id: string } = value`), or assign the fields by name";

/// The repair of a source of a type parameter, for which a call gives a value
/// that is no object.
const ASSIGN_AFTER_TEST: &str = "return what is no object before the copy (`if (typeof value !== \"object\" || value === null) return value;`), or bound the type parameter by an object type of named fields (`T extends { id: string }`)";

impl Rules<'_, '_, '_> {
    /// The error of the spread of a value of the type `ty`.
    pub(super) fn spread_finding(&mut self, ty: TypeId, lost: Lost) -> Finding {
        match lost {
            Lost::This { mapped } => Finding::class_form(
                if mapped {
                    "this-mapped-spread"
                } else {
                    "this-spread"
                },
                "a spread of `this` copies its own fields only, not its class's methods"
                    .to_string(),
                FIELDS_BY_INTERFACE,
            ),
            Lost::BuiltIn(built_in) => {
                let (name, lost) = self.built_in(built_in);
                let is_array = self.checker.is_array_or_tuple_type(built_in);
                Finding {
                    code: Stc::SpreadBuiltIn,
                    row: if is_array || self.is_collection(built_in) {
                        "spread-built-in"
                    } else {
                        "spread-built-in-instance"
                    },
                    message: format!("cannot spread `{name}`, which is no plain object: {lost}"),
                    help: if is_array {
                        "copy an array with `[...xs]`, or the needed properties by name".to_string()
                    } else {
                        PROPERTIES_BY_NAME.to_string()
                    },
                }
            }
            Lost::Inherited { instance, member } => {
                let (name, member) = (self.text(instance), self.name(member));
                Finding {
                    code: Stc::SpreadBuiltIn,
                    row: "built-in-subclass-spread",
                    message: format!(
                        "cannot spread `{name}`, whose class extends a built-in: the copy has the fields its class declares, and no `{member}`, which its type gives it"
                    ),
                    help: PROPERTIES_BY_NAME.to_string(),
                }
            }
            Lost::OfBuiltIn { held, member } => {
                let (name, member) = (self.text(held), self.name(member));
                Finding {
                    code: Stc::SpreadBuiltIn,
                    row: BUILT_IN_INTERFACE,
                    message: format!(
                        "cannot spread `{name}`, whose type is made from a built-in's: the copy has the value's own enumerable fields, and no `{member}`, which its type gives it"
                    ),
                    help: PROPERTIES_BY_NAME.to_string(),
                }
            }
            Lost::Interface { interface, member } => {
                let (name, member) = (self.text(interface), self.name(member));
                Finding::class_form(
                    "interface-instance-spread",
                    format!(
                        "a spread of a value of the interface `{name}` copies its own fields only: the method or accessor `{member}` that `{name}` declares may be its class's"
                    ),
                    FIELDS_BY_TYPE,
                )
            }
            Lost::Instance {
                found: InstanceMember { class, member },
                of_interface,
            } => {
                let (name, member) = (self.text(ty), self.name(member));
                let class = self.name(class);
                Finding::class_form(
                    if of_interface {
                        "interface-function-property-spread"
                    } else {
                        "object-instance-spread"
                    },
                    format!(
                        "a spread of a value of type `{name}` copies its own fields only: the value may be a `{class}`, whose `{member}` is its class's"
                    ),
                    FIELDS_BY_TYPE,
                )
            }
            Lost::BoundInstance { bound } => {
                let (name, bound) = (self.text(ty), self.text(bound));
                Finding::class_form(
                    "generic-instance-spread",
                    format!(
                        "a spread of a value of type `{name}` copies its own fields only, and is no `{bound}`, which TypeScript types it as"
                    ),
                    FIELDS_BY_TYPE,
                )
            }
            Lost::Bound {
                parameter,
                admitted,
            } => self.generic(("generic-spread", "spread"), parameter, admitted),
        }
    }

    /// The error of a spread or a rest (`row`, `what`) of a value of the type
    /// parameter `parameter`.
    pub(super) fn generic(
        &mut self,
        (row, what): (&'static str, &str),
        parameter: TypeId,
        admitted: &str,
    ) -> Finding {
        let name = self.text(parameter);
        Finding {
            code: Stc::GenericCopy,
            row,
            message: format!(
                "TypeScript types this {what} as `{name}`, but it is a plain object, and `{name}` may be {admitted}"
            ),
            help: format!(
                "bound `{name}` by an object type of named fields (`{name} extends {{ id: string }}`)"
            ),
        }
    }

    /// The error of the rest of a value of the type `ty` (row
    /// `instance-rest`, O-578). A rest of a type parameter's value, and of
    /// `this`, has rows of its own.
    pub(super) fn rest_finding(&mut self, ty: TypeId, lost: Lost) -> Option<Finding> {
        const ROW: &str = "instance-rest";
        Some(match lost {
            Lost::BuiltIn(built_in) => {
                let (name, lost) = self.built_in(built_in);
                Finding {
                    code: Stc::SpreadBuiltIn,
                    row: ROW,
                    message: format!(
                        "cannot take an object rest of `{name}`, which is no plain object: {lost}"
                    ),
                    help: if self.checker.is_array_or_tuple_type(built_in) {
                        "take an array's rest with `[first, ...rest]`, or read the needed properties by name"
                    } else {
                        "read the needed properties explicitly, by name"
                    }
                    .to_string(),
                }
            }
            Lost::Inherited { instance, member } => {
                let (name, member) = (self.text(instance), self.name(member));
                Finding {
                    code: Stc::SpreadBuiltIn,
                    row: ROW,
                    message: format!(
                        "cannot take an object rest of `{name}`, whose class extends a built-in: the rest has the fields its class declares, and no `{member}`, which its type gives it"
                    ),
                    help: "read the needed properties explicitly, by name".to_string(),
                }
            }
            Lost::OfBuiltIn { held, member } => {
                let (name, member) = (self.text(held), self.name(member));
                Finding {
                    code: Stc::SpreadBuiltIn,
                    row: BUILT_IN_INTERFACE,
                    message: format!(
                        "cannot take an object rest of `{name}`, whose type is made from a built-in's: the rest has the value's own enumerable fields, and no `{member}`, which its type gives it"
                    ),
                    help: "read the needed properties explicitly, by name".to_string(),
                }
            }
            Lost::Interface { interface, member } => {
                let (name, member) = (self.text(interface), self.name(member));
                Finding::class_form(
                    ROW,
                    format!(
                        "an object rest of a value of the interface `{name}` copies its own fields only: the method or accessor `{member}` that `{name}` declares may be its class's"
                    ),
                    REST_BY_TYPE,
                )
            }
            Lost::Instance {
                found: InstanceMember { class, member },
                ..
            } => {
                let (name, member) = (self.text(ty), self.name(member));
                let class = self.name(class);
                Finding::class_form(
                    ROW,
                    format!(
                        "an object rest of a value of type `{name}` copies its own fields only: the value may be a `{class}`, whose `{member}` is its class's"
                    ),
                    REST_BY_TYPE,
                )
            }
            Lost::This { .. } | Lost::BoundInstance { .. } | Lost::Bound { .. } => return None,
        })
    }

    /// The error of a source of the type `ty` of an `Object.assign` whose
    /// value is used (O-169 and rows `object-assign-held-instance`, O-582, and
    /// `object-assign-of-built-in-interface`, O-670).
    /// What else a source may be, the call's type says (O-215 to O-217).
    pub(super) fn source_finding(&mut self, ty: TypeId, lost: &Lost) -> Option<Finding> {
        match *lost {
            Lost::Interface { interface, member } => {
                let (interface, member) = (self.text(interface), self.name(member));
                Some(Finding::class_form(
                    "interface-instance-spread",
                    format!(
                        "`Object.assign` copies the own fields only of a value of the interface `{interface}`: the method or accessor `{member}` that `{interface}` declares may be its class's"
                    ),
                    ASSIGN_BY_TYPE,
                ))
            }
            Lost::Instance {
                found: InstanceMember { class, member },
                ..
            } => {
                let (name, member) = (self.text(ty), self.name(member));
                let class = self.name(class);
                Some(Finding::class_form(
                    "object-assign-held-instance",
                    format!(
                        "`Object.assign` copies the own fields only of a value of type `{name}`: the value may be a `{class}`, whose `{member}` is its class's"
                    ),
                    ASSIGN_BY_TYPE,
                ))
            }
            Lost::OfBuiltIn { held, member } => {
                let (name, member) = (self.text(held), self.name(member));
                Some(Finding::class_form(
                    ASSIGN_OF_BUILT_IN,
                    format!(
                        "`Object.assign` copies the own enumerable fields only of a value of type `{name}`, which is made from a built-in's: the copy has no `{member}`, which its type gives it"
                    ),
                    PROPERTIES_BY_NAME,
                ))
            }
            Lost::This { .. }
            | Lost::BuiltIn(_)
            | Lost::Inherited { .. }
            | Lost::BoundInstance { .. }
            | Lost::Bound { .. } => None,
        }
    }

    /// The error of a source of the type `ty` of an `Object.assign` whose
    /// value is used, for whose type parameter a call gives a value of the
    /// member `given` (O-582 and rows `object-assign-parameter-built-in`,
    /// O-637, and `object-assign-of-built-in-interface`, O-670).
    pub(super) fn given_finding(&mut self, ty: TypeId, given: GivenMember) -> Finding {
        let name = self.text(ty);
        let (row, given, help) = match given {
            GivenMember::OfInstance(InstanceMember { class, member }) => {
                let (class, member) = (self.name(class), self.name(member));
                (
                    "object-assign-held-instance",
                    format!("a `{class}`, whose `{member}` is its class's"),
                    ASSIGN_BY_CALL,
                )
            }
            GivenMember::OfHeld { held, member } => {
                let (held, member) = (self.text(held), self.name(member));
                (
                    "object-assign-held-instance",
                    format!("a value of type `{held}`, whose `{member}` may be its class's"),
                    ASSIGN_BY_CALL,
                )
            }
            GivenMember::OfBuiltIn(GivenBuiltIn {
                value,
                member,
                of_interface,
            }) => {
                let (built_in, member) = (self.text(value), self.name(member));
                (
                    if of_interface {
                        ASSIGN_OF_BUILT_IN
                    } else {
                        "object-assign-parameter-built-in"
                    },
                    format!("a `{built_in}`, whose `{member}` is no field that is copied"),
                    ASSIGN_BY_NAME,
                )
            }
            GivenMember::OfFunction {
                function,
                is_called,
            } => {
                let function = self.text(function);
                let used = if is_called { "called" } else { "constructed" };
                (
                    ASSIGN_OF_BUILT_IN,
                    format!(
                        "a `{function}`, a function, and the copy is an object that cannot be {used}"
                    ),
                    ASSIGN_AFTER_TEST,
                )
            }
            GivenMember::OfPrimitive { primitive } => {
                let primitive = self.text(primitive);
                (
                    ASSIGN_OF_BUILT_IN,
                    format!("a `{primitive}`, and the copy is an object, no `{primitive}`"),
                    ASSIGN_AFTER_TEST,
                )
            }
        };
        Finding::class_form(
            row,
            format!(
                "`Object.assign` copies the own fields only of a value of type `{name}`: a call gives it {given}"
            ),
            help,
        )
    }

    /// The name of the built-in's type `built_in`, and what a copy of its
    /// value lacks.
    fn built_in(&mut self, built_in: TypeId) -> (String, &'static str) {
        // (`Uint8Array`, `RegExpExecArray`: their elements are their own.)
        let number = self.checker.number_type;
        let has_elements = self.checker.is_array_or_tuple_type(built_in)
            || self
                .checker
                .get_index_type_of_type(built_in, number)
                .is_some();
        let lost = if has_elements {
            "the copy has its elements, and no `length` nor method, which its type gives it"
        } else {
            "the copy has none of the members its type gives it"
        };
        (self.text(built_in), lost)
    }
}

/// The error of what a source of `Object.assign`, of the source `root`,
/// writes and its target does not take.
pub(super) fn misfit_finding(ast: &Ast, root: Node, misfit: &assign::Misfit) -> Finding {
    let assign::Misfit {
        kind,
        at,
        onto,
        property,
        onto_property,
        written,
        member,
        is_union,
        can_spread,
    } = misfit;
    let (source, target) = (
        quoted_source(ast, root, *at),
        quoted_source(ast, root, *onto),
    );
    let typed = if *is_union {
        format!("onto `{target}`, of a union, of which one member's {onto_property} is `{member}`")
    } else {
        format!("onto `{target}`, whose {onto_property} TypeScript goes on typing as `{member}`")
    };
    let help = if *kind == assign::Kind::Inferred {
        format!(
            "assign a value of type `{member}`: test it for `undefined` and `null` first, or give one in its place (`value ?? fallback`)"
        )
    } else if *kind == assign::Kind::IndexSignature {
        format!(
            "assign the properties by name, each a value of its member's type (`{{ name: value }}`): a key of `{source}` may be any of the target's"
        )
    } else if *is_union {
        "assign a value of a whole member of the union, or narrow the target to one member first"
            .to_string()
    } else if *can_spread {
        format!(
            "assign a value of type `{member}`, or build a new object that TypeScript types by both: `{{ ...target, ...source }}`"
        )
    } else {
        format!("assign a value of type `{member}`")
    };
    Finding {
        code: Stc::ObjectAssignMember,
        row: match kind {
            assign::Kind::Property => "object-assign-member-type",
            assign::Kind::IndexSignature => "object-assign-index-source",
            assign::Kind::Inferred => "object-assign-inferred-source",
        },
        message: format!(
            "`Object.assign` writes {property} of `{source}`, of type `{written}`, {typed}"
        ),
        help,
    }
}
