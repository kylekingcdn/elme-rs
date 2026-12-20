use crate::blueprint::util::marker::DecodeRow;

use sqlx::{Database, Executor, FromRow, IntoArguments, QueryBuilder};
use std::marker::PhantomData;

// !- Query target trait

pub trait QueryTarget<DB: Database>: Default {
    type OutputInner;
    type Output;

    fn execute<'a>(
        qb: QueryBuilder<DB>,
        executor: impl Executor<'a, Database = DB>,
    ) -> impl Future<Output = sqlx::Result<Self::Output>> + Send;
}

// !- Impls

// !- query().execute(..)

#[derive(Debug, Default)]
pub struct QueryExecute;

impl<DB> QueryTarget<DB> for QueryExecute
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
{
    type OutputInner = DB::QueryResult;
    type Output = Self::OutputInner;

    async fn execute<'a >(
        mut qb: QueryBuilder<DB>,
        executor: impl Executor<'a, Database = DB>,
    ) -> sqlx::Result<Self::Output> {
        qb.build().execute(executor).await
    }
}

// !- query().fetch_all(..)

#[derive(Debug, Default)]
pub struct QueryFetchAll;

impl<DB> QueryTarget<DB> for QueryFetchAll
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
{
    type OutputInner = DB::Row;
    type Output = Vec<Self::OutputInner>;

    async fn execute<'a >(
        mut qb: QueryBuilder<DB>,
        executor: impl Executor<'a, Database = DB>,
    ) -> sqlx::Result<Self::Output> {
        qb.build().fetch_all(executor).await
    }
}

// !- query().fetch_optional(..)

#[derive(Debug, Default)]
pub struct QueryFetchOptional;

impl<DB> QueryTarget<DB> for QueryFetchOptional
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
{
    type OutputInner = DB::Row;
    type Output = Option<Self::OutputInner>;

    async fn execute<'a >(
        mut qb: QueryBuilder<DB>,
        executor: impl Executor<'a, Database = DB>,
    ) -> sqlx::Result<Self::Output> {
        qb.build().fetch_optional(executor).await
    }
}

// !- query().fetch_one(..)

#[derive(Debug, Default)]
pub struct QueryFetchOne;

impl<DB> QueryTarget<DB> for QueryFetchOne
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
{
    type OutputInner = DB::Row;
    type Output = Self::OutputInner;

    async fn execute<'a >(
        mut qb: QueryBuilder<DB>,
        executor: impl Executor<'a, Database = DB>,
    ) -> sqlx::Result<Self::Output> {
        qb.build().fetch_one(executor).await
    }
}

// !- query_as().fetch_all(..)

#[derive(Debug, Clone)]
pub struct QueryAsFetchAll<T>(PhantomData<T>);

impl<T> Default for QueryAsFetchAll<T> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<DB, T> QueryTarget<DB> for QueryAsFetchAll<T>
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    T: DecodeRow<DB>,
{
    type OutputInner = T;
    type Output = Vec<Self::OutputInner>;

    async fn execute<'a >(
        mut qb: QueryBuilder<DB>,
        executor: impl Executor<'a, Database = DB>,
    ) -> sqlx::Result<Self::Output> {
        qb.build_query_as().fetch_all(executor).await
    }
}

// !- query_as().fetch_optional(..)

#[derive(Debug)]
pub struct QueryAsFetchOptional<T>(PhantomData<T>);

impl<T> Default for QueryAsFetchOptional<T> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<DB, T> QueryTarget<DB> for QueryAsFetchOptional<T>
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    T: DecodeRow<DB>,
{
    type OutputInner = T;
    type Output = Option<Self::OutputInner>;

    async fn execute<'a >(
        mut qb: QueryBuilder<DB>,
        executor: impl Executor<'a, Database = DB>,
    ) -> sqlx::Result<Self::Output> {
        qb.build_query_as().fetch_optional(executor).await
    }
}

// !- query_as().fetch_one(..)

#[derive(Debug)]
pub struct QueryAsFetchOne<T>(PhantomData<T>);

impl<T> Default for QueryAsFetchOne<T> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<DB, T> QueryTarget<DB> for QueryAsFetchOne<T>
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    T: DecodeRow<DB>,
{
    type OutputInner = T;
    type Output = Self::OutputInner;

    async fn execute<'a >(
        mut qb: QueryBuilder<DB>,
        executor: impl Executor<'a, Database = DB>,
    ) -> sqlx::Result<Self::Output> {
        qb.build_query_as().fetch_one(executor).await
    }
}

// !- query_scalar().fetch_all(..)

#[derive(Debug)]
pub struct QueryScalarFetchAll<T>(PhantomData<T>);

impl<T> Default for QueryScalarFetchAll<T> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<DB, T> QueryTarget<DB> for QueryScalarFetchAll<T>
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    T: Send + Unpin,
    (T,): for<'r> FromRow<'r, DB::Row>,
{
    type OutputInner = T;
    type Output = Vec<Self::OutputInner>;

    async fn execute<'a >(
        mut qb: QueryBuilder<DB>,
        executor: impl Executor<'a, Database = DB>,
    ) -> sqlx::Result<Self::Output> {
        qb.build_query_scalar().fetch_all(executor).await
    }
}

// !- query_scalar().fetch_optional(..)

#[derive(Debug)]
pub struct QueryScalarFetchOptional<T>(PhantomData<T>);

impl<T> Default for QueryScalarFetchOptional<T> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<DB, T> QueryTarget<DB> for QueryScalarFetchOptional<T>
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    T: Send + Unpin,
    (T,): for<'r> FromRow<'r, DB::Row>,
{
    type OutputInner = T;
    type Output = Option<Self::OutputInner>;

    async fn execute<'a >(
        mut qb: QueryBuilder<DB>,
        executor: impl Executor<'a, Database = DB>,
    ) -> sqlx::Result<Self::Output> {
        qb.build_query_scalar().fetch_optional(executor).await
    }
}

// !- query_scalar().fetch_one(..)

#[derive(Debug)]
pub struct QueryScalarFetchOne<T>(PhantomData<T>);

impl<T> Default for QueryScalarFetchOne<T> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<DB, T> QueryTarget<DB> for QueryScalarFetchOne<T>
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    T: Send + Unpin,
    (T,): for<'r> FromRow<'r, DB::Row>,
{
    type OutputInner = T;
    type Output = Self::OutputInner;

    async fn execute<'a >(
        mut qb: QueryBuilder<DB>,
        executor: impl Executor<'a, Database = DB>,
    ) -> sqlx::Result<Self::Output> {
        qb.build_query_scalar().fetch_one(executor).await
    }
}
