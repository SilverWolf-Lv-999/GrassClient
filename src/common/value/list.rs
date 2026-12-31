use super::{Settings, Value};
use serde_json::{Value as Json, json};
use std::{
    cell::{Ref, RefCell},
    rc::Rc,
};

type Rows = Vec<Rc<Settings>>;
type Apply = dyn Fn(&[Rc<Settings>]) -> Result<(), &'static str>;

#[derive(Clone)]
pub struct ListValue {
    rows: Rc<RefCell<Rows>>,
    factory: fn() -> Settings,
    apply: Rc<Apply>,
}

impl ListValue {
    pub fn new(
        factory: fn() -> Settings,
        apply: impl Fn(&[Rc<Settings>]) -> Result<(), &'static str> + 'static,
    ) -> Self {
        Self {
            rows: Default::default(),
            factory,
            apply: Rc::new(apply),
        }
    }

    pub fn rows(&self) -> Ref<'_, Rows> {
        self.rows.borrow()
    }

    pub fn draft(&self, index: Option<usize>) -> Settings {
        let row = (self.factory)();
        if let Some(index) = index {
            row.load_row(&self.rows()[index].row_json()).unwrap();
        }
        row
    }

    pub fn update(&self, index: usize, row: Option<Rc<Settings>>) -> Result<(), &'static str> {
        let mut rows = self.rows().clone();
        match row {
            Some(row) if index == rows.len() => rows.push(row),
            Some(row) if index < rows.len() => rows[index] = row,
            None if index < rows.len() => {
                rows.remove(index);
            }
            _ => return Err("Item no longer exists"),
        }
        (self.apply)(&rows)?;
        self.rows.replace(rows);
        Ok(())
    }

    pub fn json(&self) -> Json {
        self.rows().iter().map(|row| row.row_json()).collect()
    }

    pub fn restore(&self, data: Vec<Json>) -> Result<(), &'static str> {
        let mut rows = Rows::with_capacity(data.len());
        for item in data {
            let row = (self.factory)();
            row.load_row(&item).ok_or("Invalid list item")?;
            rows.push(Rc::new(row));
        }
        (self.apply)(&rows)?;
        self.rows.replace(rows);
        Ok(())
    }
}

impl Settings {
    fn row_json(&self) -> Json {
        self.iter()
            .map(|s| {
                (
                    s.key.to_owned(),
                    match &s.value {
                        Value::String(v) => json!(v.get()),
                        Value::Number(v) => json!(v.get()),
                        Value::Boolean(v) => json!(v.get()),
                        Value::Mode(v) => json!(v.get()),
                        Value::Color(v) => json!(v.get()),
                        Value::Bind(v) => json!(v.get()),
                        Value::List(v) => v.json(),
                    },
                )
            })
            .collect()
    }

    fn load_row(&self, data: &Json) -> Option<()> {
        for s in self.iter() {
            let item = data.get(s.key)?;
            match &s.value {
                Value::String(v) => v.set(item.as_str()?),
                Value::Number(v) => {
                    let number = item.as_f64()? as f32;
                    number.is_finite().then_some(())?;
                    v.set(number);
                }
                Value::Boolean(v) => v.set(item.as_bool()?),
                Value::Mode(v) => {
                    let option = item.as_str()?;
                    if v.get() != option && !v.set(option) {
                        return None;
                    }
                }
                Value::Color(v) => v.set(item.as_u64()?.try_into().ok()?),
                Value::Bind(v) => v.set(serde_json::from_value(item.clone()).ok()?),
                Value::List(v) => v.restore(item.as_array()?.clone()).ok()?,
            }
        }
        Some(())
    }
}
