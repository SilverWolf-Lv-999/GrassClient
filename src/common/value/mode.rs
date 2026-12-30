use super::Shared;

#[derive(Clone)]
pub struct ModeValue {
    pub options: &'static [&'static str],
    value: Shared<&'static str>,
}

impl ModeValue {
    pub fn new(options: &'static [&'static str]) -> Self {
        Self {
            options,
            value: Shared::new(options[0]),
        }
    }

    pub fn get(&self) -> &'static str {
        self.value.get()
    }

    pub fn set(&self, value: &str) -> bool {
        let Some(&option) = self.options.iter().find(|&&option| option == value) else {
            return false;
        };
        if option == self.get() {
            return false;
        }
        self.value.set(option);
        true
    }
}
