use skia_safe::Image;
use std::sync::mpsc::Sender;

#[derive(Clone, PartialEq)]
pub(crate) struct Form {
    pub question: String,
    pub choices: Vec<String>,
    pub placeholder: Option<String>,
    pub submit: String,
}

pub(crate) struct Request {
    pub id: u64,
    pub app: String,
    pub icon: Option<Image>,
    pub form: Form,
    pub reply: Sender<(u64, Answer)>,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Answer {
    Choice(usize),
    Text(String),
}
