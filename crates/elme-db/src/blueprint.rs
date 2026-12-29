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

/// Returning blueprint wrapper for insert/update/delete
pub mod returning;

/// [`SelectMany`] [`SelectOne`] / [`SelectOneOptional`] blueprints
pub mod select;
pub use select::{Select, SelectMany, SelectOne, SelectOneOptional};

/// [`Update`] blueprint
mod update;
pub use update::{Update, UpdateReturning};

pub mod util;
pub use util::{ExecuteBlueprints, ColumnName, ColumnNames, TableColumn};
use util::query::QueryTarget;

pub use crate::db::SealedPool;

use sqlx::{Database, Executor, FromRow, QueryBuilder};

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

// !- Permit blueprint traits

pub trait PermitSelect<DB: Database, F: FilterSet<DB>> {}
pub trait PermitInsert<DB: Database, T: IntoValues<DB>> {}
pub trait PermitUpdate<DB: Database, F: FilterSet<DB>, A: AssignmentSet<DB>> {}
pub trait PermitDelete<DB: Database, F: FilterSet<DB>> {}
