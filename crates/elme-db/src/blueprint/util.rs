/// Marker traits for improved trait bound ergonomics
pub mod marker;
use marker::Bind;

/// Proxy callers for `Query`, `QueryAs`, etc.
pub mod query;

mod execute;
pub use execute::ExecuteBlueprints;

use sqlx::{AssertSqlSafe, Database, QueryBuilder, SqlSafeStr, SqlStr};
use std::fmt;

// !- Value set types

// ! Value set params

#[must_use]
#[derive(Debug, Copy, Clone, Default)]
pub struct ValueSetParams {
    pub expect_len: Option<usize>,

    pub prefix: Option<&'static str>,
    pub sep: Option<&'static str>,
    pub suffix: Option<&'static str>,
}
impl ValueSetParams {
    pub fn new(
        prefix: Option<&'static str>,
        sep: Option<&'static str>,
        suffix: Option<&'static str>,
    ) -> Self {
        Self {
            expect_len: None,
            prefix,
            sep,
            suffix,
        }
    }
    pub fn new_length_enforced(
        prefix: Option<&'static str>,
        sep: Option<&'static str>,
        suffix: Option<&'static str>,
        expect_len: usize,
    ) -> Self {
        Self {
            expect_len: Some(expect_len),
            ..Self::new(prefix, sep, suffix)
        }
    }
}

/// A helper for building a set of delimited values, optionally gated with an expected length
///
/// # Panics
///
/// Panics an expected length is provided the number of values doesn't match when [`finish()`](Self::finish) is called.
pub struct ValueSet<'qb, 'p, DB: Database> {
    qb: &'qb mut QueryBuilder<DB>,
    params: &'p ValueSetParams,
    len: usize,
}

impl<'qb, 'p, DB: Database> ValueSet<'qb, 'p, DB> {
    pub fn new(
        qb: &'qb mut QueryBuilder<DB>,
        params: &'p ValueSetParams,
    ) -> Self {
        Self {
            qb,
            params,
            len: 0,
        }
    }
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    fn assert_len(&self, exact: bool) {
        if let Some(expect_len) = self.params.expect_len {
            assert!(
                !(self.len > expect_len || (exact && self.len != expect_len)),
                "elme::db::ValueSet length mismatch. Expected {expect_len} values, got {} (or more, if over).", self.len,
            );
        }
    }
    fn prepare_push(&mut self) {
        if self.len == 0 {
            if let Some(prefix) = self.params.prefix {
                self.qb.push(prefix);
            }
        } else if let Some(sep) = self.params.sep {
            self.qb.push(sep);
        }
        self.len += 1;
        self.assert_len(false);
    }
    pub fn finish(self) {
        self.assert_len(true);

        // skip suffix if empty
        if let Some(suffix) = self.params.suffix && !self.is_empty() {
            self.qb.push(suffix);
        }
    }

    pub fn push_sql(&mut self, sql: impl SqlSafeStr) {
        self.prepare_push();
        self.qb.push(sql.into_sql_str().as_str());
    }
    pub fn push_bind<'t>(&mut self, value: impl Bind<'t, DB>) {
        self.prepare_push();
        self.qb.push_bind(value);
    }
}

// !- Column names

pub trait TableColumn: Copy + Send {
    fn name(&self) -> &'static str;
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ColumnName(&'static str);

impl ColumnName {
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.0
    }
    #[must_use]
    pub fn quoted(&self) -> String {
        format!("\"{}\"", self.0)
    }
    #[must_use]
    pub fn quoted_sql(&self) -> SqlStr {
        AssertSqlSafe(self.quoted()).into_sql_str()
    }
}
impl From<&'static str> for ColumnName {
    fn from(value: &'static str) -> Self {
        Self(value)
    }
}
impl<T: TableColumn> From<T> for ColumnName {
    fn from(col: T) -> Self {
        Self(col.name())
    }
}
impl fmt::Display for ColumnName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Debug, Clone, Default)]
pub struct ColumnNames(Vec<ColumnName>);

impl ColumnNames {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    pub fn iter(&self) -> std::slice::Iter<'_, ColumnName> {
        self.0.iter()
    }
    #[must_use]
    pub fn inner(&self) -> &Vec<ColumnName> {
        &self.0
    }
    pub fn inner_mut(&mut self) -> &mut Vec<ColumnName> {
        &mut self.0
    }
    #[must_use]
    pub fn into_inner(self) -> Vec<ColumnName> {
        self.0
    }
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn push(&mut self, column_name: impl Into<ColumnName>) {
        self.0.push(column_name.into());
    }
}
impl<T: Into<ColumnName>> FromIterator<T> for ColumnNames {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Self(iter.into_iter().map(Into::into).collect())
    }
}
impl IntoIterator for ColumnNames {
    type Item = ColumnName;
    type IntoIter = std::vec::IntoIter<Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}
impl<'a> IntoIterator for &'a ColumnNames {
    type Item = &'a ColumnName;
    type IntoIter = std::slice::Iter<'a, ColumnName>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<T: Into<ColumnName>> From<Vec<T>> for ColumnNames {
    fn from(names: Vec<T>) -> Self {
        Self::from_iter(names)
    }
}

macro_rules! impl_column_names_from_tuple {
    ( $( $name:ident ),+ ) => {
        impl<$( $name ),+> From<($( $name, )+)> for ColumnNames
        where
            $( $name: Into<ColumnName> ),+
        {
            fn from(tuple: ($( $name, )+)) -> Self {
                #[allow(non_snake_case, clippy::allow_attributes, reason = "macro")]
                let ($( $name, )+) = tuple;

                Self(vec![ $( $name.into() ),+ ],)
            }
        }
    };
}
impl_column_names_from_tuple!(T1);
impl_column_names_from_tuple!(T1, T2);
impl_column_names_from_tuple!(T1, T2, T3);
impl_column_names_from_tuple!(T1, T2, T3, T4);
impl_column_names_from_tuple!(T1, T2, T3, T4, T5);
impl_column_names_from_tuple!(T1, T2, T3, T4, T5, T6);
impl_column_names_from_tuple!(T1, T2, T3, T4, T5, T6, T7);
impl_column_names_from_tuple!(T1, T2, T3, T4, T5, T6, T7, T8);
impl_column_names_from_tuple!(T1, T2, T3, T4, T5, T6, T7, T8, T9);
impl_column_names_from_tuple!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10);
impl_column_names_from_tuple!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11);
impl_column_names_from_tuple!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11, T12);
impl_column_names_from_tuple!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11, T12, T13);
impl_column_names_from_tuple!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11, T12, T13, T14);
impl_column_names_from_tuple!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11, T12, T13, T14, T15);
impl_column_names_from_tuple!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11, T12, T13, T14, T15, T16);
impl_column_names_from_tuple!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11, T12, T13, T14, T15, T16, T17);
impl_column_names_from_tuple!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11, T12, T13, T14, T15, T16, T17, T18);
impl_column_names_from_tuple!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11, T12, T13, T14, T15, T16, T17, T18, T19);
impl_column_names_from_tuple!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11, T12, T13, T14, T15, T16, T17, T18, T19, T20);
