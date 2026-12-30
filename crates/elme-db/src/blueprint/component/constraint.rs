use crate::blueprint::{ColumnName, component::Component, util::marker::Bind};

use sqlx::{AssertSqlSafe, Database, QueryBuilder, SqlStr, SqlSafeStr};
use std::marker::PhantomData;

// !- Traits

// ! FIXME: merge with original
pub trait FilterSet<DB: Database>: Send + Clone {
    fn apply_filter<'a>(self, builder: &'a mut ConstraintBuilder<'a, DB>);
}
impl<DB: Database> FilterSet<DB> for () {
    fn apply_filter<'a>(self, _builder: &'a mut ConstraintBuilder<'a, DB>) {

    }
}
// !- Constraints component

#[derive(Debug, Copy, Clone)]
#[must_use = "Constraints do nothing unless assemnbled"]
pub struct Constraints<DB: Database, F> {
    filter_set: Option<F>,
    _inner: PhantomData<DB>
}
impl<DB: Database, F> Constraints<DB, F> {
    pub fn new() -> Self {
        Self::default()
    }
}
impl<DB: Database, F: FilterSet<DB>> Constraints<DB, F> {
    pub fn set_filter(&mut self, filter_set: Option<F>) {
        self.filter_set = filter_set;
    }
}
impl<DB: Database, F> Default for Constraints<DB, F> {
    fn default() -> Self {
        Self {
            filter_set: None,
            _inner: PhantomData,
        }
    }
}
impl<DB: Database, F: FilterSet<DB>> Component<DB> for Constraints<DB, F> {
    type Context = ();

    fn assemble(self, qb: &mut QueryBuilder<DB>) {
        if let Some(filter_set) = self.filter_set {
            let mut constraint_builder = ConstraintBuilder::new(qb);
            filter_set.apply_filter(&mut constraint_builder);
        }
    }
}

// !- Constraint util types

/// Supported LHS expressions
pub enum ConstraintLhs {
    Column(SqlStr),
    Static(SqlStr),
}
impl ConstraintLhs {
    #[must_use]
    pub fn sql(self) -> SqlStr {
        match self {
            Self::Column(sql) => AssertSqlSafe(format!("\"{}\"", sql.as_str())).into_sql_str(),
            Self::Static(sql) => sql
        }
    }
}
impl From<ColumnName> for ConstraintLhs {
    fn from(value: ColumnName) -> Self {
        Self::Column(SqlStr::from_static(value.name()))
    }
}

/// Constraint comparison operators
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum ConstraintOp {
    Equal,
    NotEqual,
    LessThan,
    LessThanOrEqual,
    GreaterThan,
    GreaterThanOrEqual,
}
impl ConstraintOp {
    #[must_use]
    pub fn into_str(self) -> &'static str {
        match self {
            Self::Equal => "=",
            Self::NotEqual => "!=",
            Self::LessThan => "<",
            Self::LessThanOrEqual => "<=",
            Self::GreaterThan => ">",
            Self::GreaterThanOrEqual => ">=",
        }
    }
}

// !- Condtraint builder

// ! TODO:
//   - add support for OR expressions via sub expr enum (and, or variants)

/// Simplifies building of `WHERE` clauses
///
/// Expressions are built by chaining method calls, starting with one of:
/// - [`column()`](Self::column)
/// - [`custom_lhs()`](Self::custom_lhs)
#[must_use = "Constraint builders do nothing unless assembled"]
pub struct ConstraintBuilder<'qb, DB: Database> {
    qb: &'qb mut QueryBuilder<DB>,
    expr_count: usize,
}
impl<'qb, DB: Database> ConstraintBuilder<'qb, DB> {
    pub fn new(qb: &'qb mut QueryBuilder<DB>) -> Self {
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
            self.qb.push("\nWHERE\n    ");
        } else {
            self.qb.push(" AND\n    ");
        }
    }
    fn push_bind<'t>(&mut self, lhs: impl SqlSafeStr, op: &'static str, value: impl Bind<'t, DB>) -> &mut Self {
        self.push_prefix();
        self.qb.push(format_args!("{} {} ", lhs.into_sql_str().as_str(), op));
        self.qb.push_bind(value);
        self.expr_count += 1;

        self
    }
    fn push_custom(&mut self, lhs: impl SqlSafeStr, op: &'static str, rhs: impl SqlSafeStr) -> &mut Self {
        self.push_prefix();
        self.qb.push(format_args!("{} {} {}", lhs.into_sql_str().as_str(), op, rhs.into_sql_str().as_str()));
        self.expr_count += 1;

        self
    }
    fn push_unary(&mut self, lhs: impl SqlSafeStr, op: &'static str) -> &mut Self {
        self.push_prefix();
        self.qb.push(format_args!("{} {}", lhs.into_sql_str().as_str(), op));
        self.expr_count += 1;

        self
    }

    /// Starts building a `WHERE` clause expression using the given `column_name` as the left-hand-side
    ///
    /// The provided `column_name` will be surrounded in quotation marks.
    ///
    /// If you require an unquoted left-hand expression, use [`custom_lhs()`](Self::custom_lhs)
    pub fn column(&'qb mut self, column_name: impl Into<ColumnName>) -> ConstraintOpBuilder<'qb, DB> {
        ConstraintOpBuilder::new(column_name.into().into(), self)
    }

    /// Starts building a `WHERE` clause expression using the provided left-hand-side expression
    ///
    /// The provided  expression will ***not*** be surrounded in quotation marks.
    ///
    /// If you are comparing the value of a single column, use the [`column`] method, which
    /// will automatically quote the column name for you.
    pub fn custom_lhs(&'qb mut self, lhs: impl SqlSafeStr) -> ConstraintOpBuilder<'qb, DB> {
        ConstraintOpBuilder::new(ConstraintLhs::Static(lhs.into_sql_str()), self)
    }

    pub fn finish(&self) {
    }
}

// ! Comparison operator builder

/// Utility for building the right-hand-side of `WHERE` clauses
#[must_use = "Constraint builders do nothing unless assembled"]
pub struct ConstraintOpBuilder<'qb, DB: Database> {
    cb: &'qb mut ConstraintBuilder<'qb, DB>,
    lhs: ConstraintLhs,
}

impl<'qb, DB: Database> ConstraintOpBuilder<'qb, DB> {
    /// Constructs a new builder for constraint comparison operators
    ///
    /// Should not typically be manually constructed by users. An instance of
    /// this type will be provided for usage automatically via calls through the
    /// [`ConstraintBuilder`] chain.
    pub fn new(lhs: ConstraintLhs, cb: &'qb mut ConstraintBuilder<'qb, DB>) -> Self {
        Self { cb, lhs }
    }

    /// Finishes building an expression of the form `{lhs} IS NULL`
    #[must_use]
    pub fn is_null(self) -> &'qb mut ConstraintBuilder<'qb, DB> {
        self.cb.push_unary(self.lhs.sql(), "IS NULL")
    }
    /// Finishes building  an expression of the form `{lhs} IS NOT NULL`
    #[must_use]
    pub fn is_not_null(self) -> &'qb mut ConstraintBuilder<'qb, DB> {
        self.cb.push_unary(self.lhs.sql(), "IS NOT NULL")
    }
    /// Continues building an expression of the form `{lhs} = ...`
    pub fn equal_to(self) -> ConstraintRhsBuilder<'qb, DB> {
        ConstraintRhsBuilder::new(self.lhs, ConstraintOp::Equal, self.cb)
    }
    /// Continues building an expression of the form `{lhs} != ...`
    pub fn not_equal_to(self) -> ConstraintRhsBuilder<'qb, DB> {
        ConstraintRhsBuilder::new(self.lhs, ConstraintOp::NotEqual, self.cb)
    }
    /// Continues building an expression of the form `{lhs} < ...`
    pub fn less_than(self) -> ConstraintRhsBuilder<'qb, DB> {
        ConstraintRhsBuilder::new(self.lhs, ConstraintOp::LessThan, self.cb)
    }
    /// Continues building an expression of the form `{lhs} <= ...`
    pub fn less_than_or_eq(self) -> ConstraintRhsBuilder<'qb, DB> {
        ConstraintRhsBuilder::new(self.lhs, ConstraintOp::LessThanOrEqual, self.cb)
    }
    /// Continues building an expression of the form `{lhs} > ...`
    pub fn greater_than(self) -> ConstraintRhsBuilder<'qb, DB> {
        ConstraintRhsBuilder::new(self.lhs, ConstraintOp::GreaterThan, self.cb)
    }
    /// Continues building an expression of the form `{lhs} >= ...`
    pub fn greater_than_or_eq(self) -> ConstraintRhsBuilder<'qb, DB> {
        ConstraintRhsBuilder::new(self.lhs, ConstraintOp::GreaterThanOrEqual, self.cb)
    }
}

// ! Constraint RHS builder

/// Utility for building the right-hand-side of `WHERE` clauses
#[must_use = "Constraint builders do nothing unless assembled"]
pub struct ConstraintRhsBuilder<'qb, DB: Database> {
    cb: &'qb mut ConstraintBuilder<'qb, DB>,
    lhs: ConstraintLhs,
    op: ConstraintOp,
}

impl<'qb, DB: Database> ConstraintRhsBuilder<'qb, DB> {
    /// Constructs a new where clause right-hand-side builder
    ///
    /// Should not typically be manually constructed by users. An instance of
    /// this type will be provided for usage automatically via calls through the
    /// [`ConstraintBuilder`] chain.
    pub fn new(lhs: ConstraintLhs, op: ConstraintOp, cb: &'qb mut ConstraintBuilder<'qb, DB>) -> Self {
        Self { cb, lhs, op }
    }

    /// Finishes this expression by binding a dynamic value to the right-hand-side of the expression
    ///
    /// For static content, use [`custom_rhs()`](Self::custom_rhs)
    pub fn bind<'t>(self, value: impl Bind<'t, DB>) -> &'qb mut ConstraintBuilder<'qb, DB> {
        self.cb.push_bind(self.lhs.sql(), self.op.into_str(), value)
    }

    /// A conditional variant of the [`bind()`](Self::bind) method which either finishes or skips this expression.
    ///
    /// If the provided value is `Some(T)`:
    /// - Finishes this expression by binding it to the right-hand-side of the expression.
    ///
    /// If the provided value is `None`:
    /// - This expression is skipped/ignored (including the previously selected left-hand-side and operator)
    pub fn bind_or_skip<'t>(self, value: Option<impl Bind<'t, DB>>) -> &'qb mut ConstraintBuilder<'qb, DB> {
        if let Some(value) = value {
            self.bind(value)
        } else {
            self.cb
        }
    }

    /// Same as [`bind_or_skip()`](Self::bind_or_skip), but additionally maps the value with the provided closure
    pub fn bind_map<'t, T, U, F>(self, value: Option<T>, f: F) -> &'qb mut ConstraintBuilder<'qb, DB>
    where
        F: FnOnce(T) -> U,
        U: Bind<'t, DB>,
    {
        if let Some(value) = value {
            self.bind(f(value))
        } else {
            self.cb
        }
    }

    /// Finishes building an expression with a column name.
    ///
    /// The column name will be surrounded in ooooooquoutation marks.
    ///
    /// Use [`custom_rhs()`](Self::custom_rhs) if you require arbitrary sql (e.g. to compare against a function such as `now()`)
    #[must_use]
    pub fn column(self, column_name: impl Into<ColumnName>) -> &'qb mut ConstraintBuilder<'qb, DB> {
        let rhs = column_name.into().quoted_sql();
        self.cb.push_custom(self.lhs.sql(), self.op.into_str(), rhs)
    }

    /// Finishes building with a custom right-hand-side expression.
    ///
    /// Must be a static string. Use [`bind()`](Self::bind) for dynamic content.
    #[must_use]
    pub fn custom_rhs(self, rhs: &'static str) -> &'qb mut ConstraintBuilder<'qb, DB> {
        self.cb.push_custom(self.lhs.sql(), self.op.into_str(), rhs)
    }
}

// !- Type aliases

// #[cfg(feature = "any")]
// #[cfg_attr(docsrs, feature(any))]
// pub type AnyConstraintBuilder<'qb> = ConstraintBuilder<'qb, sqlx::Any>;
//
// #[cfg(feature = "postgres")]
// #[cfg_attr(docsrs, feature(postgres))]
// pub type PgConstraintBuilder<'qb> = ConstraintBuilder<'qb, sqlx::Postgres>;
//
// #[cfg(feature = "mysql")]
// #[cfg_attr(docsrs, feature(mysql))]
// pub type MySqlConstraintBuilder<'qb> = ConstraintBuilder<'qb, sqlx::MySql>;
//
// #[cfg(feature = "sqlite")]
// #[cfg_attr(docsrs, feature(sqlite))]
// pub type SqliteConstraintBuilder<'qb> = ConstraintBuilder<'qb, sqlx::MySql>;
