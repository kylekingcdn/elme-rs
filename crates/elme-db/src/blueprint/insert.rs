use crate::blueprint::{
    BlueprintOutput, ColumnNames, QueryBlueprint,
    component::{
        Component,
        on_conflict::{
            ClosureUpdate, ConflictAssignmentBuilder,
            DoNothing, DoUpdate, OnConflict, ResolveConflict, TraitUpdate,
        },
        value::{AssembleClosureValues, AssembleIntoValues, AssembleValues, IntoValues, Values},
    },
    returning::{Returning, ReturningBlueprint},
    util,
};

use sqlx::{Database, Executor, IntoArguments, QueryBuilder};

// !- Insert blueprint

#[derive(Debug, Clone)]
#[must_use = "Blueprints do nothing unless assembled or executed"]
pub struct Insert<DB: Database, V, C = ()> {
    table: &'static str,
    values: Values<DB, V>,
    on_conflict: OnConflict<DB, C>,
}

impl<DB: Database> Insert<DB, (), ()> {
    pub fn new(table: &'static str) -> Self {
        Self {
            table,
            values: Values::default(),
            on_conflict: OnConflict::default(),
        }
    }
}

impl<DB: Database, V, C> Insert<DB, V, C> {
    pub fn values_from_items<I>(
        self,
        items_iter: I,
    ) -> Insert<DB, AssembleIntoValues<DB, I>, C>
    where
        AssembleIntoValues<DB, I>: AssembleValues<DB>,
        I: Iterator,
        <I as Iterator>::Item: IntoValues<DB>,
    {
        Insert {
            table: self.table,
            values: Values::with_into_values_items(items_iter),
            on_conflict: self.on_conflict,
        }
    }
    pub fn values_with_closure<I, F>(
        self,
        column_names: impl Into<ColumnNames>,
        items_iter: I,
        f: F,
    ) -> Insert<DB, AssembleClosureValues<DB, I, F>, C>
    where
        AssembleClosureValues<DB, I, F>: AssembleValues<DB>,
    {
        Insert {
            table: self.table,
            values: Values::with_closure(column_names, items_iter, f),
            on_conflict: self.on_conflict,
        }
    }
    pub fn on_conflict_do_nothing(
        self,
        conflict_columns: impl Into<ColumnNames>,
    ) -> Insert<DB, V, DoNothing> {
        let on_conflict = OnConflict::do_nothing(conflict_columns.into());

        Insert {
            table: self.table,
            values: self.values,
            on_conflict,
        }
    }
    pub fn on_conflict_update_with_closure<F>(
        self,
        conflict_columns: impl Into<ColumnNames>,
        f: F,
    ) -> Insert<DB, V, DoUpdate<ClosureUpdate<DB, F>>>
    where
        F: FnMut(ConflictAssignmentBuilder<'_, DB>),
    {
        let on_conflict = OnConflict::update_with_closure(self.table, conflict_columns.into(), f);

        Insert {
            table: self.table,
            values: self.values,
            on_conflict,
        }
    }
}
impl<DB, C, I> Insert<DB, AssembleIntoValues<DB, I>, C>
where
    DB: Database,
    AssembleIntoValues<DB, I>: AssembleValues<DB>,
    I: Iterator,
    <I as Iterator>::Item: ResolveConflict<DB>,
{
    pub fn on_conflict_update_using_item_impl(
        self,
    ) -> Insert<DB, AssembleIntoValues<DB, I>, DoUpdate<TraitUpdate<I::Item>>> {
        let on_conflict = OnConflict::update_with_resolve_impl(self.table);

        Insert {
            table: self.table,
            values: self.values,
            on_conflict,
        }
    }
}

impl<DB, V, C> Insert<DB, V, C>
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    V: AssembleValues<DB>,
    OnConflict<DB, C>: Component<DB>,
{
    /// Converts [`Insert`] blueprint into an [`InsertReturning`] blueprint,
    /// allowing for inserted rows to be returned and, optionally, sorted + limited.
    pub fn returning<T>(self) -> InsertReturning<DB, V, C, T> {
        InsertReturning::new(self)
    }

    pub async fn execute<'a>(
        self,
        executor: impl Executor<'a, Database = DB>,
    ) -> sqlx::Result<BlueprintOutput<DB, Self>> {
        <Self as QueryBlueprint<DB>>::execute(self.assemble(), executor).await
    }
}

impl<DB, V, C> QueryBlueprint<DB> for Insert<DB, V, C>
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    V: AssembleValues<DB>,
    OnConflict<DB, C>: Component<DB>,
{
    type Target = util::query::QueryExecute;

    fn assemble_with(self, mut builder: QueryBuilder<DB>) -> QueryBuilder<DB> {
        builder.push(format_args!("INSERT INTO \"{}\"", self.table));
        self.values.assemble(&mut builder);
        self.on_conflict.assemble(&mut builder);
        builder
    }
}

// !- InsertReturning blueprint

pub type InsertReturning<DB, V, C, T> = Returning<Insert<DB, V, C>, T>;

impl<DB, V, C> ReturningBlueprint for Insert<DB, V, C>
where
    DB: Database,
{
    const RETURN_KEY: &str = "inserted";
}

impl<DB, V, C, T> InsertReturning<DB, V, C, T>
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    V: AssembleValues<DB>,
    OnConflict<DB, C>: Component<DB>,
    T: util::marker::DecodeRow<DB>,
{
    pub async fn execute<'a>(
        self,
        executor: impl Executor<'a, Database = DB>,
    ) -> sqlx::Result<BlueprintOutput<DB, Self>> {
        <Self as QueryBlueprint<DB>>::execute(self.assemble(), executor).await
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::wildcard_imports, reason = "test module")]
    use super::*;
    use crate::blueprint::component::{
        SortOrder,
        value::{IntoValues, ValuesBuilder},
    };
    use sqlx::Postgres;

    #[derive(sqlx::FromRow)]
    pub struct User {
        id: String,
        name: String,
    }
    impl IntoValues<Postgres> for User {
        fn column_names() -> impl Into<ColumnNames> {
            ("id", "name", "created_at")
        }
        fn values(self, builder: ValuesBuilder<'_, Postgres>) {
            builder
                .push_bind(self.id)
                .push_bind(self.name)
                .push_sql("now()")
                .finish();
        }
    }

    #[test]
    fn test_insert() {
        let users = vec![
            User { id: "1".into(), name: "John".into(), },
            User { id: "2".into(), name: "James".into(), },
            User { id: "3".into(), name: "Jack".into(), },
        ];
        let bp: Insert<sqlx::Postgres, _> = Insert::new("users")
            .values_from_items(users.into_iter());

        let assembled = bp.assemble();
        let sql = assembled.sql();
        println!("Assembled insert:\n\n{}", sql.as_str());
    }

    #[test]
    fn test_insert_returning() {
        let users = vec![
            User { id: "1".into(), name: "John".into(), },
            User { id: "2".into(), name: "James".into(), },
            User { id: "3".into(), name: "Jack".into(), },
        ];
        let bp: InsertReturning<sqlx::Postgres, _, _, User> = Insert::new("users")
            .values_from_items(users.into_iter())
            .returning()
            .order_by_col("name", SortOrder::Asc);

        let assembled = bp.assemble();
        let sql = assembled.sql();
        println!("Assembled insert returning:\n\n{}", sql.as_str());
    }
}
