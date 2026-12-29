#![cfg_attr(docsrs, feature(doc_cfg))]
#![deny(rustdoc::broken_intra_doc_links)]
#![doc = include_str!("../README.md")]
#![doc(html_logo_url = "https://raw.githubusercontent.com/kylekingcdn/elme-rs/refs/heads/main/assets/elme-rs.png?raw=true")]

#[cfg(feature = "blueprint")]
#[cfg_attr(docsrs, doc(cfg(feature = "blueprint")))]
pub mod blueprint;

mod conf;
pub use conf::{PoolConfig, PoolConfigBuilder, PoolOverrideConfig};

pub mod db;
pub use db::{ManagedDb, ManagedDbSealed, UnmanagedDb, UnmanagedDbSealed};

mod error;
pub use error::DbError;

pub mod util;
