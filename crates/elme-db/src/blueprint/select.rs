use variant::SelectVariant;
use crate::blueprint::{
    BlueprintOutput, QueryBlueprint, ColumnName,
    component::{Columns, Component, Constraints, FilterSet, Limit, OrderBy, SortOrder},
    util,
};

use sqlx::{Database, Executor, IntoArguments, QueryBuilder};
use std::marker::PhantomData;

// !- Select blueprint variant aliases

pub type SelectMany<DB, T, F = ()> = Select<DB, T, variant::All, F>;
pub type SelectOne<DB, T, F = ()> = Select<DB, T, variant::One, F>;
pub type SelectOneOptional<DB, T, F = ()> = Select<DB, T, variant::Optional, F>;

// !- Select blueprint

#[must_use = "Blueprints do nothing unless assembled or executed"]
pub struct Select<DB: Database, T, O: SelectVariant<DB, T>, F: FilterSet<DB> = ()> {
    columns: Columns,
    table: &'static str,
    constraints: Constraints<DB, F>,
    order_by: OrderBy,
    limit: Limit,
    _item: PhantomData<T>,
    _output: PhantomData<O>,
}
impl<DB, T, O, F> Select<DB, T, O, F>
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    F: FilterSet<DB>,
    T: util::marker::DecodeRow<DB>,
    O: SelectVariant<DB, T>,
{
    pub fn new(table: &'static str) -> Self {
        Self {
            table,
            columns: Columns::default(),
            constraints: Constraints::default(),
            order_by: OrderBy::default(),
            limit: O::default_limit(),
            _item: PhantomData,
            _output: PhantomData,
        }
    }
    pub fn columns(mut self, columns: impl Into<Columns>) -> Self {
        self.columns = columns.into();
        self
    }
    pub fn constrain(mut self, filter_set: F) -> Self {
        self.constraints.set_filter(Some(filter_set));
        self
    }
    /// Appends the provided sorting rule. Can be called multiple times.
    ///
    /// If the select blueprint only returns a single item, this can be used to prioritize output when more than 1 row matches the provided filter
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
    pub async fn execute<'a>(
        self,
        executor: impl Executor<'a, Database = DB>,
    ) -> sqlx::Result<BlueprintOutput<DB, Self>> {
        <Self as QueryBlueprint<DB>>::execute(self.assemble(), executor).await
    }
}

// add limit method to SelectMany, but not SelectOne* blueprints
impl<DB, T, F> SelectMany<DB, T, F>
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    F: FilterSet<DB>,
    T: util::marker::DecodeRow<DB>,
{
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

impl<DB, T, O, F> QueryBlueprint<DB> for Select<DB, T, O, F>
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    F: FilterSet<DB>,
    T: util::marker::DecodeRow<DB>,
    O: SelectVariant<DB, T>,
{
    type Target = O::Target;

    fn assemble_with(self, mut builder: QueryBuilder<DB>) -> QueryBuilder<DB> {
        builder.push("SELECT\n    ");
        self.columns.assemble(&mut builder);

        builder.push(format_args!("\nFROM\n    \"{}\"", self.table));

        self.constraints.assemble(&mut builder);
        self.order_by.assemble(&mut builder);
        self.limit.assemble(&mut builder);

        builder
    }
}

// !- Select blueprint variants

pub mod variant {
    use crate::blueprint::{component::Limit, util};
    use sqlx::{Database, IntoArguments};

    pub trait SelectVariant<DB: Database, T> {
        type Target: util::query::QueryTarget<DB>;

        fn default_limit() -> Limit;
    }

    pub struct One;
    impl<DB, T> SelectVariant<DB, T> for One
    where
        DB: Database,
        DB::Arguments: IntoArguments<DB>,
        T: util::marker::DecodeRow<DB>,
    {
        type Target = util::query::QueryAsFetchOne<T>;

        fn default_limit() -> Limit {
            Limit::new(Some(1))
        }
    }

    pub struct Optional;
    impl<DB, T> SelectVariant<DB, T> for Optional
    where
        DB: Database,
        DB::Arguments: IntoArguments<DB>,
        T: util::marker::DecodeRow<DB>,
    {
        type Target = util::query::QueryAsFetchOptional<T>;

        fn default_limit() -> Limit {
            Limit::new(Some(1))
        }
    }

    pub struct All;
    impl<DB, T> SelectVariant<DB, T> for All
    where
        DB: Database,
        DB::Arguments: IntoArguments<DB>,
        T: util::marker::DecodeRow<DB>,
    {
        type Target = util::query::QueryAsFetchAll<T>;

        fn default_limit() -> Limit {
            Limit::new(None)
        }
    }
}
