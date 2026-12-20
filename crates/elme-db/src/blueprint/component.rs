pub mod assign;
pub use assign::{Assignment, AssignmentBuilder, AssignmentSet};

mod column;
pub use column::Columns;

pub mod constraint;
pub use constraint::{Constraints, ConstraintBuilder, FilterSet};

mod limit;
pub use limit::Limit;

pub mod on_conflict;
pub use on_conflict::{OnConflict, ConflictAssignmentBuilder, ResolveConflict};

mod order_by;
pub use order_by::{ColumnOrder, OrderBy, SortOrder};

pub mod value;

use sqlx::{Database, QueryBuilder};

// ! Component trait

// TODO: add fallible component variants?

pub trait Component<DB: Database>: Default {
    /// Optional context that a component may wish to provide to the blueprint
    ///
    /// Most components should not require this, and can safely default to a unit type, eg:
    ///
    /// ```ignore
    /// type Context = ();
    /// ```
    ///
    /// # Example use case:
    ///
    /// While assembling an `INSERT` statement's `VALUES` expression, it becomes apparent that no values are provided.
    ///
    /// - As such, any attempt to execute the query will almost certainly fail and should either be skipped or a panic
    ///   should be thrown. This should be at the blueprint's discretion however.
    ///   - In this case, an enum of outcomes would be ideal.
    type Context;

    fn assemble(self, qb: &mut QueryBuilder<DB>) -> Self::Context;
}
