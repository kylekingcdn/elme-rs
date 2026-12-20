use crate::blueprint::{
    ColumnName, QueryBlueprint,
    component::{Component, Limit, OrderBy, SortOrder},
    util,
};

use sqlx::{Database, IntoArguments, QueryBuilder};
use std::marker::PhantomData;

#[derive(Debug, Clone)]
#[must_use = "Blueprints do nothing unless assembled or executed"]
pub struct Returning<B, T> {
    blueprint: B,
    order_by: OrderBy,
    limit: Limit,
    _item: PhantomData<T>,
}
impl<B, T> Returning<B, T> {
    pub fn new(blueprint: B) -> Self {
        Self {
            blueprint,
            order_by: OrderBy::default(),
            limit: Limit::default(),
            _item: PhantomData,
        }
    }
    /// Appends the provided sorting rule. Can be called multiple times.
    pub fn order_by_col(mut self, column: impl Into<ColumnName>, order: SortOrder) -> Self {
        self.order_by.push(column, order);
        self
    }
    /// Replaces the full order by list
    pub fn order_by(mut self, order_by: impl Into<OrderBy>) -> Self {
        self.order_by = order_by.into();
        self
    }
    /// Replaces the full order by list if some. No modification if none.
    pub fn order_by_if_some(mut self, order_by: Option<impl Into<OrderBy>>) -> Self {
        if let Some(order_by) = order_by {
            self.order_by = order_by.into();
        }
        self
    }
    pub fn limit(mut self, limit: usize) -> Self {
        self.limit.set_limit(Some(limit));
        self
    }
    /// Sets limit if Some, no modification if None
    pub fn limit_if_some(mut self, limit: Option<usize>) -> Self {
        if limit.is_some() {
            self.limit.set_limit(limit);
        }
        self
    }
    /// Sets limit if Some, unsets any limit if None
    pub fn limit_or_none(mut self, limit: Option<usize>) -> Self {
        self.limit.set_limit(limit);
        self
    }
}

impl<DB, B, T> QueryBlueprint<DB> for Returning<B, T>
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    B: QueryBlueprint<DB> + ReturningBlueprint,
    T: util::marker::DecodeRow<DB>,
{
    type Target = util::query::QueryAsFetchAll<T>;

    fn assemble_with(self, mut qb: QueryBuilder<DB>) -> QueryBuilder<DB> {
        let return_key = B::RETURN_KEY;

        qb.push(format_args!("WITH \"{return_key}\" AS (\n"));
        let mut qb = self.blueprint.assemble_with(qb);
        qb.push("\nRETURNING *\n)");
        qb.push("\nSELECT\n    *");
        qb.push(format_args!("\nFROM\n    \"{return_key}\""));
        self.order_by.assemble(&mut qb);
        self.limit.assemble(&mut qb);

        qb
    }
}

pub trait ReturningBlueprint {
    const RETURN_KEY: &str;
}
