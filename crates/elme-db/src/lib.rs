#![cfg_attr(docsrs, feature(doc_cfg))]
#![deny(rustdoc::broken_intra_doc_links)]
#![doc = include_str!("../README.md")]
#![doc(html_logo_url = "https://raw.githubusercontent.com/kylekingcdn/elme-rs/refs/heads/main/assets/elme-rs.png?raw=true")]


#[cfg(feature = "blueprint")]
#[cfg_attr(docsrs, doc(cfg(feature = "blueprint")))]
pub mod blueprint;
pub mod conf;
pub mod db;
pub mod error;
pub mod util;

pub use conf::{PoolConfig, PoolConfigBuilder, PoolOverrideConfig};
pub use db::{ManagedDb, UnmanagedDb};
pub use error::DbError;
pub use util::PartialVec;
