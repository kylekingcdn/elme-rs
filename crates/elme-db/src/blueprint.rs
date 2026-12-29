// !- Modules

/// Blueprint components
pub mod component;
pub use component::{
    assign::{AssignmentBuilder, AssignmentSet},
    ConstraintBuilder, FilterSet, OrderBy, SortOrder,
    on_conflict::{ConflictAssignmentBuilder, ResolveConflict},
    value::{IntoValues, ValuesBuilder},
};

/// [`Count`] blueprint
mod count;
pub use count::Count;

/// [`Delete`] blueprint
mod delete;
pub use delete::{Delete, DeleteReturning};

/// [`Insert`] blueprint
mod insert;
pub use insert::{Insert, InsertReturning};

pub mod returning;

/// [`SelectMany`] [`SelectOne`] / [`SelectOneOptional`] blueprints
pub mod select;
pub use select::{Select, SelectMany, SelectOne, SelectOneOptional};

/// [`Update`] blueprint
mod update;
pub use update::{Update, UpdateReturning};

pub mod util;
pub use util::{TableColumn, ColumnName, ColumnNames};
use util::query::QueryTarget;

use sqlx::{Database, Executor, FromRow, IntoArguments, Pool, QueryBuilder};

// !- Type aliases

pub(crate) type BlueprintQueryTarget<DB, T> = <T as QueryBlueprint<DB>>::Target;
pub(crate) type BlueprintOutput<DB, T> = <BlueprintQueryTarget<DB, T> as QueryTarget<DB>>::Output;
pub(crate) type _BlueprintOutputInner<DB, T> = <BlueprintQueryTarget<DB, T> as QueryTarget<DB>>::OutputInner;

// !- Traits

// ! Blueprint trait

// ! TODO: embed blueprints in private inner newtyoe
//         inner types fields should be public to allow for simple composition
pub trait QueryBlueprint<DB: Database>: Sized {
    /// Type which defines how the output is resolved
    ///
    /// See the [`blueprint::util::query`](crate::blueprint::util::query) module for more info
    type Target: QueryTarget<DB>;

    /// Assembles blueprint components into a default query builder, ready to be mapped into a Query struct
    fn assemble(self) -> QueryBuilder<DB> {
        self.assemble_with(QueryBuilder::default())
    }

    /// Assembles blueprint components into a query builder, ready to be mapped into a Query struct
    fn assemble_with(self, builder: QueryBuilder<DB>) -> QueryBuilder<DB>;

    fn execute<'e>(
        qb: QueryBuilder<DB>,
        executor: impl Executor<'e, Database = DB>,
    ) -> impl Future<Output = sqlx::Result<BlueprintOutput<DB, Self>>> + Send
    {
        <Self::Target as QueryTarget<DB>>::execute(qb, executor)
    }
}

// ! Blueprint target trait + types

#[derive(Debug)]
pub struct SealedPool<DB: Database>(Pool<DB>);

impl<DB: Database> Clone for SealedPool<DB> {
    fn clone(&self) -> Self {
        SealedPool(self.0.clone())
    }
}
impl<DB: Database> SealedPool<DB> {
    #[must_use]
    pub fn new(pool: Pool<DB>) -> Self {
        Self(pool)
    }
    pub(crate) fn inner(&self) -> &Pool<DB> {
        &self.0
    }
}
impl<DB: Database> From<Pool<DB>> for SealedPool<DB> {
    fn from(pool: Pool<DB>) -> Self {
        Self::new(pool)
    }
}

// !- BlueprintTarget trait

/// Provides foundation for repository pattern
pub trait BlueprintTarget<DB: Database>: Sync {
    type Columns: TableColumn;
    type Row: Send + Unpin + for<'r> FromRow<'r, DB::Row>;

    const TABLE_NAME: &str;

    fn pool(&self) -> &SealedPool<DB>;

    /// Fallback sort order to use if none is provided.
    ///
    /// Only has an effect on blueprints executed through [`ExecuteBlueprints`]
    #[must_use]
    fn fallback_order_by() -> Option<OrderBy> {
        Option::<OrderBy>::None
    }
}

// !- ExecuteBlueprints trait

/// Centralized blueprint execution
pub trait ExecuteBlueprints<DB: Database>: BlueprintTarget<DB>
where
    DB::Arguments: IntoArguments<DB>,
    for<'c> &'c mut <DB as Database>::Connection: Executor<'c, Database = DB>,
{
    // !- Select

    fn get_one<F: FilterSet<DB>>(
        &self,
        filter: F,
        order_by: Option<OrderBy>,
    ) -> impl Future<Output = sqlx::Result<Self::Row>> + Send
    where
        Self: PermitSelect<DB, F>,
    {
        let bp = SelectOne::new(Self::TABLE_NAME)
            .constrain(filter)
            .order_by_if_some(order_by.or_else(|| Self::fallback_order_by()));

        async move {
            bp.execute(self.pool().inner()).await
        }
    }
    fn get_one_optional<F: FilterSet<DB>>(
        &self,
        filter: F,
        order_by: Option<OrderBy>,
    ) -> impl Future<Output = sqlx::Result<Option<Self::Row>>> + Send
    where
        Self: PermitSelect<DB, F>,
    {
        let bp = SelectOneOptional::new(Self::TABLE_NAME)
            .constrain(filter)
            .order_by_if_some(order_by.or_else(|| Self::fallback_order_by()));

        async move {
            bp.execute(self.pool().inner()).await
        }
    }
    fn get_many<F: FilterSet<DB>>(
        &self,
        filter: F,
        order_by: Option<OrderBy>,
        limit: Option<usize>,
    ) -> impl Future<Output = sqlx::Result<Vec<Self::Row>>> + Send
    where
        Self: PermitSelect<DB, F>,
    {
        let bp = SelectMany::new(Self::TABLE_NAME)
            .constrain(filter)
            .order_by_if_some(order_by.or_else(|| Self::fallback_order_by()))
            .limit_if_some(limit);

        async move {
            bp.execute(self.pool().inner()).await
        }
    }
    fn get_all(
        &self,
        order_by: Option<OrderBy>,
        limit: Option<usize>,
    ) -> impl Future<Output = sqlx::Result<Vec<Self::Row>>> + Send
    where
        Self: PermitSelect<DB, ()>,
    {
        self.get_many((), order_by, limit)
    }

    // !- Insert

    fn insert(
        &self,
        items: Vec<Self::Row>,
    ) -> impl Future<Output = sqlx::Result<()>> + Send
    where
        Self::Row: IntoValues<DB>,
        Self: PermitInsert<DB, Self::Row>,
    {
        let bp = Insert::new(Self::TABLE_NAME)
            .values_from_items(items.into_iter());

        async move {
            bp.execute(self.pool().inner()).await?;
            Ok(())
        }
    }
    fn insert_one(
        &self,
        item: Self::Row,
    ) -> impl Future<Output = sqlx::Result<()>> + Send
    where
        Self::Row: IntoValues<DB>,
        Self: PermitInsert<DB, Self::Row>,
    {
        self.insert(vec![item])
    }

    fn insert_returning(
        &self,
        items: Vec<Self::Row>,
        order_by: Option<OrderBy>,
        limit: Option<usize>,
    ) -> impl Future<Output = sqlx::Result<Vec<Self::Row>>> + Send
    where
        Self::Row: IntoValues<DB>,
        Self: PermitInsert<DB, Self::Row>,
    {
        let bp = Insert::new(Self::TABLE_NAME)
            .values_from_items(items.into_iter())
            .returning()
            .order_by_if_some(order_by.or_else(|| Self::fallback_order_by()))
            .limit_if_some(limit);

        async move {
            bp.execute(self.pool().inner()).await
        }
    }

    fn insert_one_returning(
        &self,
        item: Self::Row,
        order_by: Option<OrderBy>,
    ) -> impl Future<Output = sqlx::Result<Self::Row>> + Send
    where
        Self::Row: IntoValues<DB>,
        Self: PermitInsert<DB, Self::Row>,
    {
        let bp = Insert::new(Self::TABLE_NAME)
            .values_from_items(std::iter::once(item))
            .returning()
            .order_by_if_some(order_by.or_else(|| Self::fallback_order_by()))
            .limit(1);

        async move {
            let mut out: Vec<Self::Row> = bp.execute(self.pool().inner()).await?;
            assert_eq!(out.len(), 1);
            let first = out.remove(0);
            Ok(first)
        }
    }

    // !- Upsert

    fn upsert(
        &self,
        items: Vec<Self::Row>,
    ) -> impl Future<Output = sqlx::Result<()>> + Send
    where
        Self::Row: ResolveConflict<DB>,
        Self: PermitInsert<DB, Self::Row>,
    {
        let bp = Insert::new(Self::TABLE_NAME)
            .values_from_items(items.into_iter())
            .on_conflict_update_using_item_impl();

        async move {
            bp.execute(self.pool().inner()).await?;
            Ok(())
        }
    }
    fn upsert_one(
        &self,
        item: Self::Row,
    ) -> impl Future<Output = sqlx::Result<()>> + Send
    where
        Self::Row: ResolveConflict<DB>,
        Self: PermitInsert<DB, Self::Row>,
    {
        self.upsert(vec![item])
    }

    fn upsert_returning(
        &self,
        items: Vec<Self::Row>,
        order_by: Option<OrderBy>,
        limit: Option<usize>,
    ) -> impl Future<Output = sqlx::Result<Vec<Self::Row>>> + Send
    where
        Self::Row: ResolveConflict<DB>,
        Self: PermitInsert<DB, Self::Row>,
    {
        let bp = Insert::new(Self::TABLE_NAME)
            .values_from_items(items.into_iter())
            .on_conflict_update_using_item_impl()
            .returning()
            .order_by_if_some(order_by.or_else(|| Self::fallback_order_by()))
            .limit_if_some(limit);

        async move {
            bp.execute(self.pool().inner()).await
        }
    }

    // !- Update

    fn update<T: AssignmentSet<DB>, F: FilterSet<DB>>(
        &self,
        assignment_set: T,
        filter: F,
    ) -> impl Future<Output = sqlx::Result<()>> + Send
    where
        Self: PermitUpdate<DB, F, T>,
    {
        let bp = Update::new(Self::TABLE_NAME)
            .assign_with_set(assignment_set)
            .constrain(filter);

        async move {
            bp.execute(self.pool().inner()).await?;
            Ok(())
        }
    }

    fn update_returning<T: AssignmentSet<DB>, F: FilterSet<DB>>(
        &self,
        assignment_set: T,
        filter: F,
        order_by: Option<OrderBy>,
        limit: Option<usize>,

    ) -> impl Future<Output = sqlx::Result<Vec<Self::Row>>> + Send
    where
        Self: PermitUpdate<DB, F, T>,
    {
        let bp = Update::new(Self::TABLE_NAME)
            .assign_with_set(assignment_set)
            .constrain(filter)
            .returning()
            .order_by_if_some(order_by.or_else(|| Self::fallback_order_by()))
            .limit_if_some(limit);

        async move {
            bp.execute(self.pool().inner()).await
        }
    }

    // !- Delete

    fn delete<F: FilterSet<DB>>(
        &self,
        filter: F,
    ) -> impl Future<Output = sqlx::Result<()>> + Send
    where
        Self: PermitDelete<DB, F>,
    {
        let bp = Delete::new(Self::TABLE_NAME)
            .constrain(filter);

        async move {
            bp.execute(self.pool().inner()).await?;
            Ok(())
        }
    }

    fn delete_returning<F: FilterSet<DB>>(
        &self,
        filter: F,
        order_by: Option<OrderBy>,
        limit: Option<usize>,

    ) -> impl Future<Output = sqlx::Result<Vec<Self::Row>>> + Send
    where
        Self: PermitDelete<DB, F>,
    {
        let bp = Delete::new(Self::TABLE_NAME)
            .constrain(filter)
            .returning()
            .order_by_if_some(order_by.or_else(|| Self::fallback_order_by()))
            .limit_if_some(limit);

        async move {
            bp.execute(self.pool().inner()).await
        }
    }
}
impl<DB, T> ExecuteBlueprints<DB> for T
where
    T: BlueprintTarget<DB>,
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    for<'c> &'c mut <DB as Database>::Connection: Executor<'c, Database = DB>,
{}

// !- Permit blueprint traits

pub trait PermitSelect<DB: Database, F: FilterSet<DB>> {}
pub trait PermitInsert<DB: Database, T: IntoValues<DB>> {}
pub trait PermitUpdate<DB: Database, F: FilterSet<DB>, A: AssignmentSet<DB>> {}
pub trait PermitDelete<DB: Database, F: FilterSet<DB>> {}
