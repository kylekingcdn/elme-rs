use crate::blueprint::{
    AssignmentSet, BlueprintTarget, FilterSet, IntoValues, OrderBy, ResolveConflict,
    Count, Delete, Insert, SelectMany, SelectOne, SelectOneOptional, Update,
    PermitDelete, PermitInsert, PermitSelect, PermitUpdate,
    util::marker,
};

use sqlx::{Database, Decode, Executor, IntoArguments};

// !- ExecuteBlueprints trait

/// Centralized blueprint execution
pub trait ExecuteBlueprints<DB: Database>: BlueprintTarget<DB>
where
    DB::Arguments: IntoArguments<DB>,
    for<'c> &'c mut <DB as Database>::Connection: Executor<'c, Database = DB>,
{
    // !- Count

    fn count_all<T>(&self) -> impl Future<Output = sqlx::Result<T>> + Send
    where
        T: Send + Unpin + for<'d> Decode<'d, DB>,
        (T,): marker::DecodeRow<DB>,
    {
        let bp = Count::<DB, T>::new(Self::TABLE_NAME);

        async move {
            bp.execute(self.pool().inner()).await
        }
    }
    fn count_by<F: FilterSet<DB>, T>(
        &self,
        filter: F,
    ) -> impl Future<Output = sqlx::Result<T>> + Send
    where
        T: Send + Unpin + for<'d> Decode<'d, DB>,
        (T,): marker::DecodeRow<DB>,
    {
        let bp = Count::new(Self::TABLE_NAME)
            .constrain(filter);

        async move {
            bp.execute(self.pool().inner()).await
        }
    }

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
    fn get_many_with_total<F: FilterSet<DB>, T>(
        &self,
        filter: F,
        order_by: Option<OrderBy>,
        limit: Option<usize>,
    ) -> impl Future<Output = sqlx::Result<(Vec<Self::Row>, T)>> + Send
    where
        Self: PermitSelect<DB, F>,
        T: Send + Unpin + for<'d> Decode<'d, DB>,
        (T,): marker::DecodeRow<DB>,
    {
        let count = Count::new(Self::TABLE_NAME)
            .constrain(filter.clone());
        let select = SelectMany::new(Self::TABLE_NAME)
            .constrain(filter)
            .order_by_if_some(order_by.or_else(|| Self::fallback_order_by()))
            .limit_if_some(limit);

        async move {
            // TODO: join
            let total = count.execute(self.pool().inner()).await?;
            let items = select.execute(self.pool().inner()).await?;

            Ok((items, total))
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