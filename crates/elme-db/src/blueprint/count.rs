use crate::blueprint::{
    BlueprintOutput, QueryBlueprint,
    component::{Component, Constraints, FilterSet},
    util::{self, marker::DecodeRow},
};

use sqlx::{Database, Decode, Executor, IntoArguments, QueryBuilder};
use std::marker::PhantomData;

// !- Count blueprint

#[must_use = "Blueprints do nothing unless assembled or executed"]
pub struct Count<DB, T = i64, F = ()>
where
    DB: Database,
    T: Send + Unpin + for<'d> Decode<'d, DB>,
    (T,): DecodeRow<DB>,
    F: FilterSet<DB>,
{
    table: &'static str,
    constraints: Constraints<DB, F>,
    _type: PhantomData<T>,
}
impl<DB, T, F> Count<DB, T, F>
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    T: Send + Unpin + for<'d> Decode<'d, DB>,
    (T,): DecodeRow<DB>,
    F: FilterSet<DB>,
{
    pub fn new(table: &'static str) -> Self {
        Self {
            table,
            constraints: Constraints::default(),
            _type: PhantomData,
        }
    }
    pub fn constrain(mut self, filter_set: F) -> Self {
        self.constraints.set_filter(Some(filter_set));
        self
    }

    pub async fn execute<'a>(
        self,
        executor: impl Executor<'a, Database = DB>,
    ) -> sqlx::Result<BlueprintOutput<DB, Self>> {
        <Self as QueryBlueprint<DB>>::execute(self.assemble(), executor).await
    }
}

impl<DB, T, F> QueryBlueprint<DB> for Count<DB, T, F>
where
    DB: Database,
    DB::Arguments: IntoArguments<DB>,
    T: Send + Unpin + for<'d> Decode<'d, DB>,
    (T,): DecodeRow<DB>,
    F: FilterSet<DB>,
{
    type Target = util::query::QueryScalarFetchOne<T>;

    fn assemble_with(self, mut builder: QueryBuilder<DB>) -> QueryBuilder<DB> {
        builder.push("SELECT\n    COUNT(*)\nFROM\n");
        builder.push(format_args!("    \"{}\"", self.table));

        self.constraints.assemble(&mut builder);

        builder
    }
}
