use crate::blueprint::{
    BlueprintOutput, QueryBlueprint,
    component::{Component, Constraints, FilterSet},
    returning::{Returning, ReturningBlueprint},
    util,
};

use sqlx::{Database, Executor, IntoArguments, QueryBuilder};

#[derive(Debug, Clone)]
#[must_use = "Blueprints do nothing unless assembled or executed"]
pub struct Delete<DB: Database, F = ()> {
    table: &'static str,
    constraints: Constraints<DB, F>,
}
impl<DB, F> Delete<DB, F>
where
    DB: Database,
{
    pub fn new(table: &'static str) -> Self {
        Self {
            table,
            constraints: Constraints::default(),
        }
    }
}

impl<DB, F> Delete<DB, F>
where
    DB: Database,
    F: FilterSet<DB>,
{
    pub fn constrain(mut self, filter_set: F) -> Self {
        self.constraints.set_filter(Some(filter_set));
        self
    }
}

impl<DB, F> Delete<DB, F>
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    F: FilterSet<DB>,
{
    /// Converts [`Update`] blueprint into an [`UpdateReturning`] blueprint,
    /// allowing for inserted rows to be returned and, optionally, sorted + limited.
    pub fn returning<T>(self) -> DeleteReturning<DB, T, F> {
        DeleteReturning::new(self)
    }
    pub async fn execute<'a>(
        self,
        executor: impl Executor<'a, Database = DB>,
    ) -> sqlx::Result<BlueprintOutput<DB, Self>> {
        <Self as QueryBlueprint<DB>>::execute(self.assemble(), executor).await
    }
}

impl<DB, F> QueryBlueprint<DB> for Delete<DB, F>
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    F: FilterSet<DB>,
{
    type Target = util::query::QueryExecute;

    fn assemble_with(self, mut builder: QueryBuilder<DB>) -> QueryBuilder<DB> {
        builder.push(format_args!("DELETE FROM\n    \"{}\"", self.table));

        self.constraints.assemble(&mut builder);

        builder
    }
}

// !- DeleteReturning blueprint

pub type DeleteReturning<DB, T, F = ()> = Returning<Delete<DB, F>, T>;

impl<DB, F> ReturningBlueprint for Delete<DB, F>
where
    DB: Database,
{
    const RETURN_KEY: &str = "deleted";
}

impl<DB, T, F> DeleteReturning<DB, T, F>
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    F: FilterSet<DB>,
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
    #![allow(clippy::wildcard_imports, unused, reason = "test module")]
    use super::*;
    use crate::blueprint::component::{ConstraintBuilder, SortOrder};
    use sqlx::Postgres;

    #[derive(sqlx::FromRow)]
    pub struct User {
        id: i32,
        name: String,
    }
    #[derive(Clone, Copy)]
    pub struct IdFilter {
        id: i32,
    }
    impl FilterSet<Postgres> for IdFilter {
        fn apply_filter<'a>(self, builder: &'a mut ConstraintBuilder<'a, Postgres>) {
            builder
                .column("id").equal_to().bind(self.id);
        }
    }

    #[test]
    fn test_delete() {
        let filter = IdFilter { id: 2 };
        let bp: Delete<sqlx::Postgres, _> = Delete::new("users")
            .constrain(filter);

        let assembled = bp.assemble();
        let sql = assembled.sql();
        println!("Assembled delete:\n\n{}", sql.as_str());
    }

    #[test]
    fn test_delete_returning() {
        let filter = IdFilter { id: 2 };
        let bp: DeleteReturning<sqlx::Postgres, User, _> = Delete::new("users")
            .constrain(filter)
            .returning()
            .order_by_col("id", SortOrder::Desc);

        let assembled = bp.assemble();
        let sql = assembled.sql();
        println!("Assembled delete returning:\n\n{}", sql.as_str());
    }
}
