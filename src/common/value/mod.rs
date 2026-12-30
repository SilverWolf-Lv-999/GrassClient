mod color;
mod number;
pub use color::ColorValue;

pub use number::NumberValue;
use std::{cell::Cell, rc::Rc};

#[derive(Clone)]
pub struct Shared<T>(Rc<Cell<T>>);

impl<T: Copy> Shared<T> {
    pub fn new(value: T) -> Self {
        Self(Rc::new(Cell::new(value)))
    }
    pub fn get(&self) -> T {
        self.0.get()
    }
    pub fn set(&self, value: T) {
        self.0.set(value)
    }
}

pub type BooleanValue = Shared<bool>;
pub type BindValue = Shared<Option<u16>>;

#[derive(Clone)]
pub enum Value {
    Boolean(BooleanValue),
    Number(NumberValue),
    Color(ColorValue),
    Bind(BindValue),
}

macro_rules! value_types {
    ($($ty:ty => $kind:ident),*) => {$(
        impl From<$ty> for Value {
            fn from(value:$ty)->Self{Self::$kind(value)}
        }
    )*};
}

value_types!(BooleanValue=>Boolean, NumberValue=>Number, ColorValue=>Color, BindValue=>Bind);

#[derive(Clone)]
pub struct Setting {
    pub key: &'static str,
    pub name: &'static str,
    pub value: Value,
}

#[derive(Default)]
pub struct Settings(Vec<Setting>);

impl Settings {
    pub fn register<T: Clone + Into<Value>>(
        &mut self,
        key: &'static str,
        name: &'static str,
        value: T,
    ) -> T {
        assert!(self.get(key).is_none(), "Duplicate setting {key}");
        self.0.push(Setting {
            key,
            name,
            value: value.clone().into(),
        });
        value
    }

    pub fn iter(&self) -> impl Iterator<Item = &Setting> {
        self.0.iter()
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.iter().find(|s| s.key == key).map(|s| &s.value)
    }
}
