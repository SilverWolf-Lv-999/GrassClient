mod color;
mod list;
mod mode;
mod number;
pub use color::ColorValue;
pub use list::ListValue;
pub use mode::ModeValue;
pub use number::NumberValue;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Clone, Default)]
pub struct StringValue(Rc<RefCell<String>>);

impl StringValue {
    pub fn get(&self) -> String {
        self.0.borrow().clone()
    }

    pub fn set(&self, value: impl Into<String>) {
        *self.0.borrow_mut() = value.into();
    }
}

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
    String(StringValue),
    List(ListValue),
    Boolean(BooleanValue),
    Mode(ModeValue),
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

value_types!(StringValue=>String, ListValue=>List, BooleanValue=>Boolean, ModeValue=>Mode, NumberValue=>Number, ColorValue=>Color, BindValue=>Bind);

pub struct Setting {
    pub key: &'static str,
    pub name: &'static str,
    pub value: Value,
    condition: Option<Box<dyn Fn() -> bool>>,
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
            condition: None,
        });
        value
    }

    pub fn register_if<T: Clone + Into<Value>>(
        &mut self,
        key: &'static str,
        name: &'static str,
        value: T,
        condition: impl Fn() -> bool + 'static,
    ) -> T {
        let value = self.register(key, name, value);
        self.0.last_mut().unwrap().condition = Some(Box::new(condition));
        value
    }

    pub fn visible(&self) -> impl Iterator<Item = &Setting> {
        self.iter()
            .filter(|s| s.condition.as_ref().is_none_or(|condition| condition()))
    }

    pub fn iter(&self) -> impl Iterator<Item = &Setting> {
        self.0.iter()
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.iter().find(|s| s.key == key).map(|s| &s.value)
    }
}
