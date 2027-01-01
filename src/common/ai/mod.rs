#![allow(non_snake_case)]
#![cfg_attr(test, allow(dead_code))]

mod client;
mod config;

pub use client::complete;
pub use config::{AiConfig, AiSettings};
