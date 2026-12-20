use crate::blueprint::{
    component::{Columns, Component},
    util::{marker, ColumnNames, ValueSet, ValueSetParams},
};

use sqlx::{Database, QueryBuilder, SqlSafeStr};
use std::marker::PhantomData;

// !- Type-level support

pub trait IntoValues<DB: Database> {
    /// Returns the names associated with the bind/value expressions
    /// Length must correspond to the exprs defined in `values`
    fn column_names() -> impl Into<ColumnNames>;

    fn values(self, builder: ValuesBuilder<'_, DB>);
}

// !- Values component

#[derive(Debug, Clone)]
#[must_use = "`Values` does nothing unless assembled"]
pub struct Values<DB: Database, V> {
    deferred: Option<DeferredValues<V>>,
    _db: PhantomData<DB>,
}
impl<DB: Database, V> Values<DB, V> {
    pub fn new() -> Self {
        Self::default()
    }
    fn build_params(col_count: usize) -> ValueSetParams {
        ValueSetParams {
            expect_len: Some(col_count),
            prefix: Some("("),
            sep: Some(", "),
            suffix: Some(")"),
        }
    }
}
impl<DB, I> Values<DB, AssembleIntoValues<DB, I>>
where
    DB: Database,
    AssembleIntoValues<DB, I>: AssembleValues<DB>,
    I: Iterator,
    <I as Iterator>::Item: IntoValues<DB>,
{
    #[must_use = "Values must be re-assigned due to type morphing"]
    pub fn with_into_values_items(items_iter: I) -> Self {
        let target = AssembleIntoValues::new(items_iter);
        let column_names = <I::Item as IntoValues<DB>>::column_names().into();
        let deferred = DeferredValues::new(column_names, target);
        Self {
            deferred: Some(deferred),
            ..Default::default()
        }
    }
}
impl<DB, I, F> Values<DB, AssembleClosureValues<DB, I, F>>
where
    DB: Database,
    AssembleClosureValues<DB, I, F>: AssembleValues<DB>,
{
    #[must_use = "Values must be re-assigned due to type morphing"]
    pub fn with_closure(column_names: impl Into<ColumnNames>, items_iter: I, f: F) -> Self {
        let target = AssembleClosureValues::new(items_iter, f);
        let deferred = DeferredValues::new(column_names.into(), target);
        Self {
            deferred: Some(deferred),
            ..Default::default()
        }
    }
}
impl<DB: Database, V> Default for Values<DB, V> {
    fn default() -> Self {
        Self {
            deferred: None,
            _db: PhantomData,
        }
    }
}
impl<DB, V> Component<DB> for Values<DB, V>
where
    DB: Database,
    V: AssembleValues<DB>,
{
    // ! TODO: add result context for: empty cols, empty values, deferred unset
    type Context = ();

    fn assemble(self, qb: &mut QueryBuilder<DB>) {
        if let Some(deferred) = self.deferred {
            assert!(!deferred.column_names.is_empty());

            let params = Self::build_params(deferred.column_names.len());

            let cols = Columns::from(deferred.column_names);
            qb.push("\n    (");
            cols.assemble(qb);
            qb.push(")");

            let vals_provider = ValuesProvider::new(qb, params);
            deferred.target.assemble_values(vals_provider);
        }
    }
}

// !- Deferred values handling

#[derive(Debug, Clone)]
pub struct DeferredValues<V> {
    column_names: ColumnNames,
    target: V,
}
impl<V> DeferredValues<V> {
    pub fn new(column_names: ColumnNames, target: V) -> Self {
        Self {
            column_names,
            target,
        }
    }
}
pub trait AssembleValues<DB: Database> {
    fn assemble_values(self, provider: ValuesProvider<'_, DB>);
}

#[derive(Debug, Clone)]
pub struct AssembleIntoValues<DB: Database, I> {
    items_iter: I,
    _db: PhantomData<DB>,
}
impl<DB: Database, I> AssembleIntoValues<DB, I> {
    pub fn new(items_iter: I) -> Self {
        Self {
            items_iter,
            _db: PhantomData,
        }
    }
}
impl<DB, I> AssembleValues<DB> for AssembleIntoValues<DB, I>
where
    DB: Database,
    I: Iterator,
    <I as Iterator>::Item: IntoValues<DB>,
{
    fn assemble_values(self, mut provider: ValuesProvider<'_, DB>) {
        for item in self.items_iter {
            let builder = provider.start_row();
            <I as Iterator>::Item::values(item, builder);
        }
    }
}

#[derive(Debug, Clone)]
pub struct AssembleClosureValues<DB: Database, I, F> {
    items_iter: I,
    f: F,
    _db: PhantomData<DB>,
}
impl<DB: Database, I, F> AssembleClosureValues<DB, I, F> {
    pub fn new(items_iter: I, f: F) -> Self {
        Self {
            items_iter,
            f,
            _db: PhantomData,
        }
    }
}
impl<DB, I, F> AssembleValues<DB> for AssembleClosureValues<DB, I, F>
where
    DB: Database,
    I: Iterator,
    F: for<'qb> FnMut(ValuesBuilder<'qb, DB>, I::Item),
{
    fn assemble_values(self, mut provider: ValuesProvider<'_, DB>) {
        let mut f = self.f;
        for item in self.items_iter {
            let builder = provider.start_row();
            f(builder, item);
        }
    }
}

// !- Values provider (row sequencing + state)

/// Used for keeping track of state + handling separators
pub struct ValuesProvider<'qb, DB: Database> {
    qb: &'qb mut QueryBuilder<DB>,
    params: ValueSetParams,
    row_count: usize,
}
impl<'qb, DB: Database> ValuesProvider<'qb, DB> {
    pub fn new(qb: &'qb mut QueryBuilder<DB>, params: ValueSetParams) -> Self {
        Self {
            qb,
            params,
            row_count: 0,
        }
    }
    pub fn start_row(&mut self) -> ValuesBuilder<'_, DB> {
        if self.row_count > 0 {
            self.qb.push(",\n    ");
        } else {
            self.qb.push("\nVALUES\n    ");
        }
        self.row_count += 1;

        ValuesBuilder::new(self.qb, &self.params)
    }
}

// !- Client values builder

/// Client-facing wrapper around `ValueSet`
#[must_use = "ValuesBuilder must be finished using the `finish()` method"]
pub struct ValuesBuilder<'qb, DB: Database> {
    inner: ValueSet<'qb, 'qb, DB>,
}
impl<'qb, DB: Database> ValuesBuilder<'qb, DB> {
    fn new(
        qb: &'qb mut QueryBuilder<DB>,
        params: &'qb ValueSetParams,
    ) -> Self {
        Self { inner: ValueSet::new(qb, params) }
    }
    pub fn push_sql(mut self, sql: impl SqlSafeStr) -> Self {
        self.inner.push_sql(sql);
        self
    }
    pub fn push_bind<'t>(mut self, value: impl marker::Bind<'t, DB>) -> Self {
        self.inner.push_bind(value);
        self
    }
    pub fn finish(self) {
        self.inner.finish();
    }
}
