use std::cell::RefCell;
use std::ops::Deref;
use std::rc::Rc;
use std::io::Write;
use std::fmt::{ Debug, Formatter, Result as FmtResult };

use crate::parser::Expr;
use crate::state::{ Scope, State };
use crate::type_names::{ DefinedTypeName, TypeName };

pub trait Type {
    fn debug_type_name(&self) -> String;
    fn accepts(&self, other: DataType) -> bool;
}

pub trait Value {
    type Type;
    fn get_type(&self) -> Self::Type;
}

#[derive(Clone, PartialEq, Eq)]
pub enum DataType {
    U(Rc<UnionType>),
    F(FunctionType),
    Q(QuestionMarkType),
    B(ByteType),
}
impl DataType {

    pub fn assume_union(self) -> Result<Rc<UnionType>, String> {
        match self { Self::U(u) => Ok(u), _ => Err("type must be a union type".to_owned()) }
    }

    pub fn assume_function(self) -> Result<FunctionType, String> {
        match self { Self::F(f) => Ok(f), _ => Err("type must be a function type".to_owned()) }
    }

    pub fn as_type(&self) -> Box<dyn Type> {
        match self {
            Self::U(u) => Box::from((**u).clone()),
            Self::F(f) => Box::from((*f).clone()),
            Self::Q(q) => Box::from(*q),
            Self::B(b) => Box::from(*b),
        }
    }

    pub fn either_accepts(&self, other: DataType) -> bool {
        other.accepts(self.clone()) || self.accepts(other)
    }

}
impl Type for DataType {
    fn debug_type_name(&self) -> String {
        self.as_type().debug_type_name()
    }
    fn accepts(&self, other: DataType) -> bool {
        self.as_type().accepts(other)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum DataValue {
    U(UnionValue),
    F(Rc<FunctionValue>),
    B(u8),
}
impl DataValue {

    pub fn assume_union(self) -> Result<UnionValue, String> {
        match self { Self::U(u) => Ok(u), _ => Err(format!("value must be a union value, found {self:?}")) }
    }

    pub fn assume_function(self) -> Result<Rc<FunctionValue>, String> {
        match self { Self::F(f) => Ok(f), _ => Err(format!("value must be a function value, found {self:?}")) }
    }

    pub fn assume_byte(self) -> Result<u8, String> {
        match self { Self::B(b) => Ok(b), _ => Err(format!("value must be a byte value, found {self:?}")) }
    }

}
impl Value for DataValue {
    type Type = DataType;
    fn get_type(&self) -> Self::Type {
        match self {
            Self::U(u) => DataType::U(u.get_type()),
            Self::F(f) => DataType::F(f.get_type()),
            Self::B(_) => DataType::B(ByteType),
        }
    }
}
impl Debug for DataValue {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}", match self {
            Self::U(u) => format!("{u:?}"),
            Self::F(f) => format!("{f:?}"),
            Self::B(b) => format!("&{b:08b}"),
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct UnionVariant {
    pub index: usize,
    pub name: DefinedTypeName,
    pub field_types: Vec<DataType>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct UnionType {
    pub name: DefinedTypeName,
    pub variants: Vec<UnionVariant>,
}
impl UnionType {

    pub fn new(name: &DefinedTypeName, variants: &[(DefinedTypeName, &[TypeName])], scope: impl Deref<Target = Scope>) -> Result<Self, String> {
        Ok(Self {
            name: name.clone(),
            variants: variants.iter().enumerate().map(|(i, (name, type_names))| Ok(UnionVariant {
                index: i,
                name: name.clone(),
                field_types: type_names.iter().map(|type_name| type_name.resolve(&scope)).collect::<Result<Vec<_>, String>>()?,
            })).collect::<Result<Vec<_>, String>>()?,
        })
    }

    pub fn all_indices(&self) -> Vec<usize> {
        (0..self.variants.len()).collect()
    }

    pub fn variant(self: &Rc<Self>, variant_name: &DefinedTypeName) -> Result<(usize, UnionVariant), String> {
        let i = self.variants.iter().position(|UnionVariant { name, .. }| name == variant_name).ok_or(format!("could not find variant \"{}\"", variant_name.string()))?;
        Ok((i, self.variants[i].clone()))
    }

    pub fn type_name(&self) -> DefinedTypeName {
        self.name.clone()
    }

    pub fn debug_type_details(&self) -> String {
        format!("{}{{{}}}", self.name.string(), self.variants.iter().map(|UnionVariant { name: v_n, field_types: v_ts, .. }| format!("{}:{}", v_n.string(), v_ts.iter().map(|v_t| v_t.debug_type_name()).collect::<Vec<_>>().join(","))).collect::<Vec<_>>().join("|"))
    }

}
impl Type for UnionType {
    fn debug_type_name(&self) -> String {
        self.type_name().string()
    }
    fn accepts(&self, other: DataType) -> bool {
        other.assume_union().map_or(false, |other_u| *self == *other_u)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct UnionValue {
    pub variant_index: usize,
    pub values: Vec<DataValue>,
    pub u_type: Rc<UnionType>,
}
impl Value for UnionValue {
    type Type = Rc<UnionType>;
    fn get_type(&self) -> Self::Type {
        self.u_type.clone()
    }
}
impl Debug for UnionValue {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "U[{}/{}={:?}]::{}", self.variant_index, self.u_type.variants[self.variant_index].name.string(), self.values, self.u_type.type_name().string())
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct FunctionType {
    pub ret_type: Box<DataType>,
    pub arg_types: Vec<DataType>,
}
impl Type for FunctionType {
    fn debug_type_name(&self) -> String {
        format!("<{}{}>", self.ret_type.debug_type_name(), self.arg_types.iter().map(|t| format!(",{}", t.debug_type_name())).collect::<String>())
    }
    fn accepts(&self, other: DataType) -> bool {
        other.assume_function().map_or(false, |other_f|
            self.ret_type.accepts((*other_f.ret_type).clone()) &&
            self.arg_types.len() == other_f.arg_types.len() &&
            self.arg_types.iter().zip(&other_f.arg_types).all(|(s, o)| s.accepts(o.clone()))
        )
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum FunctionContents {
    Body {
        exprs: Vec<Expr>,
        param_names: Vec<String>,
    },
    Constructor {
        u_type: Rc<UnionType>,
        u_variant: UnionVariant,
    },
}

#[derive(Clone, PartialEq, Eq)]
pub struct FunctionValue {
    pub name: String,
    pub contents: FunctionContents,
    pub containing_scope: Rc<RefCell<Scope>>,
    pub f_type: FunctionType,
}
impl FunctionValue {

    pub fn run(self: &Rc<Self>, arg_vals: &[DataValue], state: &mut State) -> Result<(), String> {
        state.push_scope(Some(self.clone()));
        writeln!(state.trace_file(), "{}", self.name).expect("failed to write to trace");
        if self.f_type.arg_types.len() != arg_vals.len() { return Err(format!("function has {} parameter(s), but {} argument(s) were supplied", self.f_type.arg_types.len(), arg_vals.len())); }
        for (i, (arg_val, expected_arg_type)) in arg_vals.iter().zip(self.f_type.arg_types.clone()).enumerate() {
            if !expected_arg_type.either_accepts(arg_val.get_type()) { return Err(format!("the argument for parameter {i} has the wrong type in \"{:?}\": neither \"{}\" nor \"{}\" accepts the other", self, expected_arg_type.debug_type_name(), arg_val.get_type().debug_type_name())); }
        }
        match &self.contents {
            FunctionContents::Body { exprs, param_names } => {
                for (arg_val, param_name) in arg_vals.iter().zip(param_names) {
                    state.set_ret(arg_val.clone());
                    state.move_ret(param_name, &self.f_type.ret_type)?;
                }
                for expr in exprs { expr.run(state)?; }
            }
            FunctionContents::Constructor { u_type, u_variant } => {
                state.set_ret(DataValue::U(UnionValue { variant_index: u_variant.index, values: arg_vals.to_owned(), u_type: u_type.clone() }));
            },
        }
        state.pop_scope();
        Ok(())
    }

}
impl Value for FunctionValue {
    type Type = FunctionType;
    fn get_type(&self) -> Self::Type {
        self.f_type.clone()
    }
}
impl Debug for FunctionValue {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "F{{{}}}::{}", self.name, self.f_type.debug_type_name())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct QuestionMarkType;
impl Type for QuestionMarkType {
    fn debug_type_name(&self) -> String {
        "?".to_owned()
    }
    fn accepts(&self, _other: DataType) -> bool {
        true
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ByteType;
impl Type for ByteType {
    fn debug_type_name(&self) -> String {
        "#".to_owned()
    }
    fn accepts(&self, other: DataType) -> bool {
        other == DataType::B(ByteType)
    }
}