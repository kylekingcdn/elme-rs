use crate::blueprint::{
    BlueprintOutput, QueryBlueprint,
    component::{
        Component, Constraints, FilterSet,
        assign::{AssembleAssign, AssembleAssignClosure, AssembleAssignSet, Assignment, AssignmentSet},
    },
    returning::{Returning, ReturningBlueprint},
    util,
};

use sqlx::{Database, Executor, IntoArguments, QueryBuilder};

// !- Update blueprint

#[derive(Debug, Clone)]
#[must_use = "Blueprints do nothing unless assembled or executed"]
pub struct Update<DB: Database, A, F = ()> {
    table: &'static str,
    assignment: Assignment<DB, A>,
    constraints: Constraints<DB, F>,
}

impl<DB: Database, F> Update<DB, (), F> {
    pub fn new(table: &'static str) -> Self {
        Self {
            table,
            assignment: Assignment::default(),
            constraints: Constraints::default(),
        }
    }
}

impl<DB: Database, A, F> Update<DB, A, F> {
    pub fn assign_with_set<T>(
        self,
        assignment_set: T,
    ) -> Update<DB, AssembleAssignSet<DB, T>, F>
    where
        AssembleAssignSet<DB, T>: AssembleAssign<DB>,
        T: AssignmentSet<DB>,
    {
        Update {
            table: self.table,
            assignment: Assignment::with_assign_set(assignment_set),
            constraints: self.constraints,
        }
    }
    pub fn assign_with_closure<T, C>(
        self,
        item: T,
        c: C,
    ) -> Update<DB, AssembleAssignClosure<DB, T, C>, F>
    where
        AssembleAssignClosure<DB, T, C>: AssembleAssign<DB>,
    {
        Update {
            table: self.table,
            assignment: Assignment::with_closure(item, c),
            constraints: self.constraints,
        }
    }
}

impl<DB, A, F> Update<DB, A, F>
where
    DB: Database,
    F: FilterSet<DB>,
{
    pub fn constrain(mut self, filter_set: F) -> Self {
        self.constraints.set_filter(Some(filter_set));
        self
    }
}

impl<DB, A, F> Update<DB, A, F>
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    A: AssembleAssign<DB>,
    F: FilterSet<DB>,
{
    /// Converts [`Update`] blueprint into an [`UpdateReturning`] blueprint,
    /// allowing for inserted rows to be returned and, optionally, sorted + limited.
    pub fn returning<T>(self) -> UpdateReturning<DB, A, T, F> {
        UpdateReturning::new(self)
    }

    pub async fn execute<'a>(
        self,
        executor: impl Executor<'a, Database = DB>,
    ) -> sqlx::Result<BlueprintOutput<DB, Self>> {
        <Self as QueryBlueprint<DB>>::execute(self.assemble(), executor).await
    }
}

impl<DB, A, F> QueryBlueprint<DB> for Update<DB, A, F>
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    A: AssembleAssign<DB>,
    F: FilterSet<DB>,
{
    type Target = util::query::QueryExecute;

    fn assemble_with(self, mut builder: QueryBuilder<DB>) -> QueryBuilder<DB> {
        builder.push(format_args!("UPDATE \"{}\"", self.table));
        self.assignment.assemble(&mut builder);
        self.constraints.assemble(&mut builder);

        builder
    }
}

// !- UpdateReturning blueprint

pub type UpdateReturning<DB, A, T, F = ()> = Returning<Update<DB, A, F>, T>;

impl<DB, A, F> ReturningBlueprint for Update<DB, A, F>
where
    DB: Database,
{
    const RETURN_KEY: &str = "updated";
}

impl<DB, A, T, F> UpdateReturning<DB, A, T, F>
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    A: AssembleAssign<DB>,
    T: util::marker::DecodeRow<DB>,
    F: FilterSet<DB>,
{
    pub async fn execute<'a>(
        self,
        executor: impl Executor<'a, Database = DB>,
    ) -> sqlx::Result<BlueprintOutput<DB, Self>> {
        <Self as QueryBlueprint<DB>>::execute(self.assemble(), executor).await
    }
}

// !- Tests

#[cfg(test)]
mod tests {
    #![allow(clippy::wildcard_imports, reason = "test module")]
    use super::*;
    use crate::blueprint::component::{AssignmentSet, AssignmentBuilder, ConstraintBuilder, SortOrder};
    use sqlx::Postgres;

    #[derive(sqlx::FromRow)]
    pub struct User {
        id: i32,
        name: String,
    }
    impl AssignmentSet<Postgres> for User {
        fn apply_assignment(self, mut builder: AssignmentBuilder<'_, Postgres>) {
            builder
                .assign("id").bind(self.id)
                .assign("name").bind(self.name)
                .finish();
        }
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
    fn test_update() {
        let user = User { id: 1, name: "John".into(), };
        let bp: Update<sqlx::Postgres, _, _> = Update::new("users")
            .assign_with_set(user)
            .constrain(IdFilter { id: 1 });

        let assembled = bp.assemble();
        let sql = assembled.sql();
        println!("Assembled update:\n\n{}", sql.as_str());
    }

    #[test]
    fn test_update_returning() {
        let user = User { id: 1, name: "John".into(), };
        let bp: UpdateReturning<sqlx::Postgres, _, User, _> = Update::new("users")
            .assign_with_set(user)
            .constrain(IdFilter { id: 1 })
            .returning()
            .order_by_col("name", SortOrder::Asc);

        let assembled = bp.assemble();
        let sql = assembled.sql();
        println!("Assembled update:\n\n{}", sql.as_str());
    }

}
