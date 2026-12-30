use crate::blueprint::{
    ColumnName, ColumnNames,
    component::{Columns, Component, value::IntoValues},
};

use sqlx::{AssertSqlSafe, Database, QueryBuilder, SqlSafeStr};
use std::marker::PhantomData;

// !- Type-level support

pub trait ResolveConflict<DB: Database>: IntoValues<DB> {
    /// Values of the given column names must match for conflict consideration
    fn distinct_column_names() -> impl Into<ColumnNames>;

    fn conflict_assignments(builder: ConflictAssignmentBuilder<'_, DB>);
}

// !- OnConflict component

#[derive(Debug, Clone)]
#[must_use = "OnConflict does nothing unless assemnbled"]
pub struct OnConflict<DB: Database, S> {
    strategy: Option<S>,
    _db: PhantomData<DB>,
}
impl<DB: Database, S> OnConflict<DB, S> {
    pub fn new(strategy: S) -> Self {
        OnConflict {
            strategy: Some(strategy),
            _db: PhantomData,
        }
    }
}
impl<DB: Database> OnConflict<DB, DoNothing> {
    pub fn do_nothing(columns: ColumnNames) -> Self {
        let strategy = DoNothing::new(columns);
        OnConflict::new(strategy)
    }
}
impl<DB: Database, T> OnConflict<DB, DoUpdate<TraitUpdate<T>>>
where
    T: ResolveConflict<DB>,
{
    #[must_use = "OnConflict types must be re-assigned to owning field due to type morphing"]
    pub fn update_with_resolve_impl(
        table_name: &'static str,
    ) -> Self {
        let strategy = DoUpdate::new(table_name, TraitUpdate::new());
        OnConflict::new(strategy)
    }
}
impl<DB: Database, F> OnConflict<DB, DoUpdate<ClosureUpdate<DB, F>>> {
    #[must_use = "OnConflict types must be re-assigned to owning field due to type morphing"]
    pub fn update_with_closure(
        table_name: &'static str,
        columns: ColumnNames,
        f: F,
    ) -> Self {
        let strategy = DoUpdate::new(table_name, ClosureUpdate::new(columns, f));
        OnConflict::new(strategy)
    }
}

impl<DB: Database, S> Default for OnConflict<DB, S> {
    fn default() -> Self {
        Self {
            strategy: None,
            _db: PhantomData,
        }
    }
}

impl<DB, S> Component<DB> for OnConflict<DB, S>
where
    DB: Database,
    S: AssembleStrategy<DB>,
{
    // ! TODO: add result context for: empty asssign, assign unset
    type Context = ();

    fn assemble(self, qb: &mut QueryBuilder<DB>) {
        if let Some(strategy) = self.strategy {
            strategy.assemble(qb);
        }
    }
}
impl<DB: Database> AssembleStrategy<DB> for () {
    fn assemble(self, _qb: &mut QueryBuilder<DB>) {
    }
}

// !- Conflict strategy assembly trait

pub trait AssembleStrategy<DB: Database> {
    fn assemble(self, qb: &mut QueryBuilder<DB>);

    fn assemble_prefix(columns: ColumnNames, qb: &mut QueryBuilder<DB>) {
        let cols = Columns::from(columns);
        qb.push("\nON CONFLICT\n    (");
        cols.assemble(qb);
        qb.push(")");
    }
}
// !- Do nothing

#[derive(Debug, Clone)]
pub struct DoNothing {
    columns: ColumnNames,
}
impl DoNothing {
    #[must_use]
    pub fn new(columns: ColumnNames) -> Self {
        Self {
            columns,
        }
    }
}
impl<DB: Database> AssembleStrategy<DB> for DoNothing {
    fn assemble(self, qb: &mut QueryBuilder<DB>) {
        Self::assemble_prefix(self.columns, qb);
        qb.push("\nDO NOTHING");
    }
}

// !- Deferred update assignment handling

#[derive(Debug, Clone)]
pub struct DoUpdate<A> {
    table_name: &'static str,
    target: A,
}
impl<A> DoUpdate<A> {
    pub fn new(table_name: &'static str, target: A) -> Self {
        Self {
            table_name,
            target,
        }
    }
}

// ! Trait-based assignment (ResolveConflict)

#[derive(Debug, Clone)]
pub struct TraitUpdate<T> {
    _item: PhantomData<T>,
}
impl<T> TraitUpdate<T> {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl<T> Default for TraitUpdate<T> {
    fn default() -> Self {
        Self {
            _item: PhantomData,
        }
    }
}
impl<DB, T> AssembleStrategy<DB> for DoUpdate<TraitUpdate<T>>
where
    DB: Database,
    T: ResolveConflict<DB>,
{
    fn assemble(self, qb: &mut QueryBuilder<DB>) {
        let columns = T::distinct_column_names();
        Self::assemble_prefix(columns.into(), qb);

        qb.push("\nDO UPDATE SET");
        let builder = ConflictAssignmentBuilder::new(qb, self.table_name);
        T::conflict_assignments(builder);
    }
}

// ! Closure assignment

#[derive(Debug, Clone)]
pub struct ClosureUpdate<DB: Database, F> {
    columns: ColumnNames,
    f: F,
    _db: PhantomData<DB>,
}
impl<DB: Database, F> ClosureUpdate<DB, F> {
    pub fn new(columns: ColumnNames, f: F) -> Self {
        Self {
            columns,
            f,
            _db: PhantomData,
        }
    }
}
impl<DB, F> AssembleStrategy<DB> for DoUpdate<ClosureUpdate<DB, F>>
where
    DB: Database,
    F: FnMut(ConflictAssignmentBuilder<'_, DB>),
{
    fn assemble(self, qb: &mut QueryBuilder<DB>) {
        Self::assemble_prefix(self.target.columns, qb);

        qb.push("\nDO UPDATE SET");
        let builder = ConflictAssignmentBuilder::new(qb, self.table_name);
        let mut f = self.target.f;
        f(builder);
    }
}

// !- Client assignment builder

/// Assist in constructing a set of assignments
#[must_use = "ConflictAssignmentBuilder must be finished using the `finish()` method"]
pub struct ConflictAssignmentBuilder<'qb, DB: Database> {
    qb: &'qb mut QueryBuilder<DB>,
    expr_count: usize,
    table_name: &'static str,
}
impl<'qb, DB: Database> ConflictAssignmentBuilder<'qb, DB> {
    fn new(
        qb: &'qb mut QueryBuilder<DB>,
        table_name: &'static str,
    ) -> Self {
        Self {
            qb,
            expr_count: 0,
            table_name,
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.expr_count == 0
    }
    #[must_use]
    pub fn expr_count(&self) -> usize {
        self.expr_count
    }
    fn push_prefix(&mut self) {
        if self.is_empty() {
            self.qb.push("\n    ");
        } else {
            self.qb.push(",\n    ");
        }
    }
    fn push_custom(&mut self, target_column: ColumnName, assignment: impl SqlSafeStr) -> &mut Self {
        self.push_prefix();
        self.qb.push(format_args!("{} = {}", target_column.quoted(), assignment.into_sql_str().as_str()));
        self.expr_count += 1;

        self
    }
    fn push_column(
        &mut self,
        target_column: ColumnName,
    ) -> &mut Self {
        self.push_prefix();
        self.qb.push(format_args!("{} = EXCLUDED.{}", target_column.quoted(), target_column.quoted()));
        self.expr_count += 1;

        self
    }
    /// Overwrite the existing value for `column_name` with the value contained in the proposed insertion.
    ///
    /// The provided `column_name` will automatically be surrounded in quotation marks.
    ///
    /// Use [`assign_custom()`](Self::assign_custom) if you require arbitrary sql (e.g. performing an operation using both the original & proposed values)
    ///
    /// # Examples
    ///
    /// Setting the `updated_at` of the existing row to the `updated_at` of the proposed insertion:
    ///
    /// ```ignore
    /// builder
    ///     .overwrite("updated_at");
    /// ```
    pub fn overwrite(&mut self, column_name: impl Into<ColumnName>) -> &mut Self {
        self.push_column(column_name.into())
    }

    /// Finishes building an assignment with a custom right-hand-side expression.
    ///
    /// Must be a static string.
    ///
    /// # Examples
    ///
    /// On a `request` table, this sums the existing `count` column value with the `count` in the proposed insertion:
    ///
    /// ```ignore
    /// builder
    ///     .assign_custom("count", "\"request\".\"count\" + EXCLUDED.\"count\"")
    ///     .finish();
    /// ```
    #[must_use]
    pub fn assign_custom(&mut self, column_name: impl Into<ColumnName>, assignment: &'static str) -> &mut Self {
        self.push_custom(column_name.into(), assignment)
    }

    /// Increments the row's existing value.
    /// The value contained in the proposed insertion is ignored.
    ///
    /// Use [`assign_custom()`](Self::assign_custom) if you require arbitrary sql (e.g. performing an operation using both the original & proposed values)
    ///
    /// # Examples
    ///
    /// Incrementing the `login_count` of the existing row
    ///
    /// ```ignore
    /// builder
    ///     .increment_existing("login_count")
    ///     .finish();
    /// ```
    pub fn increment_existing(&mut self, column: impl Into<ColumnName>) -> &mut Self {
        let column = column.into();
        let custom = format!("\"{}\".{} + 1", self.table_name, column.quoted());
        self.push_custom(column, AssertSqlSafe(custom))
    }
    pub fn finish(&mut self) {
    }
}
