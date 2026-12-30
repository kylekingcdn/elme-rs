use crate::blueprint::{
    ColumnName,
    component::Component,
    util::marker::Bind,
};

use sqlx::{Database, QueryBuilder, SqlSafeStr};
use std::marker::PhantomData;

// !- Type-level support

pub trait AssignmentSet<DB: Database>: Send {
    fn apply_assignment(self, builder: AssignmentBuilder<'_, DB>);
}

// !- Assignment component

#[derive(Debug, Clone)]
#[must_use = "Assignments do nothing unless assemnbled"]
pub struct Assignment<DB: Database, A> {
    deferred: Option<DeferredAssignment<A>>,
    _db: PhantomData<DB>,
}

impl<DB: Database> Assignment<DB, ()> {
    pub fn new() -> Self {
        Self::default()
    }
}

impl<DB, T> Assignment<DB, AssembleAssignSet<DB, T>>
where
    DB: Database,
    AssembleAssignSet<DB, T>: AssembleAssign<DB>,
    T: AssignmentSet<DB>,
{
    #[must_use = "Assignment types must be re-assigned to owning field due to type morphing"]
    pub fn with_assign_set(assign_set: T) -> Self {
        let target = AssembleAssignSet::new(assign_set);
        let deferred = DeferredAssignment::new(target);
        Self {
            deferred: Some(deferred),
            ..Default::default()
        }
    }
}

impl<DB, T, F> Assignment<DB, AssembleAssignClosure<DB, T, F>>
where
    DB: Database,
    AssembleAssignClosure<DB, T, F>: AssembleAssign<DB>,
{
    #[must_use = "Assignment types must be re-assigned to owning field due to type morphing"]
    pub fn with_closure(item: T, f: F) -> Self {
        let target = AssembleAssignClosure::new(item, f);
        let deferred = DeferredAssignment::new(target);
        Self {
            deferred: Some(deferred),
            ..Default::default()
        }
    }
}

impl<DB: Database, A> Default for Assignment<DB, A> {
    fn default() -> Self {
        Self {
            deferred: None,
            _db: PhantomData,
        }
    }
}

impl<DB, A> Component<DB> for Assignment<DB, A>
where
    DB: Database,
    A: AssembleAssign<DB>,
{
    // ! TODO: add result context for: empty asssign, assign unset
    type Context = ();

    fn assemble(self, qb: &mut QueryBuilder<DB>) {
        if let Some(deferred) = self.deferred {
            let builder = AssignmentBuilder::new(qb);
            deferred.target.assemble_assign(builder);
        }
    }
}

// !- Deferred assignment handling

#[derive(Debug, Clone)]
pub struct DeferredAssignment<A> {
    target: A,
}
impl<A> DeferredAssignment<A> {
    pub fn new(target: A) -> Self {
        Self {
            target,
        }
    }
}

pub trait AssembleAssign<DB: Database> {
    fn assemble_assign(self, builder: AssignmentBuilder<'_, DB>);
}

// ! Trait-based assignment (AssignmentSet)

#[derive(Debug, Clone)]
pub struct AssembleAssignSet<DB: Database, T> {
    item: T,
    _db: PhantomData<DB>,
}
impl<DB: Database, T> AssembleAssignSet<DB, T> {
    pub fn new(item: T) -> Self {
        Self {
            item,
            _db: PhantomData,
        }
    }
}
impl<DB, T> AssembleAssign<DB> for AssembleAssignSet<DB, T>
where
    DB: Database,
    T: AssignmentSet<DB>,
{
    fn assemble_assign(self, builder: AssignmentBuilder<'_, DB>) {
        T::apply_assignment(self.item, builder);
    }
}

// ! Closure assignment

#[derive(Debug, Clone)]
pub struct AssembleAssignClosure<DB: Database, T, F> {
    item: T,
    f: F,
    _db: PhantomData<DB>,
}
impl<DB: Database, T, F> AssembleAssignClosure<DB, T, F> {
    pub fn new(item: T, f: F) -> Self {
        Self {
            item,
            f,
            _db: PhantomData,
        }
    }
}
impl<DB, T, F> AssembleAssign<DB> for AssembleAssignClosure<DB, T, F>
where
    DB: Database,
    F: FnMut(AssignmentBuilder<'_, DB>, T),
{
    fn assemble_assign(self, builder: AssignmentBuilder<'_, DB>) {
        let mut f = self.f;
        f(builder, self.item);
    }
}

// ! Default (no assignment)

impl<DB: Database> AssembleAssign<DB> for () {
    fn assemble_assign(self, _builder: AssignmentBuilder<'_, DB>) {
    }
}

// !- Client assignment builder

/// Assist in constructing a set of assignments
#[must_use = "AssignmentBuilder must be finished using the `finish()` method"]
pub struct AssignmentBuilder<'qb, DB: Database> {
    qb: &'qb mut QueryBuilder<DB>,
    expr_count: usize,
}
impl<'qb, DB: Database> AssignmentBuilder<'qb, DB> {
    fn new(
        qb: &'qb mut QueryBuilder<DB>,
    ) -> Self {
        Self {
            qb,
            expr_count: 0,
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
            self.qb.push("\nSET\n    ");
        } else {
            self.qb.push(",\n    ");
        }
    }
    fn push_bind<'t>(&mut self, target_column: ColumnName, value: impl Bind<'t, DB>) -> &mut Self {
        self.push_prefix();
        self.qb.push(format_args!("{} = ", target_column.quoted()));
        self.qb.push_bind(value);
        self.expr_count += 1;

        self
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
        source: Option<&'static str>,
        source_column: ColumnName,
    ) -> &mut Self {
        self.push_prefix();
        if let Some(source) = source {
            self.qb.push(format_args!("{} = \"{source}\".{}", target_column.quoted(), source_column.quoted()));
        } else {
            self.qb.push(format_args!("{} = {}", target_column.quoted(), source_column.quoted()));
        }
        self.expr_count += 1;

        self
    }
    /// Starts building an assignment expression using the given `column_name` as the assignment target
    ///
    /// The provided `column_name` will be surrounded in quotation marks.
    pub fn assign<'ab>(&'ab mut self, column_name: impl Into<ColumnName>) -> AssignmentValueBuilder<'ab, 'qb, DB> {
        AssignmentValueBuilder::new(column_name.into(), self)
    }

    pub fn finish(&mut self) {
    }
}

// ! Assignment value builder

/// Utility for building the right-hand-side of assignment expressions
#[must_use = "Assignment value builders do nothing unless assembled"]
pub struct AssignmentValueBuilder<'ab, 'qb, DB: Database> {
    ab: &'ab mut AssignmentBuilder<'qb, DB>,
    target_column: ColumnName,
}

impl<'ab, 'qb, DB: Database> AssignmentValueBuilder<'ab, 'qb, DB> {
    /// Constructs a new assignment value (right-hand-side) builder
    ///
    /// Should not typically be manually constructed by users. An instance of
    /// this type will be provided for usage automatically via calls through the
    /// [`AssignmentBuilder`] chain.
    pub fn new(target_column: ColumnName, ab: &'ab mut AssignmentBuilder<'qb, DB>) -> Self {
        Self {
            ab,
            target_column,
        }
    }

    /// Finishes this assignment by binding a dynamic value to the right-hand-side of the expression
    ///
    /// For static content, use [`custom()`](Self::custom)
    pub fn bind<'t>(self, value: impl Bind<'t, DB>) -> &'ab mut AssignmentBuilder<'qb, DB> {
        self.ab.push_bind(self.target_column, value)
    }

    /// A conditional variant of the [`bind()`](Self::bind) method which either finishes or skips this expression.
    ///
    /// If the provided value is `Some(T)`:
    /// - Finishes this expression by binding it to the right-hand-side of the expression.
    ///
    /// If the provided value is `None`:
    /// - This expression is skipped/ignored
    pub fn bind_or_skip<'t>(self, value: Option<impl Bind<'t, DB>>) -> &'ab mut AssignmentBuilder<'qb, DB> {
        if let Some(value) = value {
            self.ab.push_bind(self.target_column, value)
        } else {
            self.ab
        }
    }

    /// Finishes building an assignment with a column name.
    ///
    /// The column name will be surrounded in quoutation marks.
    ///
    /// Use [`custom()`](Self::custom) if you require arbitrary sql (e.g. to assign from a function such as `now()`)
    #[must_use]
    pub fn column(self, column_name: impl Into<ColumnName>) -> &'ab mut AssignmentBuilder<'qb, DB> {
        self.ab.push_column(self.target_column, None, column_name.into())
    }

    /// Finishes building an assignment with an explicit source (e.g. table name, CTE name) and a column name.
    ///
    /// Both the source and column name will be surrounded in quoutation marks.
    ///
    /// Use [`custom()`](Self::custom) if you require arbitrary sql (e.g. to assign from a function such as `now()`)
    #[must_use]
    pub fn column_explicit(
        self,
        source: &'static str,
        column_name: impl Into<ColumnName>,
    ) -> &'ab mut AssignmentBuilder<'qb, DB> {
        self.ab.push_column(self.target_column, Some(source), column_name.into())
    }

    /// Finishes building an assignment with a custom right-hand-side expression.
    ///
    /// Must be a static string. Use [`bind()`](Self::bind) for dynamic content.
    #[must_use]
    pub fn custom(self, assignment: &'static str) -> &'ab mut AssignmentBuilder<'qb, DB> {
        self.ab.push_custom(self.target_column, assignment)
    }
}
