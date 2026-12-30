use sqlx::{Database, Encode, FromRow, Type};

/// Marker trait for types that support binding
///
/// Provided to de-clutter bounds
pub trait Bind<'t, DB>
where
    DB: Database,
    Self: Encode<'t, DB> + Type<DB>,
{}

impl<'t, DB, T> Bind<'t, DB> for T
where
    DB: Database,
    T: Encode<'t, DB> + Type<DB>,
{}

/// Marker trait for types can be decoded from [`sqlx::query::QueryAs`] types
///
/// Provided to de-clutter bounds
pub trait DecodeRow<DB>
where
    DB: Database,
    Self: Send + Unpin + for<'r> FromRow<'r, DB::Row>,
{}

impl<DB, T> DecodeRow<DB> for T
where
    DB: Database,
     T: Send + Unpin + for<'r> FromRow<'r, DB::Row>,
{}
